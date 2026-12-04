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
const RUNTIME: &str = include_str!("../../../app/ui/gfx/ogfx.js");
const STYLE: &str = include_str!("../../../app/ui/gfx/ogfx.css");
const FILES: [(&str, &str, &[u8]); 5] = [
    ("fonts/Roboto-700Bold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Roboto-700Bold.ttf")),
    ("fonts/Roboto-800ExtraBold.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Roboto-800ExtraBold.ttf")),
    ("fonts/Roboto-900Black.ttf", "font/ttf", include_bytes!("../../../app/ui/gfx/fonts/Roboto-900Black.ttf")),
    ("samples/sponsor-1.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/sponsor-1.png")),
    ("samples/sponsor-2.png", "image/png", include_bytes!("../../../app/ui/gfx/samples/sponsor-2.png")),
];

/// The templates that come with the app.
pub const BUILT_IN: [&str; 8] = [
    include_str!("../../../app/ui/gfx/templates/basketball-bold.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-name.json"),
    include_str!("../../../app/ui/gfx/templates/lower-third-player.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-score.json"),
    include_str!("../../../app/ui/gfx/templates/fullscreen-matchup.json"),
    include_str!("../../../app/ui/gfx/templates/ticker-crawl.json"),
    include_str!("../../../app/ui/gfx/templates/bug-sponsor.json"),
    include_str!("../../../app/ui/gfx/templates/bug-text.json"),
];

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
    if let Ok(list) = std::fs::read_dir(dir) {
        let mut files: Vec<_> = list.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        files.sort();
        for path in files {
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
                Ok(t) => match t["id"].as_str() {
                    Some(id) if !id.is_empty() => {
                        all.insert(id.to_string(), t);
                    }
                    _ => log::warn!("template {} has no id", path.display()),
                },
                Err(e) => log::warn!("template {}: {e}", path.display()),
            }
        }
    }
    all
}

fn team(t: &TeamDisplay) -> Value {
    json!({ "name": t.name, "color": t.color, "logo": t.logo, "score": t.score, "fouls": t.fouls, "bonus": t.bonus })
}

/// The game's numbers as templates see them (`{game.home.score}`).
pub fn game_context(d: &Display) -> Value {
    json!({
        "game": {
            "sport": "basketball",
            "home": team(&d.home),
            "away": team(&d.away),
            "period": d.period,
            "clock": d.clock,
            "shotClock": d.shot_clock,
            "caption": d.caption,
            "showCaption": d.show_caption && !d.caption.trim().is_empty(),
            "showFouls": d.show_fouls,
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

    /// The page an output captures: the show's graphics at its size, only
    /// the given layers (all when empty).
    pub fn program_url(&self, only: &[String]) -> String {
        let layers = if only.is_empty() { String::new() } else { format!("&layers={}", only.join(",")) };
        format!("{}/gfx/program.html?t={}{layers}", self.base(), self.token)
    }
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
    // A bare file name: no folders, nothing hidden.
    if file.is_empty() || file.starts_with('.') || file.contains(['/', '\\']) || file.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    for dir in st.media.iter() {
        if let Ok(bytes) = std::fs::read(dir.join(&file)) {
            let kind = match file.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
                Some("png") => "image/png",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("svg") => "image/svg+xml",
                Some("jpg" | "jpeg") => "image/jpeg",
                _ => "application/octet-stream",
            };
            return cors(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "max-age=3600")], Body::from(bytes)).into_response());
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
    let rx = st.hub.watch();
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
    cors(Sse::new(s).keep_alive(KeepAlive::default()).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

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
