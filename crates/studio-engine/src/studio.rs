//! The running app: settings, the scoreboard, the show's graphics, feeds, the
//! reader, the RTMP, graphics and phone servers, and saving.

use crate::account::Account;
use crate::clock;
use crate::feed::{needs_restart, FeedEnv, FeedHandle, FeedStatus};
use crate::gfx::{game_context, load_templates, GfxServer, Hub};
use crate::http::HttpHandle;
use crate::paths::Paths;
use crate::platform::Platform;
use crate::preview::PreviewHub;
use crate::reader::{ReaderEnv, ReaderHandle, ReaderStatus};
use crate::updater::Updater;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;
use studio_core::migrate::from_overlay_relay;
use studio_core::playout::{channel_name, Playout, PlayoutAction, CHANNELS, SCOREBUG};
use studio_core::roster::{self, Roster, RosterLink, Rosters};
use studio_core::scoreboard::{is_logo_name, Position};
use studio_core::settings::{Feed, FeedErrors, Settings};
use studio_core::{Action, Scoreboard, Side};
use studio_stream::rtmp::RtmpServer;

pub struct Studio {
    pub platform: Arc<dyn Platform>,
    pub paths: Paths,
    pub version: String,
    settings: RwLock<Settings>,
    pub scoreboard: Arc<Mutex<Scoreboard>>,
    /// The show: rundown, buttons, what's on air (saved with the settings).
    playout: Mutex<Playout>,
    pub hub: Arc<Hub>,
    gfx: Mutex<Option<GfxServer>>,
    templates: RwLock<serde_json::Map<String, Value>>,
    pub previews: Arc<PreviewHub>,
    pub updater: Arc<Updater>,
    /// The Artemis AV account, and syncing with it.
    pub account: Arc<Account>,
    feeds: Mutex<Vec<FeedHandle>>,
    rtmp: Mutex<Option<Arc<RtmpServer>>>,
    rtmp_error: Mutex<Option<String>>,
    reader: Mutex<Option<ReaderHandle>>,
    http: Mutex<Option<HttpHandle>>,
    http_error: Mutex<Option<String>>,
    pub runtime: tokio::runtime::Runtime,
    notices: Mutex<Vec<String>>,
    /// Each team's roster, as last read from its spreadsheet.
    rosters: Mutex<RosterSlots>,
    stop: AtomicBool,
    chores: Mutex<Option<JoinHandle<()>>>,
    me: std::sync::OnceLock<std::sync::Weak<Studio>>,
    /// Computers using web control, by address: when each was last heard from.
    web_seen: Mutex<std::collections::HashMap<std::net::IpAddr, std::time::Instant>>,
    /// The fonts installed on this computer, as the app last listed them
    /// (for web control: they're listed on the main thread).
    fonts: RwLock<Vec<String>>,
}

/// A computer using web control, for the window to list.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebClient {
    pub address: String,
    /// Seconds since it was last heard from.
    pub seen: u64,
}

/// A team's roster as last read from its spreadsheet.
#[derive(Default)]
struct RosterSlot {
    link: RosterLink,
    roster: Option<Roster>,
    /// The workbook's sheets (kept when the one asked for isn't there).
    sheets: Vec<String>,
    error: Option<String>,
    /// The file's modified time and size when it was last read.
    stamp: Option<(std::time::SystemTime, u64)>,
    /// When it was last read, in milliseconds since 1970 (for the app).
    read_at: u64,
}

#[derive(Default)]
struct RosterSlots {
    home: RosterSlot,
    away: RosterSlot,
}

impl RosterSlots {
    fn get_mut(&mut self, side: Side) -> &mut RosterSlot {
        match side {
            Side::Home => &mut self.home,
            Side::Away => &mut self.away,
        }
    }
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Load settings, or import Overlay Relay's the first time.
fn load_settings(paths: &Paths) -> (Settings, Option<String>) {
    if let Some(s) = Settings::load(&paths.settings()) {
        return (s, None);
    }
    // Overlay Relay kept config.json in its own folder (and in this one, for
    // builds made just before the rename).
    for dir in [&paths.data, &paths.old_data] {
        let Ok(text) = std::fs::read_to_string(dir.join("config.json")) else { continue };
        let Ok(old) = serde_json::from_str::<Value>(&text) else { continue };
        let imported = from_overlay_relay(&old);
        let _ = std::fs::create_dir_all(paths.logos());
        for logo in &imported.logos {
            let from = dir.join("scoreboard").join("logos").join(logo);
            let _ = std::fs::copy(&from, paths.logos().join(logo));
        }
        let note = "Your outputs, scoreboard and settings came across from Overlay Relay.".to_string();
        return (imported.settings, Some(note));
    }
    (Settings::default(), None)
}

impl Studio {
    pub fn start(platform: Arc<dyn Platform>, paths: Paths, version: &str) -> Arc<Studio> {
        let _ = std::fs::create_dir_all(&paths.data);
        let (settings, note) = load_settings(&paths);
        let _ = settings.save(&paths.settings());
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio");
        let hub = Arc::new(Hub::default());
        let templates = load_templates(&paths.templates());
        hub.set_templates(Value::Object(templates.clone()));
        let gfx = match GfxServer::start(&runtime, hub.clone(), vec![paths.media(), paths.logos()]) {
            Ok(g) => Some(g),
            Err(e) => {
                log::error!("{e}");
                None
            }
        };
        let studio = Arc::new(Studio {
            platform,
            version: version.to_string(),
            scoreboard: Arc::new(Mutex::new(Scoreboard::new(settings.scoreboard.clone()))),
            playout: Mutex::new(settings.playout.clone()),
            hub,
            gfx: Mutex::new(gfx),
            templates: RwLock::new(templates),
            previews: Arc::new(PreviewHub::default()),
            updater: Arc::new(Updater::new(version, &paths)),
            account: Account::load(&paths, version),
            paths,
            settings: RwLock::new(Settings::default()),
            feeds: Mutex::new(Vec::new()),
            rtmp: Mutex::new(None),
            rtmp_error: Mutex::new(None),
            reader: Mutex::new(None),
            http: Mutex::new(None),
            http_error: Mutex::new(None),
            runtime,
            notices: Mutex::new(note.into_iter().collect()),
            rosters: Mutex::new(RosterSlots::default()),
            stop: AtomicBool::new(false),
            chores: Mutex::new(None),
            me: std::sync::OnceLock::new(),
            web_seen: Mutex::new(std::collections::HashMap::new()),
            fonts: RwLock::new(Vec::new()),
        });
        let _ = studio.me.set(Arc::downgrade(&studio));
        studio.publish();
        // Start everything by applying the settings over empty ones.
        let empty = Settings { feeds: Vec::new(), ..settings.clone() };
        *studio.settings.write().unwrap() = settings.clone();
        studio.apply(&empty, &settings, true);
        studio.refresh_rosters(true);
        studio.apply_rosters();
        studio.publish();
        let weak = Arc::downgrade(&studio);
        *studio.chores.lock().unwrap() = Some(std::thread::spawn(move || chores(weak)));
        studio.account.start(Arc::downgrade(&studio));
        studio
    }

    /// Look at the settings without copying them (not the scoreboard or the show).
    pub fn settings_read<T>(&self, f: impl FnOnce(&Settings) -> T) -> T {
        f(&self.settings.read().unwrap())
    }

    pub fn settings(&self) -> Settings {
        let mut s = self.settings.read().unwrap().clone();
        s.scoreboard = self.scoreboard.lock().unwrap().cfg.clone();
        s.playout = self.playout.lock().unwrap().clone();
        s
    }

    fn save(&self) {
        if let Err(e) = self.settings().save(&self.paths.settings()) {
            log::error!("saving settings: {e}");
        }
    }

    /// Change settings: everything affected restarts, and they're saved.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let old = self.settings();
        let mut new = old.clone();
        change(&mut new);
        new.normalize();
        // The scoreboard's own settings go through the scoreboard, and the
        // show through the show.
        new.scoreboard = old.scoreboard.clone();
        new.playout = old.playout.clone();
        for f in &new.feeds {
            if let Some((_, msg)) = new.validate_feed(f).into_iter().next() {
                return Err(format!("{}: {msg}", f.name));
            }
        }
        *self.settings.write().unwrap() = new.clone();
        self.apply(&old, &new, false);
        self.save();
        Ok(())
    }

    /// Add or change a feed. Returns the problems by setting, if any.
    pub fn set_feed(&self, mut feed: Feed) -> Result<Feed, FeedErrors> {
        feed.normalize();
        let errors = self.settings().validate_feed(&feed);
        if !errors.is_empty() {
            return Err(errors);
        }
        let saved = feed.clone();
        self.update(|s| match s.feeds.iter_mut().find(|f| f.id == feed.id) {
            Some(f) => *f = feed,
            None => s.feeds.push(feed),
        })
        .map_err(|e| FeedErrors::from([("name", e)]))?;
        Ok(saved)
    }

    pub fn remove_feed(&self, id: &str) -> Result<(), String> {
        self.update(|s| s.feeds.retain(|f| f.id != id))
    }

    /// Show or hide one web overlay, live.
    pub fn set_layer_visible(&self, feed: &str, layer: &str, visible: bool) -> Result<(), String> {
        self.update(|s| {
            if let Some(f) = s.feeds.iter_mut().find(|f| f.id == feed) {
                if let Some(l) = f.layers.iter_mut().find(|l| l.id == layer) {
                    l.visible = visible;
                }
            }
        })
    }

    fn feed_env(&self, s: &Settings) -> FeedEnv {
        let program = self.gfx.lock().unwrap().as_ref().map(|g| (g.base(), g.token.clone()));
        FeedEnv {
            platform: self.platform.clone(),
            previews: self.previews.clone(),
            rtmp: self.rtmp.lock().unwrap().clone(),
            graphics: Arc::new(move |channel: u32, only: &[String]| program.as_ref().map(|(base, token)| crate::gfx::program_page(base, token, channel, only))),
            ndi_lib: s.ndi_lib_path.clone(),
        }
    }

    // ---- the show ---------------------------------------------------------------------------

    /// Run the show: take, clear, change the rundown and buttons.
    pub fn show(&self, action: &PlayoutAction) -> Result<(), String> {
        let mut p = self.playout.lock().unwrap();
        p.act(action, clock::now_ms())?;
        drop(p);
        // A graphic saved with a roster link takes the roster's values now.
        self.apply_rosters();
        let on = self.playout.lock().unwrap().is_live(SCOREBUG);
        // The score controls' "on air" follows the scorebug.
        let mut sb = self.scoreboard.lock().unwrap();
        if sb.cfg.show.bug != on {
            let _ = sb.update(&json!({ "show": { "bug": on } }), clock::now_ms());
        }
        drop(sb);
        self.publish();
        self.save();
        Ok(())
    }

    /// Where the score controls put the scorebug: (x, y, scale percent).
    fn scorebug_place(&self) -> (i32, i32, u32) {
        let l = self.scoreboard.lock().unwrap().cfg.layout.clone();
        let top = match l.position {
            Position::Bottom => 0,
            Position::Top => 112 - 920,
            Position::Center => 492 - 920,
        };
        (l.offset_x, top + l.offset_y, l.scale)
    }

    /// Send what's on air and the game's numbers to the graphics.
    pub fn publish(&self) {
        let place = self.scorebug_place();
        let program = self.playout.lock().unwrap().program(place, clock::epoch_base());
        self.hub.set_program(program);
        let d = self.scoreboard.lock().unwrap().display(clock::now_ms());
        self.hub.set_context(game_context(&d));
    }

    /// Every template, by id (for the app's editor and monitors).
    pub fn templates(&self) -> serde_json::Map<String, Value> {
        self.templates.read().unwrap().clone()
    }

    /// Where each template comes from: built-in, changed or custom.
    pub fn template_origins(&self) -> serde_json::Map<String, Value> {
        crate::gfx::template_origins(&self.paths.templates())
    }

    fn reload_templates(&self) {
        let all = load_templates(&self.paths.templates());
        *self.templates.write().unwrap() = all.clone();
        self.hub.set_templates(Value::Object(all));
    }

    // ---- rosters from spreadsheets (see studio_core::roster) ----------------------------------

    /// Link a team's roster to a spreadsheet and sheet (or unlink it, with an
    /// empty path), and read it straight away.
    pub fn set_roster(&self, side: Side, link: RosterLink) -> Result<(), String> {
        self.update(|s| *s.rosters.get_mut(side) = link)?;
        self.refresh_rosters(true);
        self.apply_rosters();
        self.publish();
        self.save();
        Ok(())
    }

    /// The spreadsheet a team's roster comes from, if there is one.
    pub fn roster_path(&self, side: Side) -> Option<std::path::PathBuf> {
        let link = self.settings.read().unwrap().rosters.get(side).clone();
        link.is_set().then(|| std::path::PathBuf::from(link.path))
    }

    /// Read each team's roster again if its spreadsheet changed, or if
    /// `force`. Returns whether anything about the rosters changed.
    fn refresh_rosters(&self, force: bool) -> bool {
        let links = self.settings.read().unwrap().rosters.clone();
        let mut changed = false;
        for side in [Side::Home, Side::Away] {
            let link = links.get(side).clone();
            let stamp = {
                let mut slots = self.rosters.lock().unwrap();
                let slot = slots.get_mut(side);
                if slot.link != link {
                    *slot = RosterSlot { link: link.clone(), ..RosterSlot::default() };
                    changed = true;
                }
                if !link.is_set() {
                    continue;
                }
                let meta = std::fs::metadata(&link.path).ok();
                let stamp = meta.map(|m| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len()));
                if !force && stamp.is_some() && stamp == slot.stamp {
                    continue;
                }
                stamp
            };
            // Read it without holding the lock: a big workbook takes a moment.
            let path = std::path::PathBuf::from(&link.path);
            let result = roster::read(&path, &link.sheet);
            let sheets = if result.is_err() { roster::sheet_names(&path).unwrap_or_default() } else { Vec::new() };
            let mut slots = self.rosters.lock().unwrap();
            let slot = slots.get_mut(side);
            if slot.link != link {
                continue;
            }
            // Only a change to the file reads it again, even after a problem
            // (saving it again, fixed, is a change).
            slot.stamp = stamp;
            match result {
                Ok(r) => {
                    slot.sheets = r.sheets.clone();
                    if slot.roster.as_ref() != Some(&r) || slot.error.is_some() {
                        changed = true;
                    }
                    slot.roster = Some(r);
                    slot.error = None;
                    slot.read_at = epoch_ms();
                }
                Err(e) => {
                    if slot.error.as_deref() != Some(e.as_str()) {
                        log::warn!("roster: {e}");
                        changed = true;
                    }
                    slot.error = Some(e);
                    if !sheets.is_empty() {
                        slot.sheets = sheets;
                    }
                }
            }
        }
        changed
    }

    /// Fill the graphics linked to a roster (on air too) from what the
    /// rosters say now. Returns whether any graphic changed.
    fn apply_rosters(&self) -> bool {
        let rosters = {
            let slots = self.rosters.lock().unwrap();
            Rosters { home: slots.home.roster.clone(), away: slots.away.roster.clone() }
        };
        if rosters.home.is_none() && rosters.away.is_none() {
            return false;
        }
        // Each template's fields a roster can fill, taken before the show is locked.
        let fields: std::collections::HashMap<String, Vec<String>> =
            self.templates.read().unwrap().iter().map(|(id, t)| (id.clone(), roster::fillable_fields(t))).collect();
        let mut p = self.playout.lock().unwrap();
        let mut changed = false;
        for g in p.graphics_mut() {
            if !g.fields.contains_key(roster::LINK) {
                continue;
            }
            let ids = fields.get(&g.template).map(Vec::as_slice).unwrap_or(&[]);
            changed |= roster::fill(&mut g.fields, ids, &rosters);
        }
        changed
    }

    /// The rosters, for the app: each team's file, sheet, columns and players.
    fn rosters_state(&self) -> Value {
        let slots = self.rosters.lock().unwrap();
        let one = |s: &RosterSlot| {
            if !s.link.is_set() {
                return Value::Null;
            }
            let file = Path::new(&s.link.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let r = s.roster.as_ref();
            json!({
                "path": s.link.path,
                "file": file,
                "sheet": r.map(|r| r.sheet.clone()).unwrap_or_else(|| s.link.sheet.clone()),
                "sheets": s.sheets,
                "columns": r.map(|r| json!(r.columns)).unwrap_or(json!([])),
                "keys": r.map(|r| r.keys()).unwrap_or_default(),
                "players": r.map(|r| json!(r.players)).unwrap_or(json!([])),
                "error": s.error,
                "readAt": s.read_at,
            })
        };
        json!({ "home": one(&slots.home), "away": one(&slots.away) })
    }

    // ---- what syncs with the account (see sync.rs) ------------------------------------------

    /// The show's graphics as they sync.
    pub fn library_show(&self) -> studio_core::library::Show {
        studio_core::library::Show::of(&self.playout.lock().unwrap())
    }

    /// The scoreboard's settings (the setup that syncs is taken from these).
    pub fn library_setup(&self) -> studio_core::ScoreboardConfig {
        self.scoreboard.lock().unwrap().cfg.clone()
    }

    /// Use a show from the account: its rundown, buttons and scorebug settings.
    /// What's on air stays on air (changing with it, as when edited here).
    pub fn take_show(&self, show: &studio_core::library::Show) {
        let mut p = self.playout.lock().unwrap();
        show.apply_to(&mut p);
        drop(p);
        self.publish();
        self.save();
    }

    /// Use the teams and the scorebug's setup from the account (the game here
    /// keeps its own score and clock). Their logo files have to be here already.
    pub fn take_setup(&self, setup: &Value) -> Result<(), String> {
        let patch = studio_core::library::setup_patch(setup);
        let [home, away] = studio_core::library::setup_logos(setup);
        let mut sb = self.scoreboard.lock().unwrap();
        sb.update(&patch, clock::now_ms())?;
        for (side, logo) in [(studio_core::Side::Home, home), (studio_core::Side::Away, away)] {
            if logo.is_empty() || (is_logo_name(&logo) && self.paths.logos().join(&logo).is_file()) {
                sb.set_logo(side, &logo);
            }
        }
        drop(sb);
        self.after_logo_change();
        self.publish();
        Ok(())
    }

    /// Templates came from the account: the designer and the graphics follow.
    pub fn templates_changed(&self) {
        self.reload_templates();
    }

    /// The name for this computer's copy of a graphic changed on both sides.
    pub fn copy_name(&self, g: &studio_core::playout::Graphic) -> String {
        let name = if g.name.is_empty() {
            self.templates.read().unwrap().get(&g.template).and_then(|t| t["name"].as_str()).unwrap_or(&g.template).to_string()
        } else {
            g.name.clone()
        };
        format!("{name} (copy)")
    }

    /// Save a template from the designer; graphics using it change on air.
    pub fn save_template(&self, t: &Value) -> Result<Value, String> {
        let saved = crate::gfx::save_template(&self.paths.templates(), t)?;
        self.reload_templates();
        Ok(saved)
    }

    /// Delete a template made in the designer, or restore a built-in one.
    pub fn delete_template(&self, id: &str) -> Result<(), String> {
        crate::gfx::delete_template(&self.paths.templates(), id)?;
        self.reload_templates();
        Ok(())
    }

    /// A scene to share, with its pictures.
    pub fn export_scene(&self, id: &str) -> Result<Value, String> {
        crate::gfx::export_scene(&self.templates(), id, &self.paths.media())
    }

    /// Bring in a shared scene. Returns the template as saved here.
    pub fn import_scene(&self, bundle: &Value) -> Result<Value, String> {
        let t = crate::gfx::import_scene(bundle, &self.templates(), &self.paths.templates(), &self.paths.media())?;
        self.reload_templates();
        Ok(t)
    }

    /// Where the app's monitors follow the graphics from.
    pub fn graphics_link(&self) -> Option<(String, String)> {
        self.gfx.lock().unwrap().as_ref().map(|g| (g.base(), g.token.clone()))
    }

    fn apply(&self, old: &Settings, new: &Settings, first: bool) {
        let mut feeds = self.feeds.lock().unwrap();
        let rtmp_needed = new.feeds.iter().any(|f| f.rtmp);
        let rtmp_restart = {
            let running = self.rtmp.lock().unwrap().is_some();
            (rtmp_needed && (!running || old.rtmp_port != new.rtmp_port)) || (!rtmp_needed && running)
        };
        let ndi_changed = old.ndi_lib_path != new.ndi_lib_path;
        // Stop feeds that went away or changed.
        let mut keep: Vec<FeedHandle> = Vec::new();
        for h in feeds.drain(..) {
            let next = new.feeds.iter().find(|f| f.id == h.cfg.id);
            let restart = match next {
                None => true,
                Some(n) => needs_restart(&h.cfg, n) || (rtmp_restart && (h.cfg.rtmp || n.rtmp)) || (ndi_changed && n.ndi),
            };
            if restart {
                drop(h);
            } else {
                keep.push(h);
            }
        }
        if rtmp_restart {
            *self.rtmp.lock().unwrap() = None;
            *self.rtmp_error.lock().unwrap() = None;
            if rtmp_needed {
                match RtmpServer::bind(new.rtmp_port) {
                    Ok(r) => *self.rtmp.lock().unwrap() = Some(Arc::new(r)),
                    Err(e) => *self.rtmp_error.lock().unwrap() = Some(format!("Port {} is busy ({e}). Pick another RTMP port in Settings.", new.rtmp_port)),
                }
            }
        }
        // Start new and changed feeds, in the settings' order.
        let env = self.feed_env(new);
        for f in &new.feeds {
            if let Some(i) = keep.iter().position(|h| h.cfg.id == f.id) {
                let h = keep.remove(i);
                for l in &f.layers {
                    h.set_visible(&l.id, l.visible);
                }
                feeds.push(h.with_cfg(f.clone()));
            } else if f.has_destination() {
                feeds.push(FeedHandle::start(f.clone(), env.clone()));
            }
        }
        drop(feeds);

        let busy = !self.feeds.lock().unwrap().is_empty() || new.reader.enabled;
        self.platform.keep_running(busy);

        // Only the boxes or the picture controls changed (a box moved, a
        // slider): the running reader takes them up without closing and
        // reopening the video.
        let only_setup = {
            let mut o = old.reader.clone();
            o.boxes = new.reader.boxes.clone();
            o.picture = new.reader.picture.clone();
            o == new.reader
        };
        if first || ndi_changed || !only_setup {
            let mut r = self.reader.lock().unwrap();
            *r = None;
            if new.reader.enabled {
                *r = Some(ReaderHandle::start(new.reader.clone(), self.reader_env(new)));
            }
        } else if old.reader.boxes != new.reader.boxes || old.reader.picture != new.reader.picture {
            if let Some(r) = self.reader.lock().unwrap().as_ref() {
                r.set_setup(new.reader.boxes.clone(), new.reader.picture.clone());
            }
        }
        // On the network for phones, other computers, or both. Keys and which
        // controls are on are checked with each request: only a new port, or
        // going on or off the network, needs the server started again.
        let lan = |s: &Settings| s.phone.enabled || s.web.enabled;
        if first || old.phone.port != new.phone.port || lan(old) != lan(new) {
            let mut h = self.http.lock().unwrap();
            *h = None;
            *self.http_error.lock().unwrap() = None;
            let me = self.me.get().cloned().unwrap_or_default();
            match HttpHandle::start(&self.runtime, new.phone.port, lan(new), me) {
                Ok(handle) => *h = Some(handle),
                Err(e) => *self.http_error.lock().unwrap() = Some(e),
            }
        }
    }

    fn reader_env(&self, s: &Settings) -> ReaderEnv {
        ReaderEnv {
            platform: self.platform.clone(),
            scoreboard: self.scoreboard.clone(),
            previews: self.previews.clone(),
            ndi_lib: s.ndi_lib_path.clone(),
        }
    }

    pub fn act(&self, action: &Action) -> Result<(), String> {
        if let Action::OnAir { on } = action {
            // The scorebug is one of the show's graphics.
            let p = self.playout.lock().unwrap();
            let live = p.is_live(SCOREBUG);
            drop(p);
            if *on != live {
                return self.show(&PlayoutAction::Toggle { item: SCOREBUG.into() });
            }
            return Ok(());
        }
        let mut sb = self.scoreboard.lock().unwrap();
        let swap = matches!(action, Action::SwapTeams);
        sb.act(action, clock::now_ms())?;
        drop(sb);
        if swap {
            // The reader's boxes follow the teams to their new sides.
            self.update(|s| s.reader.swap_sides())?;
        }
        Ok(())
    }

    pub fn update_scoreboard(&self, patch: &Value) -> Result<(), String> {
        self.scoreboard.lock().unwrap().update(patch, clock::now_ms())
    }

    /// Store a team's logo (PNG, JPEG, GIF or WebP bytes).
    pub fn set_logo(&self, side: Side, bytes: &[u8]) -> Result<(), String> {
        let ext = match bytes {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, ..] => "jpg",
            [b'G', b'I', b'F', ..] => "gif",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
            _ => return Err("Use a PNG, JPEG, GIF or WebP image.".into()),
        };
        if bytes.len() > 10 * 1024 * 1024 {
            return Err("That image is over 10 MB.".into());
        }
        use sha2::Digest;
        let hash = sha2::Sha256::digest(bytes);
        let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
        let side_name = if side == Side::Home { "home" } else { "away" };
        let name = format!("{side_name}-{hex}.{ext}");
        std::fs::create_dir_all(self.paths.logos()).map_err(|e| e.to_string())?;
        let path = self.paths.logos().join(&name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        if !studio_render::is_picture(&path) {
            let _ = std::fs::remove_file(&path);
            return Err("That image couldn't be opened.".into());
        }
        self.scoreboard.lock().unwrap().set_logo(side, &name);
        self.after_logo_change();
        Ok(())
    }

    /// Keep a picture for graphics (a sponsor logo, a player photo). Returns
    /// the name graphics use for it.
    pub fn add_media(&self, bytes: &[u8], original: &str) -> Result<String, String> {
        let ext = match bytes {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, ..] => "jpg",
            [b'G', b'I', b'F', ..] => "gif",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
            _ if original.to_ascii_lowercase().ends_with(".svg") && std::str::from_utf8(bytes).is_ok_and(|t| t.contains("<svg")) => "svg",
            _ => return Err("Use a PNG, JPEG, GIF, WebP or SVG image.".into()),
        };
        if bytes.len() > 20 * 1024 * 1024 {
            return Err("That image is over 20 MB.".into());
        }
        use sha2::Digest;
        let hash = sha2::Sha256::digest(bytes);
        let hex: String = hash.iter().take(6).map(|b| format!("{b:02x}")).collect();
        let stem = std::path::Path::new(original).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let stem = studio_core::settings::slugify(&stem);
        let name = format!("{stem}-{hex}.{ext}");
        std::fs::create_dir_all(self.paths.media()).map_err(|e| e.to_string())?;
        let path = self.paths.media().join(&name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        if ext != "svg" && !studio_render::is_picture(&path) {
            let _ = std::fs::remove_file(&path);
            return Err("That image couldn't be opened.".into());
        }
        Ok(name)
    }

    pub fn clear_logo(&self, side: Side) {
        self.scoreboard.lock().unwrap().set_logo(side, "");
        self.after_logo_change();
    }

    fn after_logo_change(&self) {
        // Remove logo files no team uses.
        let used: Vec<String> = {
            let sb = self.scoreboard.lock().unwrap();
            vec![sb.cfg.teams.home.logo.clone(), sb.cfg.teams.away.logo.clone()]
        };
        if let Ok(list) = std::fs::read_dir(self.paths.logos()) {
            for e in list.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if is_logo_name(&name) && !used.contains(&name) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        self.save();
    }

    pub fn logo_path(&self, side: Side) -> Option<std::path::PathBuf> {
        let sb = self.scoreboard.lock().unwrap();
        let name = if side == Side::Home { &sb.cfg.teams.home.logo } else { &sb.cfg.teams.away.logo };
        (!name.is_empty()).then(|| self.paths.logos().join(name))
    }

    pub fn feed_statuses(&self) -> Vec<(String, FeedStatus)> {
        self.feeds.lock().unwrap().iter().map(|h| (h.cfg.id.clone(), h.status())).collect()
    }

    /// The reader's newest video frame (for setting boxes up).
    pub fn reader_frame(&self) -> Option<Arc<crate::platform::OwnedFrame>> {
        self.reader.lock().unwrap().as_ref().and_then(|r| r.frame())
    }

    pub fn reader_status(&self) -> Option<ReaderStatus> {
        self.reader.lock().unwrap().as_ref().map(|r| r.status())
    }

    /// The link phones open, and the address it uses on this network.
    pub fn phone_link(&self) -> Option<String> {
        let s = self.settings.read().unwrap();
        if !s.phone.enabled {
            return None;
        }
        let ip = lan_address().unwrap_or_else(|| "127.0.0.1".into());
        Some(format!("http://{ip}:{}/?key={}", s.phone.port, s.phone.key))
    }

    pub fn key_ok(&self, key: &str) -> bool {
        let s = self.settings.read().unwrap();
        same(&s.phone.key, key)
    }

    /// The link other computers open for web control, when it's on.
    pub fn web_link(&self) -> Option<String> {
        let s = self.settings.read().unwrap();
        if !s.web.enabled {
            return None;
        }
        let ip = lan_address().unwrap_or_else(|| "127.0.0.1".into());
        Some(format!("http://{ip}:{}/app/?key={}", s.phone.port, s.web.key))
    }

    /// Is web control on, and is this its key (from the link, or typed as
    /// the access code, in any case and with spaces or dashes)?
    pub fn web_key_ok(&self, key: &str) -> bool {
        let s = self.settings.read().unwrap();
        let typed: String = key.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_lowercase();
        s.web.enabled && same(&s.web.key, &typed)
    }

    /// A computer used web control just now. Says so in the window the
    /// first time in a while it's heard from (other than this computer).
    pub(crate) fn web_seen(&self, from: std::net::IpAddr) {
        let now = std::time::Instant::now();
        let mut seen = self.web_seen.lock().unwrap();
        let new = seen.get(&from).is_none_or(|t| now.duration_since(*t) > Duration::from_secs(600));
        seen.insert(from, now);
        seen.retain(|_, t| now.duration_since(*t) < Duration::from_secs(3600));
        drop(seen);
        if new && !from.is_loopback() {
            self.notice(format!("A computer at {from} is using Quiver with web control."));
        }
    }

    /// The computers using web control now (heard from in the last 30 seconds).
    pub fn web_clients(&self) -> Vec<WebClient> {
        let now = std::time::Instant::now();
        let mut out: Vec<WebClient> = self
            .web_seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, t)| now.duration_since(**t) < Duration::from_secs(30))
            .map(|(ip, t)| WebClient { address: ip.to_string(), seen: now.duration_since(*t).as_secs() })
            .collect();
        out.sort_by(|a, b| a.address.cmp(&b.address));
        out
    }

    /// The fonts installed on this computer, for the designer on another one.
    pub fn font_families(&self) -> Vec<String> {
        self.fonts.read().unwrap().clone()
    }

    /// The app lists the installed fonts (on the main thread, on the Mac).
    pub fn set_font_families(&self, fonts: Vec<String>) {
        *self.fonts.write().unwrap() = fonts;
    }

    /// Something to tell the window's operator.
    pub fn notice(&self, text: String) {
        self.notices.lock().unwrap().push(text);
    }

    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut *self.notices.lock().unwrap())
    }

    /// What the controls show: the scoreboard and how everything's running.
    pub fn state(&self) -> Value {
        let now = clock::now_ms();
        let sb = self.scoreboard.lock().unwrap();
        let scoreboard = json!({
            "display": sb.display(now),
            "config": sb.cfg,
            "fields": sb.field_status(now),
            "clockRunning": sb.clock_running(),
        });
        drop(sb);
        let feeds: Vec<Value> = self.feed_statuses().into_iter().map(|(id, st)| json!({ "id": id, "status": st })).collect();
        let p = self.playout.lock().unwrap();
        let show = json!({
            "rundown": p.rundown,
            "buttons": p.buttons,
            "scorebug": p.scorebug,
            "cue": p.cue,
            // On air, by channel and then layer.
            "live": p.on_air(),
            "layers": studio_core::playout::LAYERS.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
            "channels": (1..=CHANNELS).map(|c| json!({ "id": c, "name": channel_name(c) })).collect::<Vec<_>>(),
        });
        drop(p);
        let graphics = self.graphics_link().map(|(base, token)| json!({ "base": base, "token": token }));
        json!({
            "version": self.version,
            "scoreboard": scoreboard,
            "show": show,
            "graphics": graphics,
            "feeds": feeds,
            "reader": self.reader_status(),
            "rtmpError": *self.rtmp_error.lock().unwrap(),
            "phoneError": *self.http_error.lock().unwrap(),
            "update": self.updater.state(),
            "account": self.account.state(),
            "rosters": self.rosters_state(),
        })
    }

    pub fn shutdown(&self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(t) = self.chores.lock().unwrap().take() {
            let _ = t.join();
        }
        self.account.stop();
        self.save();
        *self.reader.lock().unwrap() = None;
        self.feeds.lock().unwrap().clear();
        *self.rtmp.lock().unwrap() = None;
        *self.http.lock().unwrap() = None;
        *self.gfx.lock().unwrap() = None;
        self.platform.keep_running(false);
    }

    pub fn data_dir(&self) -> &Path {
        &self.paths.data
    }
}

/// Ten times a second: run the scoreboard's clock, and save changes a moment
/// after they stop coming.
fn chores(studio: std::sync::Weak<Studio>) {
    let mut dirty_at: Option<u64> = None;
    let mut update_check_at = clock::now_ms() + 8_000;
    let mut roster_check_at = 0;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let Some(s) = studio.upgrade() else { return };
        if s.stop.load(Ordering::SeqCst) {
            return;
        }
        let now = clock::now_ms();
        {
            let mut sb = s.scoreboard.lock().unwrap();
            sb.tick(now);
            if sb.take_dirty() {
                dirty_at = Some(now);
            }
        }
        let expired = s.playout.lock().unwrap().tick(now);
        if expired {
            let on = s.playout.lock().unwrap().is_live(SCOREBUG);
            let mut sb = s.scoreboard.lock().unwrap();
            if sb.cfg.show.bug != on {
                let _ = sb.update(&json!({ "show": { "bug": on } }), now);
            }
            drop(sb);
            dirty_at = Some(now);
        }
        // Once a second: a roster spreadsheet saved since it was last read
        // is read again, and the graphics linked to it follow.
        if now >= roster_check_at {
            roster_check_at = now + 1000;
            s.refresh_rosters(false);
            if s.apply_rosters() {
                dirty_at = Some(now);
            }
        }
        s.publish();
        if dirty_at.is_some_and(|t| now - t > 1000) {
            dirty_at = None;
            s.save();
        }
        if now >= update_check_at {
            update_check_at = now + 6 * 60 * 60 * 1000;
            let settings = s.settings.read().unwrap().updates.clone();
            if settings.auto {
                let u = s.updater.clone();
                std::thread::spawn(move || u.check(&settings.repo));
            }
        }
    }
}

/// This Mac's address on the local network (the one a phone would use).
/// Two keys compared without leaking where they differ.
fn same(want: &str, got: &str) -> bool {
    let (want, got) = (want.as_bytes(), got.as_bytes());
    want.len() == got.len() && want.iter().zip(got).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

pub fn lan_address() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    // No packet is sent: connecting a UDP socket just picks the route.
    sock.connect("192.0.2.1:9").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}
