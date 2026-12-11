//! The show's graphics on this Mac: the runtime, the templates, what's on air
//! and the game's numbers, served to the pages the outputs capture (and the
//! app's monitors) by a small server only this Mac can reach.
//!
//! Pages follow along over server-sent events: everything once when they
//! connect, then whichever of templates, program and context changed.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use studio_core::scoreboard::{Display, TeamDisplay};
use tokio::sync::{oneshot, watch};

const PROGRAM_PAGE: &str = include_str!("../../../app/ui/gfx/program.html");
pub(crate) const RUNTIME: &str = include_str!("../../../app/ui/gfx/ogfx.js");
pub(crate) const STYLE: &str = include_str!("../../../app/ui/gfx/ogfx.css");
/// The fonts and sample pictures that come with the graphics, by path under gfx/.
pub(crate) const FILES: [(&str, &str, &[u8]); 18] = [
    ("fonts/Roboto-700Bold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Roboto-700Bold.ttf")),
    ("fonts/Roboto-800ExtraBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Roboto-800ExtraBold.ttf")),
    ("fonts/Roboto-900Black.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Roboto-900Black.ttf")),
    ("fonts/BarlowCondensed-SemiBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/BarlowCondensed-SemiBold.ttf")),
    ("fonts/BarlowCondensed-Bold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/BarlowCondensed-Bold.ttf")),
    ("fonts/BarlowCondensed-ExtraBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/BarlowCondensed-ExtraBold.ttf")),
    ("fonts/Montserrat-SemiBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Montserrat-SemiBold.ttf")),
    ("fonts/Montserrat-Bold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Montserrat-Bold.ttf")),
    ("fonts/Montserrat-ExtraBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Montserrat-ExtraBold.ttf")),
    ("fonts/SairaCondensed-SemiBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/SairaCondensed-SemiBold.ttf")),
    ("fonts/SairaCondensed-Bold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/SairaCondensed-Bold.ttf")),
    ("fonts/SairaCondensed-ExtraBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/SairaCondensed-ExtraBold.ttf")),
    ("fonts/Antonio-Variable.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Antonio-Variable.ttf")),
    ("samples/sponsor-1.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/sponsor-1.png")),
    ("samples/sponsor-2.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/sponsor-2.png")),
    ("samples/sponsor-3.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/sponsor-3.png")),
    ("samples/sponsor-4.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/sponsor-4.png")),
    ("samples/player.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/player.png")),
];

/// The templates that come with the app.
pub const BUILT_IN: [&str; 45] = [
    include_str!("../../../app/ui/gfx/templates/basketball-bold.json"),
    include_str!("../../../app/ui/gfx/templates/football-bold.json"),
    include_str!("../../../app/ui/gfx/templates/baseball-bold.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-name.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-player.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-clean.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-duo.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-headline.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-score.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-sponsor.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-score.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup-score.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-starting.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-lineup.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-stats.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-player.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-sponsors.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-points.json"),
    include_str!("../../../app/ui/gfx/templates/ticker-crawl.json"),
    include_str!("../../../app/ui/gfx/templates/ticker-flipper.json"),
    include_str!("../../../app/ui/gfx/templates/bug-sponsor.json"),
    include_str!("../../../app/ui/gfx/templates/bug-text.json"),
    include_str!("../../../app/ui/gfx/templates/bug-countdown.json"),
    include_str!("../../../app/ui/gfx/templates/bug-social.json"),

    // The looks: Slate, Glass, Edge and Ivory.
    include_str!("../../../app/ui/gfx/templates/basketball-slate.json"),
    include_str!("../../../app/ui/gfx/templates/football-slate.json"),
    include_str!("../../../app/ui/gfx/templates/baseball-slate.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-name-slate.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup-score-slate.json"),
    include_str!("../../../app/ui/gfx/templates/basketball-glass.json"),
    include_str!("../../../app/ui/gfx/templates/football-glass.json"),
    include_str!("../../../app/ui/gfx/templates/baseball-glass.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-name-glass.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup-score-glass.json"),
    include_str!("../../../app/ui/gfx/templates/basketball-edge.json"),
    include_str!("../../../app/ui/gfx/templates/football-edge.json"),
    include_str!("../../../app/ui/gfx/templates/baseball-edge.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-name-edge.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup-score-edge.json"),
    include_str!("../../../app/ui/gfx/templates/basketball-ivory.json"),
    include_str!("../../../app/ui/gfx/templates/football-ivory.json"),
    include_str!("../../../app/ui/gfx/templates/baseball-ivory.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-name-ivory.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup-score-ivory.json"),
];

/// The ids of the templates that come with the app.
pub fn built_in_ids() -> Vec<String> {
    BUILT_IN.iter().filter_map(|t| serde_json::from_str::<Value>(t).ok()?["id"].as_str().map(str::to_string)).collect()
}

/// Where each template comes from: "built-in", "changed" (a built-in one
/// saved over in the designer) or "custom" (made in the designer).
pub fn template_origins(dir: &std::path::Path) -> Map<String, Value> {
    let built_in = built_in_ids();
    let mut out: Map<String, Value> = built_in.iter().map(|id| (id.clone(), json!("built-in"))).collect();
    for (id, _) in load_folder(dir) {
        let origin = if built_in.contains(&id) { "changed" } else { "custom" };
        out.insert(id, json!(origin));
    }
    out
}

const CATEGORIES: [&str; 6] = ["scorebug", "lower-third", "fullscreen", "ticker", "bug", "other"];

/// The most a template may weigh, as JSON.
const MAX_TEMPLATE: usize = 2 * 1024 * 1024;

/// Check a template from the designer before it's saved: an id that names a
/// file safely, a name, a known category and layer, and elements. Anything
/// else in it is kept as it is (the runtime ignores what it doesn't know).
pub fn clean_template(t: &Value) -> Result<Value, String> {
    let mut t = t.clone();
    let o = t.as_object_mut().ok_or("That isn't a template.")?;
    let id = o.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') || id.starts_with('-') {
        return Err("The template's id must be lowercase letters, numbers and dashes.".into());
    }
    let name: String = o.get("name").and_then(Value::as_str).unwrap_or("").trim().chars().take(80).collect();
    if name.is_empty() {
        return Err("Give the template a name.".into());
    }
    o.insert("name".into(), json!(name));
    o.insert("format".into(), json!(1));
    o.insert("size".into(), json!([1920, 1080]));
    let layer = o.get("layer").and_then(Value::as_str).unwrap_or("");
    if !studio_core::playout::is_layer(layer) {
        o.insert("layer".into(), json!("lower-third"));
    }
    let category = o.get("category").and_then(Value::as_str).unwrap_or("");
    if !CATEGORIES.contains(&category) {
        o.insert("category".into(), json!("other"));
    }
    if !o.get("elements").is_some_and(Value::is_array) {
        return Err("The template has no elements.".into());
    }
    if !o.get("fields").is_none_or(Value::is_array) {
        o.insert("fields".into(), json!([]));
    }
    if t.to_string().len() > MAX_TEMPLATE {
        return Err("That template is too big to save (over 2 MB).".into());
    }
    Ok(t)
}

/// The templates saved in the designer, by id.
fn load_folder(dir: &std::path::Path) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    if let Ok(list) = std::fs::read_dir(dir) {
        let mut files: Vec<_> = list.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        files.sort();
        for path in files {
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
                Ok(t) => match t["id"].as_str() {
                    Some(id) if !id.is_empty() => out.push((id.to_string(), t)),
                    _ => log::warn!("template {} has no id", path.display()),
                },
                Err(e) => log::warn!("template {}: {e}", path.display()),
            }
        }
    }
    out
}

/// Save a template from the designer (over a built-in one of the same id,
/// which keeps the original to go back to).
pub fn save_template(dir: &std::path::Path, t: &Value) -> Result<Value, String> {
    let t = clean_template(t)?;
    let id = t["id"].as_str().unwrap_or_default();
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't save the template: {e}"))?;
    let path = dir.join(format!("{id}.json"));
    let tmp = dir.join(format!(".{id}.json.tmp"));
    let text = serde_json::to_string_pretty(&t).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("Couldn't save the template: {e}"))?;
    Ok(t)
}

/// Delete a template made in the designer, or put a changed built-in one
/// back the way it came.
pub fn delete_template(dir: &std::path::Path, id: &str) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err("There's no template by that name.".into());
    }
    let path = dir.join(format!("{id}.json"));
    if !path.exists() {
        return Err(if built_in_ids().iter().any(|b| b == id) {
            "That template comes with the app and can't be deleted.".into()
        } else {
            "There's no template by that name.".into()
        });
    }
    std::fs::remove_file(&path).map_err(|e| format!("Couldn't delete the template: {e}"))
}

const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "svg"];

/// A scene to share: its template and the pictures it uses, in one JSON file.
pub fn export_scene(templates: &Map<String, Value>, id: &str, media: &std::path::Path) -> Result<Value, String> {
    use base64::Engine;
    let t = templates.get(id).ok_or("There's no template by that name.")?.clone();
    let text = t.to_string();
    let mut pictures = Map::new();
    if let Ok(list) = std::fs::read_dir(media) {
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !text.contains(&name) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(e.path()) {
                pictures.insert(name, json!(base64::engine::general_purpose::STANDARD.encode(bytes)));
            }
        }
    }
    // "overlayStudio" too, so Overlay Studio (Quiver's name before) can still open it.
    Ok(json!({ "quiver": "scene", "overlayStudio": "scene", "version": 1, "template": t, "media": pictures }))
}

/// Bring in a shared scene: its pictures into the media folder, and the
/// template under an id of its own (a new one when that id is taken here).
pub fn import_scene(bundle: &Value, templates: &Map<String, Value>, dir: &std::path::Path, media: &std::path::Path) -> Result<Value, String> {
    use base64::Engine;
    let marked = bundle["quiver"] == "scene" || bundle["overlayStudio"] == "scene";
    if !marked || !bundle["template"].is_object() {
        return Err("That file isn't a Quiver scene.".into());
    }
    if let Some(pictures) = bundle["media"].as_object() {
        std::fs::create_dir_all(media).map_err(|e| format!("Couldn't keep the scene's pictures: {e}"))?;
        for (name, data) in pictures {
            let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) || name.contains("..") || !PICTURES.contains(&ext.as_str()) {
                continue;
            }
            let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_str().unwrap_or("")).map_err(|_| "A picture in that scene is damaged.")?;
            let path = media.join(name);
            // Pictures are named by what's in them, so one already here is the same picture.
            if bytes.len() <= 20 * 1024 * 1024 && !path.exists() {
                std::fs::write(&path, bytes).map_err(|e| format!("Couldn't keep the scene's pictures: {e}"))?;
            }
        }
    }
    let mut t = bundle["template"].clone();
    let id = t["id"].as_str().unwrap_or("").to_string();
    if id.is_empty() || templates.contains_key(&id) {
        let name = t["name"].as_str().unwrap_or("Scene").trim().to_string();
        let base: String = studio_core::settings::slugify(&name).chars().take(40).collect();
        t["id"] = json!(format!("{base}-{}", studio_core::lenient::random_hex(2)));
        if templates.values().any(|x| x["name"].as_str() == Some(name.as_str())) {
            t["name"] = json!(format!("{name} (imported)"));
        }
    }
    save_template(dir, &t)
}

/// All templates, by id: the built-in ones, then any in the templates folder.
pub fn load_templates(dir: &std::path::Path) -> Map<String, Value> {
    let mut all = Map::new();
    for text in BUILT_IN {
        if let Ok(t) = serde_json::from_str::<Value>(text) {
            if let Some(id) = t["id"].as_str() {
                all.insert(id.to_string(), t);
            }
        }
    }
    for (id, t) in load_folder(dir) {
        all.insert(id, t);
    }
    all
}

fn team(t: &TeamDisplay) -> Value {
    json!({
        "name": t.name, "color": t.color, "logo": t.logo, "score": t.score, "fouls": t.fouls, "bonus": t.bonus,
        "timeouts": t.timeouts, "possession": t.possession,
    })
}

/// Football's down and distance as a broadcast shows it: "1st & 10",
/// "3rd & Goal"; empty with no down.
fn down_distance(d: &Display) -> String {
    match (d.down.as_str(), d.to_go.as_str()) {
        ("", _) => String::new(),
        (down, "") => down.to_string(),
        (down, to_go) => format!("{down} & {to_go}"),
    }
}

/// 1 → "1st", 2 → "2nd", 12 → "12th"; anything else ("2nd", "OT") as it is.
fn ordinal(s: &str) -> String {
    match s.parse::<u32>() {
        Ok(n) => {
            let suffix = match (n % 10, n % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{n}{suffix}")
        }
        Err(_) => s.to_string(),
    }
}

/// Where the game is, in a few words, for a status line: "2nd · 4:32",
/// "End of 2nd" (the clock at zero), "Top 5th".
fn status(d: &Display) -> String {
    if d.sport.is_baseball() {
        let inning = ordinal(d.inning.trim());
        if inning.is_empty() {
            return String::new();
        }
        return format!("{} {inning}", if d.top { "Top" } else { "Bottom" });
    }
    let period = ordinal(d.period.trim());
    let clock = d.clock.trim();
    let at_zero = clock.chars().any(|c| c == '0') && clock.chars().all(|c| matches!(c, '0' | ':' | '.'));
    match (period.as_str(), clock) {
        ("", "") => String::new(),
        ("", clock) => clock.to_string(),
        (period, "") => period.to_string(),
        (period, _) if at_zero => format!("End of {period}"),
        (period, clock) => format!("{period} · {clock}"),
    }
}

/// The game's numbers as templates see them (`{game.home.score}`).
pub fn game_context(d: &Display) -> Value {
    let n = |s: &str| s.parse::<u32>().unwrap_or(0);
    json!({
        "game": {
            "sport": d.sport.id(),
            "home": team(&d.home),
            "away": team(&d.away),
            "status": status(d),
            "period": d.period,
            "clock": d.clock,
            "shotClock": d.shot_clock,
            "caption": d.caption,
            "showCaption": d.show_caption && !d.caption.trim().is_empty(),
            "showFouls": d.show_fouls,
            // Football
            "down": d.down,
            "toGo": d.to_go,
            "downDistance": down_distance(d),
            "ballOn": d.ball_on,
            "flag": d.flag,
            "playClock": d.shot_clock,
            // Baseball and softball
            "inning": d.inning,
            "top": d.top,
            "half": if d.top { "top" } else { "bottom" },
            "balls": n(&d.balls),
            "strikes": n(&d.strikes),
            "outs": n(&d.outs),
            "count": format!("{}-{}", n(&d.balls), n(&d.strikes)),
            "bases": { "first": d.bases[0], "second": d.bases[1], "third": d.bases[2] },
        }
    })
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub templates: Arc<Value>,
    pub templates_rev: u64,
    pub program: Arc<Value>,
    pub program_rev: u64,
    pub context: Arc<Value>,
    pub context_rev: u64,
}

/// The latest of everything, for the pages following along.
pub struct Hub {
    tx: watch::Sender<Snapshot>,
}

impl Default for Hub {
    fn default() -> Self {
        Hub { tx: watch::channel(Snapshot::default()).0 }
    }
}

impl Hub {
    pub fn snapshot(&self) -> Snapshot {
        self.tx.borrow().clone()
    }

    pub fn watch(&self) -> watch::Receiver<Snapshot> {
        self.tx.subscribe()
    }

    pub fn set_templates(&self, t: Value) {
        self.tx.send_modify(|s| {
            s.templates = Arc::new(t);
            s.templates_rev += 1;
        });
    }

    pub fn set_program(&self, p: Value) {
        self.tx.send_if_modified(|s| {
            if *s.program == p {
                return false;
            }
            s.program = Arc::new(p);
            s.program_rev += 1;
            true
        });
    }

    pub fn set_context(&self, c: Value) {
        self.tx.send_if_modified(|s| {
            if *s.context == c {
                return false;
            }
            s.context = Arc::new(c);
            s.context_rev += 1;
            true
        });
    }
}

pub struct GfxServer {
    pub port: u16,
    pub token: String,
    shutdown: Option<oneshot::Sender<()>>,
}

impl Drop for GfxServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

#[derive(Clone)]
struct AppState {
    hub: Arc<Hub>,
    token: Arc<String>,
    media: Arc<Vec<PathBuf>>,
}

#[derive(Deserialize)]
struct Token {
    #[serde(default)]
    t: String,
}

impl GfxServer {
    /// Serve on a free port, on this Mac only. `media` are the folders
    /// pictures (logos, sponsors) are looked up in, in order.
    pub fn start(rt: &tokio::runtime::Runtime, hub: Arc<Hub>, media: Vec<PathBuf>) -> Result<GfxServer, String> {
        let std_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("graphics server: {e}"))?;
        std_listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = std_listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = studio_core::lenient::random_hex(12);
        let _guard = rt.enter();
        let listener = tokio::net::TcpListener::from_std(std_listener).map_err(|e| e.to_string())?;
        let state = AppState { hub, token: Arc::new(token.clone()), media: Arc::new(media) };
        let app = Router::new()
            .route("/gfx/program.html", get(|| async { page("text/html; charset=utf-8", PROGRAM_PAGE.as_bytes()) }))
            .route("/gfx/ogfx.js", get(|| async { page("text/javascript; charset=utf-8", RUNTIME.as_bytes()) }))
            .route("/gfx/ogfx.css", get(|| async { page("text/css; charset=utf-8", STYLE.as_bytes()) }))
            .route("/gfx/{dir}/{file}", get(asset))
            .route("/gfx/events", get(events))
            .route("/media/{file}", get(media_file))
            .with_state(state);
        let (tx, rx) = oneshot::channel::<()>();
        rt.spawn(async move {
            let serve = axum::serve(listener, app).with_graceful_shutdown(async {
                let _ = rx.await;
            });
            if let Err(e) = serve.await {
                log::error!("graphics server: {e}");
            }
        });
        Ok(GfxServer { port, token, shutdown: Some(tx) })
    }

    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The page an output captures: one channel of the show's graphics,
    /// only the given layers (all when empty).
    pub fn program_url(&self, channel: u32, only: &[String]) -> String {
        program_page(&self.base(), &self.token, channel, only)
    }
}

/// The address of the graphics page for one channel (and some of its layers).
pub fn program_page(base: &str, token: &str, channel: u32, only: &[String]) -> String {
    let layers = if only.is_empty() { String::new() } else { format!("&layers={}", only.join(",")) };
    format!("{base}/gfx/program.html?t={token}&channel={channel}{layers}")
}

fn page(kind: &'static str, body: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-store")], body).into_response()
}

fn cors(mut r: Response) -> Response {
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r
}

async fn asset(Path((dir, file)): Path<(String, String)>) -> Response {
    let want = format!("{dir}/{file}");
    match FILES.iter().find(|(name, _, _)| *name == want) {
        Some((_, kind, bytes)) => cors(([(header::CONTENT_TYPE, *kind), (header::CACHE_CONTROL, "max-age=86400")], *bytes).into_response()),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn token_ok(st: &AppState, t: &str) -> bool {
    let want = st.token.as_bytes();
    let got = t.as_bytes();
    want.len() == got.len() && want.iter().zip(got).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

async fn media_file(State(st): State<AppState>, Path(file): Path<String>, Query(t): Query<Token>) -> Response {
    if !token_ok(&st, &t.t) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    cors(media_response(&st.media, &file))
}

/// A picture (a logo, a sponsor) by its bare file name, from the first of
/// `dirs` that has it.
pub(crate) fn media_response(dirs: &[PathBuf], file: &str) -> Response {
    // A bare file name: no folders, nothing hidden.
    if file.is_empty() || file.starts_with('.') || file.contains(['/', '\\']) || file.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    for dir in dirs {
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            let kind = match file.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
                Some("png") => "image/png",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("svg") => "image/svg+xml",
                Some("jpg" | "jpeg") => "image/jpeg",
                _ => "application/octet-stream",
            };
            return ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "max-age=3600")], Body::from(bytes)).into_response();
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

/// One message with whatever changed since `last` (everything when `last` is None).
fn message(s: &Snapshot, last: Option<&Snapshot>) -> Option<String> {
    let mut m = Map::new();
    if last.is_none_or(|l| l.templates_rev != s.templates_rev) {
        m.insert("templates".into(), (*s.templates).clone());
    }
    if last.is_none_or(|l| l.program_rev != s.program_rev) {
        m.insert("program".into(), (*s.program).clone());
    }
    if last.is_none_or(|l| l.context_rev != s.context_rev) {
        m.insert("context".into(), (*s.context).clone());
    }
    (!m.is_empty()).then(|| Value::Object(m).to_string())
}

async fn events(State(st): State<AppState>, Query(t): Query<Token>) -> Response {
    if !token_ok(&st, &t.t) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    cors(event_stream(&st.hub))
}

/// The graphics as server-sent events: everything once, then whatever changed.
pub(crate) fn event_stream(hub: &Hub) -> Response {
    let rx = hub.watch();
    let s: std::pin::Pin<Box<dyn Stream<Item = Result<Event, Infallible>> + Send>> = Box::pin(stream::unfold((rx, None::<Snapshot>), |(mut rx, last)| async move {
        loop {
            let now = rx.borrow_and_update().clone();
            if let Some(text) = message(&now, last.as_ref()) {
                return Some((Ok(Event::default().data(text)), (rx, Some(now))));
            }
            if rx.changed().await.is_err() {
                return None;
            }
        }
    }));
    Sse::new(s).keep_alive(KeepAlive::default()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_says_where_the_game_is() {
        use studio_core::scoreboard::{Scoreboard, Sport};
        let mut d = Scoreboard::new(Default::default()).display(0);
        d.period = "2nd".into();
        d.clock = "4:32".into();
        assert_eq!(status(&d), "2nd · 4:32");
        d.period = "3".into();
        d.clock = "0.0".into();
        assert_eq!(status(&d), "End of 3rd");
        d.clock = String::new();
        assert_eq!(status(&d), "3rd");
        d.period = "OT".into();
        d.clock = "1:05".into();
        assert_eq!(status(&d), "OT · 1:05");
        d.period = String::new();
        assert_eq!(status(&d), "1:05");
        d.sport = Sport::Baseball;
        d.inning = "5".into();
        d.top = true;
        assert_eq!(status(&d), "Top 5th");
        d.top = false;
        d.inning = "11".into();
        assert_eq!(game_context(&d)["game"]["status"], "Bottom 11th");
        d.inning = String::new();
        assert_eq!(status(&d), "");
    }

    #[test]
    fn every_built_in_template_is_listed_and_valid() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/ui/gfx/templates");
        let files: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".json")).collect();
        let all = load_templates(std::path::Path::new("/nonexistent"));
        assert_eq!(all.len(), files.len(), "each template file is in BUILT_IN");
        for (id, t) in &all {
            assert!(files.contains(&format!("{id}.json")), "{id}.json");
            assert!(t["name"].as_str().is_some_and(|n| !n.is_empty()), "{id} has a name");
            assert!(studio_core::playout::is_layer(t["layer"].as_str().unwrap_or("")), "{id} has a known layer");
            assert!(t["elements"].as_array().is_some_and(|e| !e.is_empty()), "{id} has elements");
        }
        assert!(all.contains_key(studio_core::playout::SCOREBUG_TEMPLATE));
    }

    #[test]
    fn designer_templates_save_delete_and_restore_built_ins() {
        let dir = std::env::temp_dir().join(format!("ogfx-templates-{}", studio_core::lenient::random_hex(6)));
        let built_in = load_templates(&dir)["lower-third-name"].clone();
        // A built-in one saved over is "changed", and comes back when deleted.
        let mut changed = built_in.clone();
        changed["name"] = json!("Name strap (ours)");
        save_template(&dir, &changed).unwrap();
        assert_eq!(load_templates(&dir)["lower-third-name"]["name"], "Name strap (ours)");
        assert_eq!(template_origins(&dir)["lower-third-name"], "changed");
        delete_template(&dir, "lower-third-name").unwrap();
        assert_eq!(load_templates(&dir)["lower-third-name"], built_in);
        assert_eq!(template_origins(&dir)["lower-third-name"], "built-in");
        assert!(delete_template(&dir, "lower-third-name").unwrap_err().contains("comes with the app"));
        // A new one is "custom"; what the designer can't save safely is refused.
        let mut mine = built_in.clone();
        mine["id"] = json!("my-strap");
        mine["category"] = json!("mystery");
        mine["layer"] = json!("nowhere");
        mine["extra"] = json!({ "kept": true });
        let saved = save_template(&dir, &mine).unwrap();
        assert_eq!((saved["category"].as_str(), saved["layer"].as_str()), (Some("other"), Some("lower-third")));
        assert_eq!(load_templates(&dir)["my-strap"]["extra"]["kept"], true);
        assert_eq!(template_origins(&dir)["my-strap"], "custom");
        for bad in ["../evil", "UPPER", "", "-x"] {
            let mut t = mine.clone();
            t["id"] = json!(bad);
            assert!(save_template(&dir, &t).is_err(), "{bad:?}");
        }
        let mut nameless = mine.clone();
        nameless["name"] = json!("  ");
        assert!(save_template(&dir, &nameless).is_err());
        assert!(save_template(&dir, &json!({ "id": "x", "name": "x" })).is_err(), "no elements");
        assert!(delete_template(&dir, "../settings").is_err());
        delete_template(&dir, "my-strap").unwrap();
        assert!(!load_templates(&dir).contains_key("my-strap"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scenes_export_with_their_pictures_and_import_beside_the_original() {
        let root = std::env::temp_dir().join(format!("ogfx-share-{}", studio_core::lenient::random_hex(6)));
        let (dir, media) = (root.join("templates"), root.join("media"));
        std::fs::create_dir_all(&media).unwrap();
        std::fs::write(media.join("sponsor-ab12cd.png"), b"\x89PNG fake").unwrap();
        std::fs::write(media.join("unused-ffffff.png"), b"\x89PNG other").unwrap();
        let mut t = load_templates(&dir)["bug-sponsor"].clone();
        t["id"] = json!("our-bug");
        t["fields"][1]["default"] = json!("sponsor-ab12cd.png");
        save_template(&dir, &t).unwrap();
        let bundle = export_scene(&load_templates(&dir), "our-bug", &media).unwrap();
        let pics = bundle["media"].as_object().unwrap();
        assert_eq!(pics.keys().collect::<Vec<_>>(), vec!["sponsor-ab12cd.png"], "only the pictures it uses");
        // On another Mac: the picture arrives, the template keeps its id.
        let root2 = std::env::temp_dir().join(format!("ogfx-share-{}", studio_core::lenient::random_hex(6)));
        let (dir2, media2) = (root2.join("templates"), root2.join("media"));
        let got = import_scene(&bundle, &load_templates(&dir2), &dir2, &media2).unwrap();
        assert_eq!(got["id"], "our-bug");
        assert_eq!(std::fs::read(media2.join("sponsor-ab12cd.png")).unwrap(), b"\x89PNG fake");
        // Here, where it already is: a copy beside it.
        let again = import_scene(&bundle, &load_templates(&dir), &dir, &media).unwrap();
        assert_ne!(again["id"], "our-bug");
        assert!(again["name"].as_str().unwrap().ends_with("(imported)"));
        // Not a scene, or a picture trying to leave the folder.
        assert!(import_scene(&json!({ "template": {} }), &Map::new(), &dir2, &media2).is_err());
        let mut sneaky = bundle.clone();
        sneaky["media"] = json!({ "../escape.png": "aGk=" });
        sneaky["template"]["id"] = json!("sneaky");
        import_scene(&sneaky, &load_templates(&dir2), &dir2, &media2).unwrap();
        assert!(!root2.join("escape.png").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn messages_carry_only_what_changed() {
        let hub = Hub::default();
        hub.set_templates(json!({ "t": 1 }));
        hub.set_program(json!({ "live": {} }));
        hub.set_context(json!({ "game": {} }));
        let a = hub.snapshot();
        let first: Value = serde_json::from_str(&message(&a, None).unwrap()).unwrap();
        assert!(first.get("templates").is_some() && first.get("program").is_some() && first.get("context").is_some());
        assert!(message(&a, Some(&a)).is_none());
        hub.set_context(json!({ "game": {} }));
        assert!(message(&hub.snapshot(), Some(&a)).is_none(), "the same context isn't news");
        hub.set_context(json!({ "game": { "clock": "4:59" } }));
        let b: Value = serde_json::from_str(&message(&hub.snapshot(), Some(&a)).unwrap()).unwrap();
        assert!(b.get("context").is_some() && b.get("program").is_none() && b.get("templates").is_none());
    }
}
