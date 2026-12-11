//! The app's window in an ordinary browser, against a real engine (no Mac
//! needed): serves app/ui with a stand-in for the app's commands. For
//! checking the window's layout and the graphics while developing. Web
//! control is on too, on the next port: it prints its link.
//!
//! cargo run -p studio-engine --example ui_server -- [port]   (then open http://127.0.0.1:port/)

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::sync::Arc;
use studio_core::playout::{Graphic, PlayoutAction};
use studio_core::roster::RosterLink;
use studio_core::{Action, Side};
use studio_engine::soft::SoftPlatform;
use studio_engine::{Paths, Studio};

const SHIM: &str = r#"<script>
window.__TAURI__ = { core: { invoke: async (cmd, args) => {
  const r = await fetch('/invoke/' + cmd, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(args || {}) });
  const v = await r.json();
  if (!r.ok) throw v;
  return v;
} } };
</script>"#;

fn ui_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/ui")
}

async fn index() -> Html<String> {
    let page = std::fs::read_to_string(ui_dir().join("index.html")).unwrap();
    Html(page.replace("<script src=\"gfx/ogfx.js\"></script>", &format!("{SHIM}\n<script src=\"gfx/ogfx.js\"></script>")))
}

async fn file(Path(path): Path<String>) -> Response {
    if path.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let kind = match path.rsplit('.').next() {
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("ttf") => "font/ttf",
        Some("html") => "text/html",
        _ => "application/octet-stream",
    };
    match std::fs::read(ui_dir().join(&path)) {
        Ok(b) => ([(header::CONTENT_TYPE, kind)], b).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

fn side(args: &Value) -> Side {
    if args["team"] == "away" {
        Side::Away
    } else {
        Side::Home
    }
}

async fn invoke(State(s): State<Arc<Studio>>, Path(cmd): Path<String>, Json(args): Json<Value>) -> Response {
    let e = |x: String| json!(x);
    let r: Result<Value, Value> = (|| {
        Ok(match cmd.as_str() {
            // The window here: its notices, and web control's link.
            "state" => {
                let mut v = studio_engine::web::state(&s);
                v["webLink"] = json!(s.web_link());
                v["webClients"] = json!(s.web_clients());
                v["notices"] = json!(s.take_notices());
                v
            }
            "sources" => {
                let mut v = studio_engine::web::sources(&s);
                v["webQr"] = json!(s.web_link().map(|l| studio_engine::web::qr_svg(&l)));
                v
            }
            // No file dialogs here: export answers the scene, import takes one.
            "export_template" => s.export_scene(args["id"].as_str().unwrap_or("")).map_err(e)?,
            "import_template" => match args.get("bundle") {
                Some(b) => s.import_scene(b).map_err(e)?,
                None => Value::Null,
            },
            "font_families" => json!(["Avenir Next", "Futura", "Gill Sans", "Helvetica Neue", "Impact", "Oswald", "SF Pro Display"]),
            "pick_media" => json!([]),
            // No file dialog here: the roster comes from QUIVER_UI_ROSTER, or
            // the path passed in.
            "pick_roster" => {
                let path = args["path"].as_str().map(str::to_string).or_else(|| std::env::var("QUIVER_UI_ROSTER").ok()).unwrap_or_default();
                if path.is_empty() {
                    json!(false)
                } else {
                    s.set_roster(side(&args), RosterLink { path, sheet: String::new() }).map_err(e)?;
                    json!(true)
                }
            }
            "open_roster" | "open_external" | "show_data_folder" => Value::Null,
            // Web control is set here, in the window.
            "save_general" if args["patch"].get("web").is_some() => {
                let on = args["patch"]["web"]["enabled"].as_bool().unwrap_or(false);
                s.update(|x| x.web.enabled = on).map_err(e)?;
                Value::Null
            }
            "new_web_link" => {
                s.update(|x| x.web.key = String::new()).map_err(e)?;
                Value::Null
            }
            // Everything else as web control does it. Signing in to the
            // account goes to QUIVER_ACCOUNT_SERVER (a website running on
            // this machine, say) when it's set.
            _ => return studio_engine::web::invoke(&s, &cmd, &args),
        })
    })();
    match r {
        Ok(v) => Json(v).into_response(),
        Err(v) => (StatusCode::BAD_REQUEST, Json(v)).into_response(),
    }
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(18700);
    let dir = std::env::temp_dir().join(format!("ui-server-{port}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let s = Studio::start(Arc::new(SoftPlatform), Paths::at(&dir), "3.0.0");
    // Web control, on the next port.
    s.update(|x| {
        x.phone.port = port + 1;
        x.web.enabled = true;
    })
    .unwrap();
    s.update_scoreboard(&json!({ "teams": { "home": { "name": "Hornets", "color": "#9038a6" }, "away": { "name": "Mountaineers", "color": "#498edc" } } })).unwrap();
    s.act(&Action::Score { team: Side::Home, delta: 10 }).unwrap();
    s.act(&Action::Score { team: Side::Home, delta: 10 }).unwrap();
    s.act(&Action::Score { team: Side::Home, delta: 10 }).unwrap();
    s.act(&Action::Score { team: Side::Away, delta: 7 }).unwrap();
    // A sample show.
    for (name, template, fields) in [
        ("", "lower-third-name", json!({ "name": "Coach Dana Price", "title": "Hornets head coach" })),
        ("", "lower-third-player", json!({ "number": "23", "name": "Jordan Smith", "details": "Senior · Guard", "stat": "18 PTS · 7 REB" })),
        ("Halftime", "fullscreen-score", json!({ "label": "Halftime" })),
    ] {
        let mut g: Graphic = serde_json::from_value(json!({ "name": name, "template": template, "fields": fields })).unwrap();
        g.layer = studio_engine::gfx::load_templates(std::path::Path::new("/none"))[template]["layer"].as_str().unwrap().to_string();
        s.show(&PlayoutAction::Save { item: g, list: "rundown".into() }).unwrap();
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let s2 = s.clone();
    rt.block_on(async move {
        let app = Router::new().route("/", get(index)).route("/invoke/{cmd}", post(invoke)).route("/{*path}", get(file)).with_state(s);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        println!("http://127.0.0.1:{port}/");
        println!("{}", s2.web_link().unwrap_or_default());
        axum::serve(listener, app).await.unwrap();
    });
}
