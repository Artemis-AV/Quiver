//! Two computers syncing through an account: a stand-in for the Artemis AV
//! website's Quiver API (the same requests and answers, kept in memory), and
//! two engines with data folders of their own signed in to it.

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use studio_core::playout::{Graphic, PlayoutAction};
use studio_core::Side;
use studio_engine::soft::SoftPlatform;
use studio_engine::{Paths, Studio};

// ----- the stand-in website -----

#[derive(Default)]
struct Site {
    /// Sign-ins waiting: secret -> code. They're allowed as soon as they're checked.
    requests: HashMap<String, String>,
    /// Keys handed out, by key: the account's email.
    keys: HashMap<String, String>,
    /// The email the next sign-in is allowed as.
    next_email: String,
    /// Each account's library: id, revision, list.
    libraries: HashMap<String, (String, i64, Value)>,
    files: HashMap<String, HashMap<String, Vec<u8>>>,
    puts: usize,
}

type Shared = Arc<Mutex<Site>>;

fn sha(b: &[u8]) -> String {
    studio_engine::sync::sha_hex(b)
}

fn who(site: &Shared, h: &HeaderMap) -> Option<String> {
    let key = h.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")?.to_string();
    site.lock().unwrap().keys.get(&key).cloned()
}

fn signed_out() -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "signed-out", "message": "Signed out." }))).into_response()
}

async fn start_sign_in(State(site): State<Shared>, Json(_): Json<Value>) -> Json<Value> {
    let secret = studio_core::lenient::random_hex(16);
    let code = "BCDF-GHJK".to_string();
    site.lock().unwrap().requests.insert(secret.clone(), code.clone());
    Json(json!({ "request": secret, "code": code, "link": format!("http://example.test/link?code={code}"), "interval": 1, "expiresIn": 60 }))
}

async fn check_sign_in(State(site): State<Shared>, Json(v): Json<Value>) -> Json<Value> {
    let mut s = site.lock().unwrap();
    let secret = v["request"].as_str().unwrap_or_default();
    if s.requests.remove(secret).is_none() {
        return Json(json!({ "status": "expired" }));
    }
    let key = studio_core::lenient::random_hex(16);
    let email = s.next_email.clone();
    s.keys.insert(key.clone(), email.clone());
    Json(json!({ "status": "allowed", "token": key, "name": "Dana Brooks", "email": email }))
}

async fn account(State(site): State<Shared>, h: HeaderMap) -> Response {
    let Some(email) = who(&site, &h) else { return signed_out() };
    let s = site.lock().unwrap();
    let used: usize = s.files.get(&email).map(|f| f.values().map(Vec::len).sum()).unwrap_or(0);
    Json(json!({ "name": "Dana Brooks", "email": email, "library": { "used": used, "limit": 250 * 1024 * 1024 } })).into_response()
}

async fn sign_out(State(site): State<Shared>, h: HeaderMap) -> Response {
    let key = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default().to_string();
    site.lock().unwrap().keys.remove(&key);
    StatusCode::NO_CONTENT.into_response()
}

async fn get_library(State(site): State<Shared>, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(email) = who(&site, &h) else { return signed_out() };
    let s = site.lock().unwrap();
    match s.libraries.get(&email) {
        None => Json(json!({ "id": null, "revision": 0, "library": null })).into_response(),
        Some((id, rev, list)) => {
            if q.get("known").map(String::as_str) == Some(rev.to_string().as_str()) && q.get("id") == Some(id) {
                return Json(json!({ "id": id, "revision": rev, "unchanged": true })).into_response();
            }
            Json(json!({ "id": id, "revision": rev, "library": list, "updatedBy": "" })).into_response()
        }
    }
}

async fn put_library(State(site): State<Shared>, h: HeaderMap, Json(v): Json<Value>) -> Response {
    let Some(email) = who(&site, &h) else { return signed_out() };
    let mut s = site.lock().unwrap();
    s.puts += 1;
    let base = v["base"].as_i64().unwrap_or(-1);
    let list = v["library"].clone();
    let files = s.files.get(&email).cloned().unwrap_or_default();
    let missing: Vec<String> = list["items"].as_object().unwrap().values().filter_map(|i| i["hash"].as_str()).filter(|h| !files.contains_key(*h)).map(str::to_string).collect();
    if !missing.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "missing-files", "missing": missing }))).into_response();
    }
    let current = s.libraries.get(&email).cloned();
    match current {
        Some((id, rev, now)) if rev != base => (StatusCode::CONFLICT, Json(json!({ "error": "changed", "id": id, "revision": rev, "library": now }))).into_response(),
        None if base != 0 => (StatusCode::CONFLICT, Json(json!({ "error": "changed", "id": null, "revision": 0, "library": null }))).into_response(),
        Some((id, rev, _)) => {
            s.libraries.insert(email, (id.clone(), rev + 1, list));
            Json(json!({ "id": id, "revision": rev + 1 })).into_response()
        }
        None => {
            let id = studio_core::lenient::random_hex(8);
            s.libraries.insert(email, (id.clone(), 1, list));
            Json(json!({ "id": id, "revision": 1 })).into_response()
        }
    }
}

async fn missing_files(State(site): State<Shared>, h: HeaderMap, Json(v): Json<Value>) -> Response {
    let Some(email) = who(&site, &h) else { return signed_out() };
    let s = site.lock().unwrap();
    let have = s.files.get(&email);
    let missing: Vec<&str> = v["hashes"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|h| !have.is_some_and(|f| f.contains_key(*h))).collect();
    Json(json!({ "missing": missing })).into_response()
}

async fn put_file(State(site): State<Shared>, h: HeaderMap, Path(hash): Path<String>, body: Bytes) -> Response {
    let Some(email) = who(&site, &h) else { return signed_out() };
    if sha(&body) != hash {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "damaged" }))).into_response();
    }
    site.lock().unwrap().files.entry(email).or_default().insert(hash, body.to_vec());
    StatusCode::CREATED.into_response()
}

async fn get_file(State(site): State<Shared>, h: HeaderMap, Path(hash): Path<String>) -> Response {
    let Some(email) = who(&site, &h) else { return signed_out() };
    match site.lock().unwrap().files.get(&email).and_then(|f| f.get(&hash)).cloned() {
        Some(b) => b.into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The stand-in website, on a port of its own. Returns its address.
fn website(email: &str) -> (String, Shared) {
    let site: Shared = Arc::new(Mutex::new(Site { next_email: email.into(), ..Site::default() }));
    let app = Router::new()
        .route("/api/quiver/sign-in", post(start_sign_in))
        .route("/api/quiver/sign-in/check", post(check_sign_in))
        .route("/api/quiver/account", get(account))
        .route("/api/quiver/sign-out", post(sign_out))
        .route("/api/quiver/library", get(get_library).put(put_library))
        .route("/api/quiver/files/missing", post(missing_files))
        .route("/api/quiver/files/{hash}", put(put_file).get(get_file))
        .layer(axum::extract::DefaultBodyLimit::max(30 * 1024 * 1024))
        .with_state(site.clone());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let l = tokio::net::TcpListener::from_std(listener).unwrap();
            axum::serve(l, app).await.unwrap();
        });
    });
    (format!("http://{addr}"), site)
}

// ----- two computers -----

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("quiver-sync-{name}-{}-{}", std::process::id(), studio_core::lenient::random_hex(3)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    // No outputs and no phone server: two of these run at once.
    std::fs::write(d.join("settings.json"), json!({ "feeds": [], "phone": { "enabled": false } }).to_string()).unwrap();
    d
}

fn computer(name: &str) -> Arc<Studio> {
    Studio::start(Arc::new(SoftPlatform), Paths::at(&tmp(name)), "2.3.0")
}

fn sign_in(s: &Arc<Studio>, server: &str) {
    let r = s.account.sign_in_at(server).unwrap();
    assert_eq!(r["code"], "BCDF-GHJK");
    wait(&[s], "signed in", || s.account.state()["signedIn"] == true);
}

fn turn_on(s: &Studio, graphics: bool, teams: bool) {
    s.account.set_sync(studio_engine::account::Choice { on: true, graphics, teams }).unwrap();
}

/// Wait (up to 20 seconds) for something to be true, asking each computer to
/// sync every half second rather than waiting for its own check.
fn wait(computers: &[&Arc<Studio>], what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    let mut poked = Instant::now() - Duration::from_secs(1);
    while start.elapsed() < Duration::from_secs(20) {
        if done() {
            return;
        }
        if poked.elapsed() > Duration::from_millis(500) {
            for c in computers {
                c.account.poke();
            }
            poked = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let states: Vec<Value> = computers.iter().map(|c| c.account.state()).collect();
    panic!("timed out waiting for: {what} ({states:?})");
}

fn synced(s: &Studio) -> bool {
    let st = s.account.state();
    st["status"]["state"] == "ok"
}

fn lower_third(name: &str, person: &str) -> Graphic {
    let mut g = Graphic { name: name.into(), template: "lower-third-name".into(), ..Graphic::default() };
    g.fields.insert("name".into(), person.into());
    g
}

fn rundown(s: &Studio) -> Vec<(String, String)> {
    s.library_show().rundown.iter().map(|g| (g.name.clone(), g.fields.get("name").cloned().unwrap_or_default())).collect()
}

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89,
    0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44,
    0xae, 0x42, 0x60, 0x82,
];

fn png(n: u8) -> Vec<u8> {
    // The same picture with a different text chunk, so each has its own hash.
    let mut p = PNG[..PNG.len() - 12].to_vec();
    let text = [b'C', b'o', b'm', b'm', b'e', b'n', b't', 0, b'a' + n];
    p.extend_from_slice(&(text.len() as u32).to_be_bytes());
    let mut chunk = b"tEXt".to_vec();
    chunk.extend_from_slice(&text);
    let crc = crc32(&chunk);
    p.extend_from_slice(&chunk);
    p.extend_from_slice(&crc.to_be_bytes());
    p.extend_from_slice(&PNG[PNG.len() - 12..]);
    p
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for b in data {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

#[test]
fn two_computers_keep_their_graphics_and_teams_in_step() {
    let (server, site) = website("coach@example.com");
    let (a, b) = (computer("a"), computer("b"));
    // Something on B before it ever syncs, to be kept.
    b.show(&PlayoutAction::Save { item: lower_third("Referee", "Sam Ortiz"), list: String::new() }).unwrap();

    sign_in(&a, &server);
    sign_in(&b, &server);
    assert_eq!(a.account.state()["sync"]["on"], false, "sync stays off until it's turned on");
    let st = a.account.state();
    assert_eq!((st["name"].as_str(), st["email"].as_str()), (Some("Dana Brooks"), Some("coach@example.com")));
    // The key is kept out of settings.json, and only the person can read it.
    let file = a.paths.account();
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"token\""));
    assert!(!std::fs::read_to_string(a.paths.settings()).unwrap().contains("token"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // A: a lower third, the teams, a logo, a picture, a template of its own.
    a.show(&PlayoutAction::Save { item: lower_third("Coach", "Dana Price"), list: String::new() }).unwrap();
    a.update_scoreboard(&json!({ "teams": { "home": { "name": "HORNETS", "color": "#123456" } }, "caption": "Senior night" })).unwrap();
    a.set_logo(Side::Home, &png(1)).unwrap();
    let picture = a.add_media(&png(2), "sponsor.png").unwrap();
    let mut t = a.templates()["lower-third-name"].clone();
    t["id"] = json!("our-lower-third");
    t["name"] = json!("Our lower third");
    a.save_template(&t).unwrap();
    // The game itself stays on each computer.
    a.act(&studio_core::Action::Score { team: Side::Home, delta: 3 }).unwrap();
    turn_on(&a, true, true);
    wait(&[&a], "A's first sync", || synced(&a) && site.lock().unwrap().libraries.contains_key("coach@example.com"));

    // B: gets all of it, and keeps its own lower third.
    turn_on(&b, true, true);
    wait(&[&a, &b], "B has A's graphics", || rundown(&b).len() == 2 && b.templates().contains_key("our-lower-third"));
    let names: Vec<String> = rundown(&b).into_iter().map(|(n, _)| n).collect();
    assert!(names.contains(&"Coach".to_string()) && names.contains(&"Referee".to_string()), "{names:?}");
    let teams = b.library_setup();
    assert_eq!((teams.teams.home.name.as_str(), teams.teams.home.color.as_str(), teams.caption.as_str()), ("HORNETS", "#123456", "Senior night"));
    assert!(!teams.teams.home.logo.is_empty() && b.paths.logos().join(&teams.teams.home.logo).is_file());
    assert_eq!(std::fs::read(b.paths.media().join(&picture)).unwrap(), png(2));
    assert_eq!(b.library_setup().manual.home_score, 0, "the score isn't synced");
    // B kept a copy of what it had before its first sync.
    let before = b.paths.data.join("Before sync");
    assert_eq!(std::fs::read_dir(&before).unwrap().count(), 1);
    // And A gets B's lower third.
    wait(&[&a, &b], "A has B's lower third", || rundown(&a).len() == 2);
    assert_eq!(a.library_setup().manual.home_score, 3);

    // A change on B shows up on A.
    let coach = b.library_show().rundown.iter().find(|g| g.name == "Coach").unwrap().clone();
    let mut changed = coach.clone();
    changed.fields.insert("name".into(), "Dana Price-Lee".into());
    b.show(&PlayoutAction::Save { item: changed, list: String::new() }).unwrap();
    wait(&[&a, &b], "A has B's change", || rundown(&a).iter().any(|(n, p)| n == "Coach" && p == "Dana Price-Lee"));

    // Deleting a template on A deletes it on B.
    a.delete_template("our-lower-third").unwrap();
    wait(&[&a, &b], "B lost the template", || !b.templates().contains_key("our-lower-third"));

    // Both change the same graphic before either syncs: B keeps both versions.
    turn_off(&a);
    turn_off(&b);
    let coach_a = a.library_show().rundown.iter().find(|g| g.name == "Coach").unwrap().clone();
    let mut on_a = coach_a.clone();
    on_a.fields.insert("name".into(), "From A".into());
    a.show(&PlayoutAction::Save { item: on_a, list: String::new() }).unwrap();
    let mut on_b = coach_a.clone();
    on_b.fields.insert("name".into(), "From B".into());
    b.show(&PlayoutAction::Save { item: on_b, list: String::new() }).unwrap();
    // B also adds a button, which simply joins A's show.
    b.show(&PlayoutAction::Save { item: lower_third("Timeout", "Timeout"), list: "buttons".into() }).unwrap();
    let last = a.account.state()["status"]["last"].clone();
    turn_on(&a, true, true);
    wait(&[&a], "A synced", || synced(&a) && a.account.state()["status"]["last"] != last);
    turn_on(&b, true, true);
    wait(&[&a, &b], "both versions on both computers", || {
        let (ra, rb) = (rundown(&a), rundown(&b));
        ra.len() == 3 && rb.len() == 3 && a.library_show().buttons.len() == 1
    });
    let rb = rundown(&b);
    assert!(rb.contains(&("Coach".into(), "From A".into())) && rb.contains(&("Coach (copy)".into(), "From B".into())), "{rb:?}");
    assert_eq!(rundown(&a), rb);

    // Take IDs stay unique.
    let show = a.library_show();
    let mut takes: Vec<u32> = show.rundown.iter().chain(&show.buttons).chain([&show.scorebug]).map(|g| g.take).collect();
    takes.sort();
    takes.dedup();
    assert_eq!(takes.len(), show.rundown.len() + show.buttons.len() + 1);
    let _ = std::fs::remove_dir_all(&a.paths.data);
    let _ = std::fs::remove_dir_all(&b.paths.data);
}

fn turn_off(s: &Studio) {
    s.account.set_sync(studio_engine::account::Choice { on: false, graphics: true, teams: true }).unwrap();
}

#[test]
fn a_computer_can_keep_its_own_teams() {
    let (server, _site) = website("coach@example.com");
    let (a, b) = (computer("teams-a"), computer("teams-b"));
    sign_in(&a, &server);
    sign_in(&b, &server);
    a.update_scoreboard(&json!({ "teams": { "home": { "name": "HORNETS" } } })).unwrap();
    turn_on(&a, true, true);
    wait(&[&a], "A synced", || synced(&a));
    // B syncs graphics only: its teams are its own.
    b.update_scoreboard(&json!({ "teams": { "home": { "name": "EAGLES" } } })).unwrap();
    turn_on(&b, true, false);
    a.show(&PlayoutAction::Save { item: lower_third("Coach", "Dana Price"), list: String::new() }).unwrap();
    wait(&[&a, &b], "B has the graphic", || rundown(&b).len() == 1);
    assert_eq!(b.library_setup().teams.home.name, "EAGLES");
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(a.library_setup().teams.home.name, "HORNETS", "B's teams didn't go up");
    // Turned on again, B takes the account's teams.
    turn_on(&b, true, true);
    wait(&[&a, &b], "B has the account's teams", || b.library_setup().teams.home.name == "HORNETS");
    assert_eq!(a.library_setup().teams.home.name, "HORNETS");
}

#[test]
fn signing_out_on_the_website_signs_quiver_out() {
    let (server, site) = website("coach@example.com");
    let a = computer("signout");
    a.show(&PlayoutAction::Save { item: lower_third("Coach", "Dana Price"), list: String::new() }).unwrap();
    sign_in(&a, &server);
    turn_on(&a, true, true);
    wait(&[&a], "synced", || synced(&a));
    site.lock().unwrap().keys.clear();
    wait(&[&a], "signed out", || a.account.state()["signedIn"] == false);
    let st = a.account.state();
    assert!(st["notice"].as_str().unwrap().contains("signed out of your account"), "{st}");
    assert_eq!(st["email"], "coach@example.com", "remembered, for signing in again");
    // Signing in again picks up where it left off, sync still on.
    sign_in(&a, &server);
    assert_eq!(a.account.state()["sync"]["on"], true);
    wait(&[&a], "synced again", || synced(&a));
    // Signing out here forgets the account, and the key stops working.
    a.account.sign_out();
    let st = a.account.state();
    assert_eq!((st["signedIn"].as_bool(), st["email"].as_str()), (Some(false), Some("")));
    assert!(!a.paths.account().exists() && !a.paths.sync_state().exists());
    wait(&[&a], "the key's gone", || site.lock().unwrap().keys.is_empty());
    assert_eq!(rundown(&a), vec![("Coach".to_string(), "Dana Price".to_string())], "everything here stays");
}

#[test]
fn nothing_goes_up_when_nothing_changed() {
    let (server, site) = website("coach@example.com");
    let a = computer("quiet");
    sign_in(&a, &server);
    turn_on(&a, true, true);
    wait(&[&a], "synced", || synced(&a));
    let puts = site.lock().unwrap().puts;
    for _ in 0..4 {
        a.account.poke();
        std::thread::sleep(Duration::from_millis(300));
    }
    wait(&[&a], "synced", || synced(&a));
    assert_eq!(site.lock().unwrap().puts, puts, "the list only goes up when something changed");
    // Only the library: what the stand-in website has is what A has.
    let s = site.lock().unwrap();
    let (_, _, list) = &s.libraries["coach@example.com"];
    let keys: BTreeMap<String, Value> = serde_json::from_value(list["items"].clone()).unwrap();
    assert!(keys.contains_key("show") && keys.contains_key("scoreboard"), "{keys:?}");
}
