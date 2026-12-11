//! Web control: Quiver's whole window in a web browser on another computer
//! on the network, running the show on this one. It's served with the phone
//! controls, on the same port, under /app, to whoever opens its link or types
//! its access code. That's a key of its own, so the phone link alone can't
//! run everything.
//!
//! The window's own files are served as they are, with web.js in front of
//! them. It sends each of the window's commands here, and turns the window's
//! file dialogs into uploads from (and downloads to) the computer the
//! browser is on. Signing in sets a cookie, so the key doesn't stay in the
//! address bar. A new link (a new key) signs every browser out.

use crate::http::{fail, logo_response, mjpeg, AppState};
use crate::studio::{lan_address, Studio};
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use studio_core::playout::PlayoutAction;
use studio_core::roster::{RosterLink, EXTENSIONS};
use studio_core::settings::{Feed, ReaderSettings, Settings};
use studio_core::{Action, Side};
use studio_mac::ndi;

const INDEX: &str = include_str!("../../../app/ui/index.html");
const SIGN_IN: &str = include_str!("../web/sign-in.html");
/// The window's files, by path under /app.
const FILES: [(&str, &str, &str); 5] = [
    ("app.css", "text/css; charset=utf-8", include_str!("../../../app/ui/app.css")),
    ("app.js", "text/javascript; charset=utf-8", include_str!("../../../app/ui/app.js")),
    ("show.js", "text/javascript; charset=utf-8", include_str!("../../../app/ui/show.js")),
    ("design.js", "text/javascript; charset=utf-8", include_str!("../../../app/ui/design.js")),
    ("web.js", "text/javascript; charset=utf-8", include_str!("../web/web.js")),
];
const ICON: &[u8] = include_bytes!("../../../app/icons/32x32.png");
const COOKIE: &str = "quiver_web";
const MB: u64 = 1024 * 1024;

/// What to call the computer Quiver runs on.
const HOST: &str = if cfg!(windows) { "PC" } else { "Mac" };

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/app", get(|| async { Redirect::permanent("/app/") }))
        .route("/app/", get(index))
        .route("/app/sign-in", post(sign_in))
        .route("/app/sign-out", post(sign_out))
        .route("/app/api/{cmd}", post(api).layer(DefaultBodyLimit::max(64 * MB as usize)))
        .route("/app/upload/{kind}", post(upload).layer(DefaultBodyLimit::disable()))
        .route("/app/download/scene/{id}", get(download_scene))
        .route("/app/download/roster/{team}", get(download_roster))
        .route("/app/preview/{id}", get(preview))
        .route("/app/logo/{side}", get(logo))
        .route("/app/media/{file}", get(media))
        .route("/app/gfx/events", get(gfx_events))
        .route("/app/{*path}", get(file))
        // Quiver's icon, for the browser's tab (the phone page's too).
        .route("/favicon.ico", get(|| async { ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=86400")], ICON) }))
}

// ---- signing in ----------------------------------------------------------------------------

fn closing() -> Response {
    fail(StatusCode::SERVICE_UNAVAILABLE, "Quiver is closing.").into_response()
}

/// This browser's key, from its cookie.
fn cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| {
            let (k, v) = kv.trim().split_once('=')?;
            (k == COOKIE).then(|| v.to_string())
        })
}

fn set_cookie(key: &str) -> String {
    format!("{COOKIE}={key}; Path=/app; HttpOnly; SameSite=Strict; Max-Age=31536000")
}

/// The studio, when web control is on and this browser is signed in. Asking
/// for a change also needs the X-Quiver header, which a page on another site
/// can't send here.
fn signed_in(st: &AppState, headers: &HeaderMap, change: bool) -> Result<Arc<Studio>, Response> {
    let s = st.studio.upgrade().ok_or_else(closing)?;
    if !s.settings_read(|x| x.web.enabled) {
        return Err(fail(StatusCode::UNAUTHORIZED, &format!("Web control is off. Turn it on in Quiver's Settings on the {HOST}.")).into_response());
    }
    if !cookie(headers).is_some_and(|k| s.web_key_ok(&k)) {
        return Err(fail(StatusCode::UNAUTHORIZED, "Sign in to web control again.").into_response());
    }
    if change && headers.get("x-quiver").is_none() {
        return Err(fail(StatusCode::FORBIDDEN, "Not from Quiver's own page.").into_response());
    }
    Ok(s)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The sign-in page: an access code to type, and why it's showing.
fn sign_in_page(code: StatusCode, message: &str, open: bool) -> Response {
    let page = SIGN_IN.replace("{{host}}", HOST).replace("{{message}}", &escape(message)).replace("{{disabled}}", if open { "" } else { "disabled" });
    (code, [(header::CACHE_CONTROL, "no-store")], Html(page)).into_response()
}

/// The window's page, with web.js in front of its scripts.
fn index_page(s: &Studio) -> String {
    let info = json!({ "host": if cfg!(windows) { "windows" } else { "mac" }, "version": s.version });
    INDEX.replace("<title>Quiver</title>", "<title>Quiver web control</title>").replacen(
        "<script src=\"gfx/ogfx.js\"></script>",
        &format!("<script>window.QUIVER_WEB = {info};</script>\n<script src=\"web.js\"></script>\n<script src=\"gfx/ogfx.js\"></script>"),
        1,
    )
}

#[derive(Deserialize)]
struct LinkKey {
    key: Option<String>,
}

async fn index(State(st): State<AppState>, ConnectInfo(from): ConnectInfo<SocketAddr>, Query(q): Query<LinkKey>, headers: HeaderMap) -> Response {
    let Some(s) = st.studio.upgrade() else { return closing() };
    if !s.settings_read(|x| x.web.enabled) {
        return sign_in_page(StatusCode::FORBIDDEN, &format!("Web control is off. Turn it on in Quiver's Settings on the {HOST}."), false);
    }
    // The link: sign in, then drop the key from the address.
    if let Some(key) = q.key {
        if !s.web_key_ok(&key) {
            return sign_in_page(StatusCode::UNAUTHORIZED, &format!("That link is out of date. Get the new one from Quiver's Settings on the {HOST}."), true);
        }
        s.web_seen(from.ip());
        let key = s.settings_read(|x| x.web.key.clone());
        return (StatusCode::SEE_OTHER, [(header::LOCATION, "/app/".to_string()), (header::SET_COOKIE, set_cookie(&key))]).into_response();
    }
    if cookie(&headers).is_some_and(|k| s.web_key_ok(&k)) {
        s.web_seen(from.ip());
        return ([(header::CACHE_CONTROL, "no-store")], Html(index_page(&s))).into_response();
    }
    sign_in_page(StatusCode::OK, "", true)
}

async fn sign_in(State(st): State<AppState>, ConnectInfo(from): ConnectInfo<SocketAddr>, Json(body): Json<Value>) -> Response {
    let Some(s) = st.studio.upgrade() else { return closing() };
    let code = body["code"].as_str().unwrap_or("");
    if !s.web_key_ok(code) {
        // Slow down guessing.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let why = if s.settings_read(|x| x.web.enabled) {
            format!("That code isn't right. It's in Quiver's Settings on the {HOST}, under Web control.")
        } else {
            format!("Web control is off. Turn it on in Quiver's Settings on the {HOST}.")
        };
        return fail(StatusCode::UNAUTHORIZED, &why).into_response();
    }
    s.web_seen(from.ip());
    let key = s.settings_read(|x| x.web.key.clone());
    ([(header::SET_COOKIE, set_cookie(&key))], Json(json!({ "ok": true }))).into_response()
}

async fn sign_out() -> Response {
    ([(header::SET_COOKIE, format!("{COOKIE}=; Path=/app; HttpOnly; SameSite=Strict; Max-Age=0"))], Json(json!({ "ok": true }))).into_response()
}

// ---- the window's files ----------------------------------------------------------------------

fn asset(path: &str) -> Option<(&'static str, &'static [u8], bool)> {
    if let Some((_, kind, text)) = FILES.iter().find(|(name, _, _)| *name == path) {
        return Some((kind, text.as_bytes(), false));
    }
    match path {
        "gfx/ogfx.js" => return Some(("text/javascript; charset=utf-8", crate::gfx::RUNTIME.as_bytes(), false)),
        "gfx/ogfx.css" => return Some(("text/css; charset=utf-8", crate::gfx::STYLE.as_bytes(), false)),
        _ => {}
    }
    let rest = path.strip_prefix("gfx/")?;
    crate::gfx::FILES.iter().find(|(name, _, _)| *name == rest).map(|(_, kind, bytes)| (*kind, *bytes, true))
}

async fn file(State(st): State<AppState>, Path(path): Path<String>, headers: HeaderMap) -> Response {
    if let Err(r) = signed_in(&st, &headers, false) {
        return r;
    }
    match asset(&path) {
        // The window's code is checked each time (it changes with updates);
        // fonts and sample pictures are kept a day.
        Some((kind, bytes, keep)) => ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, if keep { "max-age=86400" } else { "no-cache" })], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn preview(State(st): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    match signed_in(&st, &headers, false) {
        Ok(s) => mjpeg(&s, &id),
        Err(r) => r,
    }
}

async fn logo(State(st): State<AppState>, Path(side): Path<String>, headers: HeaderMap) -> Response {
    let s = match signed_in(&st, &headers, false) {
        Ok(s) => s,
        Err(r) => return r,
    };
    logo_response(&s, &side).unwrap_or_else(IntoResponse::into_response)
}

async fn media(State(st): State<AppState>, Path(file): Path<String>, headers: HeaderMap) -> Response {
    match signed_in(&st, &headers, false) {
        Ok(s) => crate::gfx::media_response(&[s.paths.media(), s.paths.logos()], &file),
        Err(r) => r,
    }
}

/// The graphics, for the program monitor (the graphics server is this computer's alone).
async fn gfx_events(State(st): State<AppState>, headers: HeaderMap) -> Response {
    match signed_in(&st, &headers, false) {
        Ok(s) => crate::gfx::event_stream(&s.hub),
        Err(r) => r,
    }
}

// ---- the window's commands ------------------------------------------------------------------

async fn api(State(st): State<AppState>, ConnectInfo(from): ConnectInfo<SocketAddr>, Path(cmd): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    let s = match signed_in(&st, &headers, true) {
        Ok(s) => s,
        Err(r) => return r,
    };
    s.web_seen(from.ip());
    let args: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return fail(StatusCode::BAD_REQUEST, &e.to_string()).into_response(),
        }
    };
    // Off the server's threads: some commands wait on files or the network,
    // and the graphics' events go out on these threads too.
    match tokio::task::spawn_blocking(move || invoke(&s, &cmd, &args)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(v)) => (StatusCode::BAD_REQUEST, Json(v)).into_response(),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "That went wrong in Quiver.").into_response(),
    }
}

fn side(team: &str) -> Side {
    if team == "away" {
        Side::Away
    } else {
        Side::Home
    }
}

/// What the window shows (without its notices: those are for the window on
/// this computer).
pub fn state(s: &Studio) -> Value {
    let mut v = s.state();
    v["settings"] = serde_json::to_value(s.settings()).unwrap_or_default();
    v["phoneLink"] = json!(s.phone_link());
    v["notices"] = json!([]);
    v
}

/// The slower lists the setup screens show: displays, cameras, NDI sources.
pub fn sources(s: &Studio) -> Value {
    let lib = s.settings_read(|x| x.ndi_lib_path.clone());
    json!({
        "screens": s.platform.screens(),
        "cameras": s.platform.cameras(),
        "ndiSources": ndi_sources(&lib),
        "ndi": ndi_info(&lib),
        "lanAddress": lan_address(),
        "phoneQr": s.phone_link().map(|l| qr_svg(&l)),
        "dataDir": s.data_dir(),
    })
}

/// A QR code for a link, as SVG.
pub fn qr_svg(link: &str) -> String {
    qrcode::QrCode::new(link.as_bytes())
        .map(|c| c.render::<qrcode::render::svg::Color>().min_dimensions(180, 180).quiet_zone(true).build())
        .unwrap_or_default()
}

/// Whether NDI is installed here, and which version.
pub fn ndi_info(path: &str) -> Value {
    let lib = (!path.is_empty()).then(|| PathBuf::from(path));
    match ndi::load(lib.as_deref()) {
        Ok(n) => json!({ "ok": true, "version": n.version, "path": n.path }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

/// The NDI sources on the network.
pub fn ndi_sources(path: &str) -> Vec<String> {
    static FINDER: OnceLock<Mutex<Option<ndi::Finder>>> = OnceLock::new();
    let mut f = FINDER.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if f.is_none() {
        let lib = (!path.is_empty()).then(|| PathBuf::from(path));
        if let Ok(n) = ndi::load(lib.as_deref()) {
            *f = ndi::Finder::new(n).ok();
        }
    }
    f.as_ref().map(|f| f.sources()).unwrap_or_default()
}

/// The Settings tab's own settings, from another computer: phone control and
/// updates, the RTMP port and where NDI is. Web control, opening at login and
/// the port both controls use are set on this computer itself.
fn save_general(s: &Studio, patch: &Value) -> Result<(), String> {
    let here = |what: &str| Err(format!("{what} is set on the {HOST} running Quiver."));
    if patch.get("web").is_some() {
        return here("Web control");
    }
    if patch.get("openAtLogin").is_some() {
        return here("Opening Quiver at login");
    }
    let before = s.settings();
    if patch["phone"].get("port").is_some_and(|p| p.as_u64() != Some(before.phone.port as u64)) {
        return here("The port for phone and web control");
    }
    let mut v = serde_json::to_value(&before).map_err(|e| e.to_string())?;
    for key in ["phone", "updates"] {
        if let (Some(obj), Some(p)) = (v.get_mut(key).and_then(Value::as_object_mut), patch.get(key).and_then(Value::as_object)) {
            for (k, val) in p {
                obj.insert(k.clone(), val.clone());
            }
        }
    }
    for key in ["rtmpPort", "ndiLibPath"] {
        if let Some(val) = patch.get(key) {
            v[key] = val.clone();
        }
    }
    let next: Settings = serde_json::from_value(v).map_err(|e| e.to_string())?;
    s.update(|x| {
        x.phone = next.phone;
        x.updates = next.updates;
        x.rtmp_port = next.rtmp_port;
        x.ndi_lib_path = next.ndi_lib_path;
    })
}

/// One of the window's commands, from a browser on another computer. The
/// ones that open a file dialog or something on this computer are done in
/// the browser instead (see web.js), or only here.
pub fn invoke(s: &Arc<Studio>, cmd: &str, args: &Value) -> Result<Value, Value> {
    let text = |k: &str| args[k].as_str().unwrap_or("").to_string();
    fn parse<T: serde::de::DeserializeOwned>(args: &Value, k: &str) -> Result<T, Value> {
        serde_json::from_value(args.get(k).cloned().unwrap_or(Value::Null)).map_err(|e| json!(e.to_string()))
    }
    let done = |r: Result<(), String>| r.map(|_| Value::Null).map_err(Value::from);
    match cmd {
        "state" => Ok(state(s)),
        "sources" => Ok(sources(s)),
        "save_feed" => {
            let feed: Feed = parse(args, "feed")?;
            s.set_feed(feed).map(|f| json!(f)).map_err(|e| json!(e))
        }
        "remove_feed" => done(s.remove_feed(&text("id"))),
        "set_layer_visible" => done(s.set_layer_visible(&text("feed"), &text("layer"), args["visible"].as_bool().unwrap_or(true))),
        "act" => {
            let a: Action = parse(args, "action")?;
            done(s.act(&a))
        }
        "update_scoreboard" => done(s.update_scoreboard(&args["patch"])),
        "clear_logo" => {
            s.clear_logo(side(&text("team")));
            Ok(Value::Null)
        }
        "set_roster_sheet" => {
            let side = side(&text("team"));
            let Some(path) = s.roster_path(side) else { return Err(json!("Link a roster spreadsheet first.")) };
            done(s.set_roster(side, RosterLink { path: path.to_string_lossy().to_string(), sheet: text("sheet") }))
        }
        "clear_roster" => done(s.set_roster(side(&text("team")), RosterLink::default())),
        "show" => {
            let a: PlayoutAction = parse(args, "action")?;
            done(s.show(&a))
        }
        "graphics" => Ok(Value::Object(s.templates())),
        "template_origins" => Ok(Value::Object(s.template_origins())),
        "save_template" => s.save_template(&args["template"]).map_err(Value::from),
        "delete_template" => done(s.delete_template(&text("id"))),
        "font_families" => Ok(json!(s.font_families())),
        "save_reader" => {
            let r: ReaderSettings = parse(args, "reader")?;
            done(s.update(|x| x.reader = r))
        }
        "detect_slant" => {
            let n = |k: &str| args[k].as_f64().unwrap_or(0.0) as f32;
            let f = s.reader_frame().ok_or_else(|| json!("No video yet."))?;
            let frame = studio_reader::Frame { data: &f.data, width: f.width, height: f.height, stride: f.stride, format: studio_reader::PixelFormat::Bgra };
            Ok(json!(studio_reader::region_slant(&frame, n("x"), n("y"), n("w"), n("h"))))
        }
        "save_general" => done(save_general(s, &args["patch"])),
        "new_phone_link" => done(s.update(|x| x.phone.key = String::new())),
        "check_updates" => {
            let repo = s.settings_read(|x| x.updates.repo.clone());
            let u = s.updater.clone();
            std::thread::spawn(move || u.check(&repo));
            Ok(Value::Null)
        }
        "account_sign_in" => s.account.sign_in().map_err(Value::from),
        "account_cancel_sign_in" => {
            s.account.cancel_sign_in();
            Ok(Value::Null)
        }
        "account_sign_out" => {
            s.account.sign_out();
            Ok(Value::Null)
        }
        "account_set_sync" => {
            let c = parse(args, "choice")?;
            done(s.account.set_sync(c))
        }
        "account_sync_now" => {
            s.account.poke();
            Ok(Value::Null)
        }
        // Done in the browser: its own file dialogs, downloads and links.
        "pick_logo" | "pick_roster" | "pick_media" | "import_template" | "export_template" | "pick_video_file" | "open_roster" | "open_external" => {
            Err(json!("That happens in the browser."))
        }
        "install_update" => Err(json!(format!("Install the update on the {HOST} running Quiver."))),
        "show_data_folder" => Err(json!(format!("The settings folder is on the {HOST}. Open it from Quiver there."))),
        "new_web_link" => Err(json!(format!("Web control is set on the {HOST} running Quiver."))),
        _ => Err(json!(format!("Quiver doesn't know how to {cmd}."))),
    }
}

// ---- files from the browser, and to it ----------------------------------------------------------

#[derive(Deserialize)]
struct UploadQuery {
    #[serde(default)]
    name: String,
    #[serde(default)]
    team: String,
}

/// A file name from another computer, safe to keep here: no folders, nothing hidden.
fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base.chars().map(|c| if c.is_alphanumeric() || " ._()-".contains(c) { c } else { '_' }).collect();
    let clean = clean.trim().trim_start_matches('.').to_string();
    let clean: String = clean.chars().rev().take(100).collect::<Vec<_>>().into_iter().rev().collect();
    if clean.is_empty() {
        "upload".into()
    } else {
        clean
    }
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// The kinds of video the reader opens here.
fn video_kinds() -> &'static [&'static str] {
    if cfg!(windows) {
        &["mp4", "mov", "m4v", "wmv", "avi", "mkv"]
    } else {
        &["mov", "mp4", "m4v"]
    }
}

/// Where uploaded rosters and reader videos are kept.
fn uploads(s: &Studio, what: &str) -> PathBuf {
    s.data_dir().join("Uploads").join(what)
}

async fn read_body(body: Body, limit: u64) -> Result<Vec<u8>, Response> {
    let mut out = Vec::new();
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| fail(StatusCode::BAD_REQUEST, &e.to_string()).into_response())?;
        if (out.len() + chunk.len()) as u64 > limit {
            return Err(fail(StatusCode::PAYLOAD_TOO_LARGE, &format!("That file is too big (more than {} MB).", limit / MB)).into_response());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// Write the body to `path` as it arrives (for videos, which can be big).
async fn save_body(body: Body, path: &std::path::Path, limit: u64) -> Result<(), Response> {
    let bad = |e: std::io::Error| fail(StatusCode::INTERNAL_SERVER_ERROR, &format!("Couldn't save it here: {e}")).into_response();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(bad)?;
    }
    let part = path.with_extension("part");
    let mut out = std::fs::File::create(&part).map_err(bad)?;
    let mut size = 0u64;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(fail(StatusCode::BAD_REQUEST, &e.to_string()).into_response());
            }
        };
        size += chunk.len() as u64;
        if size > limit {
            let _ = std::fs::remove_file(&part);
            return Err(fail(StatusCode::PAYLOAD_TOO_LARGE, &format!("That file is too big (more than {} GB).", limit / 1024 / MB)).into_response());
        }
        tokio::task::block_in_place(|| out.write_all(&chunk)).map_err(bad)?;
    }
    drop(out);
    std::fs::rename(&part, path).map_err(bad)
}

/// A file from the browser: a logo, a picture for a graphic, a scene to
/// import, a roster spreadsheet, or a video of the scoreboard for the reader.
async fn upload(State(st): State<AppState>, ConnectInfo(from): ConnectInfo<SocketAddr>, Path(kind): Path<String>, Query(q): Query<UploadQuery>, headers: HeaderMap, body: Body) -> Response {
    let s = match signed_in(&st, &headers, true) {
        Ok(s) => s,
        Err(r) => return r,
    };
    s.web_seen(from.ip());
    let name = safe_name(&q.name);
    let bad = |msg: String| fail(StatusCode::BAD_REQUEST, &msg).into_response();
    if kind == "video" {
        if !video_kinds().contains(&extension(&name).as_str()) {
            return bad(format!("Quiver on the {HOST} reads {} videos.", video_kinds().join(", ")));
        }
        let path = uploads(&s, "Videos").join(&name);
        return match save_body(body, &path, 16 * 1024 * MB).await {
            Ok(()) => Json(json!(path.to_string_lossy())).into_response(),
            Err(r) => r,
        };
    }
    let limit = match kind.as_str() {
        "logo" | "roster" => 20 * MB,
        "media" => 50 * MB,
        "scene" => 200 * MB,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    if kind == "roster" && !EXTENSIONS.contains(&extension(&name).as_str()) {
        return bad(format!("Rosters come from {} files.", EXTENSIONS.join(", ")));
    }
    let bytes = match read_body(body, limit).await {
        Ok(b) => b,
        Err(r) => return r,
    };
    let team = q.team.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        match kind.as_str() {
            "logo" => s.set_logo(side(&team), &bytes).map(|_| json!(true)),
            "media" => s.add_media(&bytes, &name).map(|n| json!(n)),
            "scene" => {
                let bundle: Value = serde_json::from_slice(&bytes).map_err(|_| "That file isn't a Quiver scene.".to_string())?;
                s.import_scene(&bundle)
            }
            _ => {
                // Kept with Quiver's settings, and linked like one picked here.
                // Uploading a new copy with the same name updates it.
                let path = uploads(&s, "Rosters").join(&name);
                std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(&path, &bytes).map_err(|e| format!("Couldn't save it here: {e}"))?;
                s.set_roster(side(&team), RosterLink { path: path.to_string_lossy().to_string(), sheet: String::new() })?;
                Ok(json!(true))
            }
        }
    })
    .await;
    match r {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => bad(e),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "That went wrong in Quiver.").into_response(),
    }
}

/// A file for the browser to save, by name.
fn attachment(name: &str, kind: &str, bytes: Vec<u8>) -> Response {
    let ascii: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || " ._()-".contains(c) { c } else { '_' }).collect();
    ([(header::CONTENT_TYPE, kind.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{ascii}\"")), (header::CACHE_CONTROL, "no-store".to_string())], bytes).into_response()
}

/// A scene, with its pictures, to share (what Export saves).
async fn download_scene(State(st): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let s = match signed_in(&st, &headers, false) {
        Ok(s) => s,
        Err(r) => return r,
    };
    match tokio::task::spawn_blocking(move || s.export_scene(&id)).await {
        Ok(Ok(bundle)) => {
            let name: String = bundle["template"]["name"].as_str().unwrap_or("Scene").chars().filter(|c| !"/\\:".contains(*c)).collect();
            attachment(&format!("{name}.scene.json"), "application/json", serde_json::to_vec_pretty(&bundle).unwrap_or_default())
        }
        Ok(Err(e)) => fail(StatusCode::NOT_FOUND, &e).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// A team's roster spreadsheet, as linked here.
async fn download_roster(State(st): State<AppState>, Path(team): Path<String>, headers: HeaderMap) -> Response {
    let s = match signed_in(&st, &headers, false) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(path) = s.roster_path(side(&team)) else { return fail(StatusCode::NOT_FOUND, "No roster is linked.").into_response() };
    match std::fs::read(&path) {
        Ok(bytes) => attachment(&path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "roster".into()), "application/octet-stream", bytes),
        Err(e) => fail(StatusCode::NOT_FOUND, &format!("Couldn't read the roster: {e}")).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_from_another_computer_stay_in_their_folder() {
        assert_eq!(safe_name("Hornets roster.xlsx"), "Hornets roster.xlsx");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Users\\me\\logo.png"), "logo.png");
        assert_eq!(safe_name(".hidden"), "hidden");
        assert_eq!(safe_name("a/b/.."), "upload");
        assert_eq!(safe_name("x<y>|z?.png"), "x_y__z_.png");
        assert_eq!(safe_name(""), "upload");
        assert_eq!(safe_name(&"a".repeat(300)).len(), 100);
    }

    #[test]
    fn a_browser_signs_in_with_its_cookie() {
        let mut h = HeaderMap::new();
        assert_eq!(cookie(&h), None);
        h.insert(header::COOKIE, "other=1; quiver_web=abc123; more=2".parse().unwrap());
        assert_eq!(cookie(&h).as_deref(), Some("abc123"));
        assert!(set_cookie("k").contains("HttpOnly") && set_cookie("k").contains("SameSite=Strict"));
    }

    #[test]
    fn the_window_page_loads_web_js_first() {
        let page = INDEX.replacen("<script src=\"gfx/ogfx.js\"></script>", "X", 1);
        assert!(page.contains('X'), "index.html still loads gfx/ogfx.js the way web control expects");
        assert!(INDEX.contains("<title>Quiver</title>"));
        assert!(asset("app.js").is_some() && asset("web.js").is_some() && asset("gfx/ogfx.css").is_some());
        assert!(asset("gfx/fonts/Roboto-900Black.ttf").is_some_and(|(_, _, keep)| keep));
        assert!(asset("../Cargo.toml").is_none() && asset("gfx/../app.js").is_none());
    }
}
