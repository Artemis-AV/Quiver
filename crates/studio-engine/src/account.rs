//! Quiver's Artemis AV account, if the person wants one: signing in (in the
//! browser, with a code, so Quiver never sees their password), the choice to
//! sync and what to sync, and syncing in the background.

use crate::cloud::{default_server, Check, Cloud, CloudError};
use crate::paths::Paths;
use crate::studio::Studio;
use crate::sync::{self, Base, Hashes};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use studio_core::library::Part;

/// Whether this computer syncs, and which parts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Choice {
    pub on: bool,
    /// The show's graphics, the templates and the pictures.
    pub graphics: bool,
    /// The teams, the sport and the scorebug's look.
    pub teams: bool,
}

impl Default for Choice {
    fn default() -> Self {
        Choice { on: false, graphics: true, teams: true }
    }
}

impl Choice {
    pub fn parts(&self) -> BTreeSet<Part> {
        let mut p = BTreeSet::new();
        if self.graphics {
            p.insert(Part::Graphics);
        }
        if self.teams {
            p.insert(Part::Teams);
        }
        p
    }
}

/// account.json: who this computer is signed in as. Kept out of settings.json,
/// readable only by the person (on the Mac), and never synced.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Saved {
    pub server: String,
    /// The key the website gave Quiver; empty when signed out.
    pub token: String,
    pub name: String,
    pub email: String,
    /// The name this computer signed in under.
    pub device: String,
    pub sync: Choice,
}

/// How syncing is going, for the Settings card.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// off, waiting, syncing, ok, offline (it'll try again) or error.
    pub state: &'static str,
    pub message: String,
    /// When it last synced, in milliseconds since 1970.
    pub last: Option<u64>,
    /// How much of the account's library is used, and its size, in bytes.
    pub used: Option<u64>,
    pub limit: Option<u64>,
}

struct SigningIn {
    code: String,
    link: String,
    cancel: Arc<AtomicBool>,
}

pub struct Account {
    paths: Paths,
    version: String,
    saved: Mutex<Saved>,
    signing_in: Mutex<Option<SigningIn>>,
    /// Something to tell the person on the card: a sign-in turned down, or
    /// signed out by the website.
    notice: Mutex<Option<String>>,
    status: Mutex<Status>,
    /// Changes when someone signs in or out, so the sync starts afresh.
    generation: AtomicU64,
    wake: Mutex<bool>,
    woken: Condvar,
    stop: AtomicBool,
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// This computer's name, as the person knows it ("Dana's MacBook Air").
pub fn computer_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(find_computer_name).clone()
}

fn find_computer_name() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(o) = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output() {
            let name = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if o.status.success() && !name.is_empty() {
                return name;
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(name) = std::env::var("COMPUTERNAME") {
            if !name.trim().is_empty() {
                return name.trim().to_string();
            }
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        if let Ok(name) = std::fs::read_to_string("/etc/hostname") {
            if !name.trim().is_empty() {
                return name.trim().to_string();
            }
        }
    }
    "Quiver".into()
}

fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(windows) {
        "windows"
    } else {
        "other"
    }
}

/// The website's name, for messages ("artemis-av.com").
pub fn host_of(server: &str) -> String {
    server.split("://").nth(1).unwrap_or(server).split('/').next().unwrap_or_default().to_string()
}

/// Write a file only its owner can read (the key is in it).
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    #[cfg(not(unix))]
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Account {
    pub fn load(paths: &Paths, version: &str) -> Arc<Account> {
        let saved: Saved = std::fs::read(paths.account()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(Account {
            paths: paths.clone(),
            version: version.to_string(),
            saved: Mutex::new(saved),
            signing_in: Mutex::new(None),
            notice: Mutex::new(None),
            status: Mutex::new(Status { state: "off", ..Status::default() }),
            generation: AtomicU64::new(0),
            wake: Mutex::new(false),
            woken: Condvar::new(),
            stop: AtomicBool::new(false),
            worker: Mutex::new(None),
        })
    }

    /// Start syncing in the background (it waits while signed out or turned off).
    pub fn start(self: &Arc<Self>, studio: Weak<Studio>) {
        let me = Arc::downgrade(self);
        let handle = std::thread::Builder::new().name("sync".into()).spawn(move || work(me, studio)).expect("the sync thread");
        *self.worker.lock().unwrap() = Some(handle);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.poke();
        if let Some(h) = self.worker.lock().unwrap().take() {
            let _ = h.join();
        }
    }

    /// Sync as soon as possible.
    pub fn poke(&self) {
        *self.wake.lock().unwrap() = true;
        self.woken.notify_all();
    }

    /// Wait up to `d` for a poke. True if poked.
    fn wait(&self, d: Duration) -> bool {
        let w = self.wake.lock().unwrap();
        let (mut w, _) = self.woken.wait_timeout_while(w, d, |w| !*w).unwrap();
        std::mem::take(&mut *w)
    }

    pub fn saved(&self) -> Saved {
        self.saved.lock().unwrap().clone()
    }

    fn save(&self, s: &Saved) {
        let path = self.paths.account();
        let r = if *s == Saved::default() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            write_private(&path, &serde_json::to_vec_pretty(s).expect("the account serializes"))
        };
        if let Err(e) = r {
            log::error!("saving the account: {e}");
        }
    }

    fn set_status(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.status.lock().unwrap());
    }

    /// What the Settings card shows.
    pub fn state(&self) -> Value {
        let s = self.saved();
        let signing_in = self.signing_in.lock().unwrap().as_ref().map(|x| json!({ "code": x.code, "link": x.link }));
        let status = self.status.lock().unwrap().clone();
        json!({
            "signedIn": !s.token.is_empty(),
            "name": s.name,
            "email": s.email,
            "device": if s.device.is_empty() { computer_name() } else { s.device.clone() },
            "website": host_of(if s.server.is_empty() { crate::cloud::SERVER } else { &s.server }),
            "signingIn": signing_in,
            "notice": *self.notice.lock().unwrap(),
            "sync": s.sync,
            "status": status,
        })
    }

    /// Start signing in: Quiver gets a code, and the page to allow it on (for
    /// the browser). Checks back in the background until it's allowed, turned
    /// down or out of time.
    pub fn sign_in(self: &Arc<Self>) -> Result<Value, String> {
        self.sign_in_at(&default_server())
    }

    /// Sign in to the account server at `server` (another one than
    /// artemis-av.com is for testing).
    pub fn sign_in_at(self: &Arc<Self>, server: &str) -> Result<Value, String> {
        if let Some(x) = self.signing_in.lock().unwrap().as_ref() {
            return Ok(json!({ "code": x.code, "link": x.link }));
        }
        let server = server.trim_end_matches('/').to_string();
        let cloud = Cloud::new(&server, &self.version);
        let device = computer_name();
        let started = cloud.start_sign_in(&device, platform(), &self.version).map_err(|e| e.to_string())?;
        let cancel = Arc::new(AtomicBool::new(false));
        *self.signing_in.lock().unwrap() = Some(SigningIn { code: started.code.clone(), link: started.link.clone(), cancel: cancel.clone() });
        *self.notice.lock().unwrap() = None;
        let me = self.clone();
        let reply = json!({ "code": started.code, "link": started.link });
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(started.expires_in.clamp(60, 3600));
            let every = Duration::from_secs(started.interval.clamp(1, 30));
            let note = loop {
                std::thread::sleep(every);
                if cancel.load(Ordering::SeqCst) || me.stop.load(Ordering::SeqCst) {
                    break None;
                }
                if Instant::now() > deadline {
                    break Some("The code ran out of time. Choose Sign in to get a new one.".to_string());
                }
                match cloud.check_sign_in(&started.request) {
                    Ok(Check::Waiting) | Err(CloudError::Offline(_)) => continue,
                    Ok(Check::Allowed { token, name, email }) => {
                        let mut s = me.saved.lock().unwrap();
                        // The same account again keeps its choice of what to sync.
                        let sync = if s.email.eq_ignore_ascii_case(&email) { s.sync.clone() } else { Choice::default() };
                        *s = Saved { server: server.clone(), token, name, email, device: device.clone(), sync };
                        let copy = s.clone();
                        drop(s);
                        me.save(&copy);
                        me.generation.fetch_add(1, Ordering::SeqCst);
                        me.set_status(|st| *st = Status { state: if copy.sync.on { "waiting" } else { "off" }, ..Status::default() });
                        me.poke();
                        break None;
                    }
                    Ok(Check::Denied) => break Some(format!("Quiver wasn't allowed to sign in on {}.", host_of(&server))),
                    Ok(Check::Expired) => break Some("The code ran out of time. Choose Sign in to get a new one.".to_string()),
                    Err(e) => break Some(e.to_string()),
                }
            };
            let mut s = me.signing_in.lock().unwrap();
            if s.as_ref().is_some_and(|x| Arc::ptr_eq(&x.cancel, &cancel)) {
                *s = None;
            }
            drop(s);
            if note.is_some() {
                *me.notice.lock().unwrap() = note;
            }
        });
        Ok(reply)
    }

    pub fn cancel_sign_in(&self) {
        if let Some(x) = self.signing_in.lock().unwrap().take() {
            x.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Sign out: the key stops working on the website, and this computer stops
    /// syncing. Everything here stays.
    pub fn sign_out(&self) {
        self.cancel_sign_in();
        let s = std::mem::take(&mut *self.saved.lock().unwrap());
        self.save(&Saved::default());
        let _ = std::fs::remove_file(self.paths.sync_state());
        self.generation.fetch_add(1, Ordering::SeqCst);
        *self.notice.lock().unwrap() = None;
        self.set_status(|st| *st = Status { state: "off", ..Status::default() });
        if !s.token.is_empty() {
            let version = self.version.clone();
            std::thread::spawn(move || {
                if let Err(e) = Cloud::new(&s.server, &version).sign_out(&s.token) {
                    log::warn!("signing out on the website: {e}");
                }
            });
        }
        self.poke();
    }

    /// The website doesn't take the key any more (signed out there, a new
    /// password, the account deleted): signed out here too, remembering who
    /// it was and what they synced, for signing in again.
    fn signed_out_by_website(&self) {
        let mut s = self.saved.lock().unwrap();
        if s.token.is_empty() {
            return;
        }
        s.token.clear();
        let copy = s.clone();
        drop(s);
        self.save(&copy);
        self.generation.fetch_add(1, Ordering::SeqCst);
        *self.notice.lock().unwrap() = Some(format!(
            "Quiver was signed out of your account on {} (from your account page, or after a password change). Sign in again to keep syncing.",
            host_of(&copy.server)
        ));
        self.set_status(|st| *st = Status { state: "off", ..Status::default() });
    }

    /// Turn sync on or off, and choose what syncs.
    pub fn set_sync(&self, choice: Choice) -> Result<(), String> {
        let mut s = self.saved.lock().unwrap();
        if s.token.is_empty() {
            return Err("Sign in first.".into());
        }
        s.sync = choice;
        let copy = s.clone();
        drop(s);
        self.save(&copy);
        self.set_status(|st| {
            st.state = if copy.sync.on { "waiting" } else { "off" };
            st.message.clear();
        });
        self.poke();
        Ok(())
    }
}

/// How often a computer asks the account whether another one changed something.
pub const CHECK_EVERY: Duration = Duration::from_secs(20);

/// The background sync: a round when this computer changes something (once
/// it's settled for a couple of seconds), every 20 seconds to hear of changes
/// elsewhere, and when asked.
fn work(me: Weak<Account>, studio: Weak<Studio>) {
    let mut hashes = Hashes::default();
    let mut base: Option<(u64, Base)> = None;
    let mut cloud: Option<Cloud> = None;
    let mut next_check = Instant::now();
    let mut retry_at = Instant::now();
    let mut failures = 0u32;
    let mut last_local = None;
    let mut changed_at = Instant::now();
    let mut usage_at: Option<Instant> = None;
    loop {
        let Some(account) = me.upgrade() else { return };
        let poked = account.wait(Duration::from_secs(1));
        if account.stop.load(Ordering::SeqCst) {
            return;
        }
        let Some(studio) = studio.upgrade() else { return };
        let saved = account.saved();
        let parts = saved.sync.parts();
        if saved.token.is_empty() || !saved.sync.on || parts.is_empty() {
            base = None;
            last_local = None;
            failures = 0;
            if !saved.token.is_empty() && saved.sync.on {
                account.set_status(|st| {
                    st.state = "error";
                    st.message = "Choose what to sync.".into();
                });
            }
            continue;
        }
        let generation = account.generation.load(Ordering::SeqCst);
        if base.as_ref().map(|(g, _)| *g) != Some(generation) {
            base = Some((generation, Base::load(&studio.paths.sync_state())));
            next_check = Instant::now();
            retry_at = Instant::now();
            failures = 0;
            usage_at = None;
        }
        let (_, b) = base.as_mut().expect("loaded above");
        if cloud.as_ref().is_none_or(|c| c.server != saved.server) {
            cloud = Some(Cloud::new(&saved.server, &account.version));
        }
        let c = cloud.as_ref().expect("made above");
        // What's changed here since they last agreed?
        let local = sync::hashes_of(&sync::snapshot(&studio, &parts, &mut hashes));
        if last_local.as_ref() != Some(&local) {
            changed_at = Instant::now();
            last_local = Some(local.clone());
        }
        let mut agreed = b.list.hashes();
        agreed.retain(|k, _| studio_core::library::part_of(k).is_some_and(|p| parts.contains(&p)));
        let differs = b.parts != parts || agreed != local;
        let now = Instant::now();
        let due = poked || now >= next_check || (differs && now.duration_since(changed_at) >= Duration::from_secs(2));
        if !due || (!poked && now < retry_at) {
            continue;
        }
        account.set_status(|st| {
            st.state = "syncing";
            st.message.clear();
        });
        let who = sync::Who { token: &saved.token, email: &saved.email, device: &saved.device };
        match sync::round(&studio, c, &who, &parts, b, &mut hashes) {
            Ok(outcome) => {
                failures = 0;
                next_check = Instant::now() + CHECK_EVERY;
                retry_at = Instant::now();
                if outcome.took > 0 || outcome.pushed || usage_at.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
                    if let Ok(v) = c.account(&saved.token) {
                        let lib = &v["library"];
                        account.set_status(|st| {
                            st.used = lib["used"].as_u64();
                            st.limit = lib["limit"].as_u64();
                        });
                    }
                    usage_at = Some(Instant::now());
                }
                account.set_status(|st| {
                    st.state = "ok";
                    st.message.clear();
                    st.last = Some(now_ms());
                });
                if outcome.took > 0 {
                    log::info!("sync: took {} change(s) from the account", outcome.took);
                }
            }
            Err(CloudError::SignedOut) => account.signed_out_by_website(),
            Err(e) => {
                failures += 1;
                let wait = Duration::from_secs((15u64 << failures.min(5)).min(300));
                retry_at = Instant::now() + wait;
                next_check = retry_at;
                let message = e.to_string();
                log::warn!("sync: {message}");
                account.set_status(|st| {
                    // No internet at the gym is normal: everything here keeps working.
                    st.state = if matches!(e, CloudError::Offline(_)) { "offline" } else { "error" };
                    st.message = message;
                });
            }
        }
    }
}
