//! The app's window in an ordinary browser, against a real engine (no Mac
//! needed): serves app/ui with a stand-in for the app's commands. For
//! checking the window's layout and the graphics while developing.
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
    let r: Result<Value, Value> = (|| {
        let e = |x: String| json!(x);
        Ok(match cmd.as_str() {
            "state" => {
                let mut v = s.state();
                v["settings"] = serde_json::to_value(s.settings()).unwrap_or_default();
                v["phoneLink"] = json!(s.phone_link());
                v["notices"] = json!(s.take_notices());
                v
            }
            "sources" => json!({ "screens": [], "cameras": [], "ndiSources": [], "ndi": null, "lanAddress": null, "phoneQr": null, "dataDir": s.data_dir() }),
            "graphics" => Value::Object(s.templates()),
            "template_origins" => Value::Object(s.template_origins()),
            "save_template" => s.save_template(&args["template"]).map_err(e)?,
            "delete_template" => {
                s.delete_template(args["id"].as_str().unwrap_or("")).map_err(e)?;
                Value::Null
            }
            // No file dialogs here: export answers the scene, import takes one.
            "export_template" => s.export_scene(args["id"].as_str().unwrap_or("")).map_err(e)?,
            "import_template" => match args.get("bundle") {
                Some(b) => s.import_scene(b).map_err(e)?,
                None => Value::Null,
            },
            "font_families" => json!(["Avenir Next", "Futura", "Gill Sans", "Helvetica Neue", "Impact", "Oswald", "SF Pro Display"]),
            "show" => {
                let a: PlayoutAction = serde_json::from_value(args["action"].clone()).map_err(|x| e(x.to_string()))?;
                s.show(&a).map_err(e)?;
                Value::Null
            }
            "act" => {
                let a: Action = serde_json::from_value(args["action"].clone()).map_err(|x| e(x.to_string()))?;
                s.act(&a).map_err(e)?;
                Value::Null
            }
            "update_scoreboard" => {
                s.update_scoreboard(&args["patch"]).map_err(e)?;
                Value::Null
            }
            "save_feed" => {
                let f = serde_json::from_value(args["feed"].clone()).map_err(|x| e(x.to_string()))?;
                json!(s.set_feed(f).map_err(|x| json!(x))?)
            }
            "remove_feed" => {
                s.remove_feed(args["id"].as_str().unwrap_or("")).map_err(e)?;
                Value::Null
            }
            "save_reader" => {
                let r = serde_json::from_value(args["reader"].clone()).map_err(|x| e(x.to_string()))?;
                s.update(|st| st.reader = r).map_err(e)?;
                Value::Null
            }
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
            "set_roster_sheet" => {
                let side = side(&args);
                let path = s.roster_path(side).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                s.set_roster(side, RosterLink { path, sheet: args["sheet"].as_str().unwrap_or("").to_string() }).map_err(e)?;
                Value::Null
            }
            "clear_roster" => {
                s.set_roster(side(&args), RosterLink::default()).map_err(e)?;
                Value::Null
            }
            "open_roster" => Value::Null,
            // The account: signing in goes to QUIVER_ACCOUNT_SERVER (a website
            // running on this machine, say) when it's set.
            "account_sign_in" => s.account.sign_in().map_err(e)?,
            "account_cancel_sign_in" => {
                s.account.cancel_sign_in();
                Value::Null
            }
            "account_sign_out" => {
                s.account.sign_out();
                Value::Null
            }
            "account_set_sync" => {
                let c = serde_json::from_value(args["choice"].clone()).map_err(|x| e(x.to_string()))?;
                s.account.set_sync(c).map_err(e)?;
                Value::Null
            }
            "account_sync_now" => {
                s.account.poke();
                Value::Null
            }
            _ => Value::Null,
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
    rt.block_on(async move {
        let app = Router::new().route("/", get(index)).route("/invoke/{cmd}", post(invoke)).route("/{*path}", get(file)).with_state(s);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        println!("http://127.0.0.1:{port}/");
        axum::serve(listener, app).await.unwrap();
    });
}
