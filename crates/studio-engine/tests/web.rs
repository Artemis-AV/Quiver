//! Web control end to end: signing in with the link or the access code, the
//! window's files and commands with the cookie, files from the browser and
//! to it, a new link signing browsers out, and the program monitor's
//! graphics. Needs nothing installed.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use studio_core::playout::Graphic;
use studio_core::Side;
use studio_engine::soft::SoftPlatform;
use studio_engine::{Paths, Studio};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("studio-web-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Quiver with web control on (or off), on a port of its own.
fn start(name: &str, on: bool) -> (Arc<Studio>, u16) {
    let studio = Studio::start(Arc::new(SoftPlatform), Paths::at(&tmp(name)), "3.0.0");
    let port = free_port();
    studio
        .update(|s| {
            s.phone.port = port;
            s.web.enabled = on;
        })
        .unwrap();
    // The server restarts on the new port.
    let end = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(("127.0.0.1", port)).is_err() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    (studio, port)
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("not JSON ({}): {}", self.status, self.text()))
    }
    /// The cookie it sets, as a browser sends it back.
    fn cookie(&self) -> Option<String> {
        self.header("set-cookie").map(|c| c.split(';').next().unwrap().to_string())
    }
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(nl) = b.windows(2).position(|w| w == b"\r\n") else { return out };
        let size = usize::from_str_radix(std::str::from_utf8(&b[..nl]).unwrap().trim(), 16).unwrap_or(0);
        if size == 0 {
            return out;
        }
        out.extend_from_slice(&b[nl + 2..nl + 2 + size]);
        b = &b[nl + 2 + size + 2..];
    }
}

fn request(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes()).unwrap();
    s.write_all(body).unwrap();
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("a reply");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut lines = head.lines();
    let status = lines.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let mut body = raw[split + 4..].to_vec();
    if headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.contains("chunked")) {
        body = dechunk(&body);
    }
    Reply { status, headers, body }
}

/// One of the window's commands, as web.js sends it.
fn api(port: u16, cookie: &str, cmd: &str, args: Value) -> Reply {
    request(port, "POST", &format!("/app/api/{cmd}"), &[("Cookie", cookie), ("X-Quiver", "1"), ("Content-Type", "application/json")], args.to_string().as_bytes())
}

fn upload(port: u16, cookie: &str, kind: &str, query: &str, bytes: &[u8]) -> Reply {
    request(port, "POST", &format!("/app/upload/{kind}?{query}"), &[("Cookie", cookie), ("X-Quiver", "1"), ("Content-Type", "application/octet-stream")], bytes)
}

fn key(s: &Studio) -> String {
    s.settings().web.key
}

/// Signed in with the link, as a browser would be.
fn sign_in(port: u16, s: &Studio) -> String {
    let r = request(port, "GET", &format!("/app/?key={}", key(s)), &[], b"");
    assert_eq!(r.status, 303, "{}", r.text());
    r.cookie().expect("a cookie")
}

#[test]
fn web_control_is_off_until_its_turned_on() {
    let (s, port) = start("off", false);
    let r = request(port, "GET", "/app/", &[], b"");
    assert_eq!(r.status, 403);
    assert!(r.text().contains("Web control is off"), "{}", r.text());
    assert!(r.text().contains("disabled"), "nothing to type while it's off");
    let r = request(port, "GET", &format!("/app/?key={}", key(&s)), &[], b"");
    assert_eq!(r.status, 403, "the link does nothing while it's off");
    assert_eq!(api(port, &format!("quiver_web={}", key(&s)), "state", json!({})).status, 401);
    assert_eq!(s.web_link(), None);
    // The phone controls on this computer are as they were.
    let r = request(port, "GET", &format!("/api/state?key={}", s.settings().phone.key), &[], b"");
    assert_eq!(r.status, 200);
}

#[test]
fn signing_in_with_the_link_or_the_access_code() {
    let (s, port) = start("sign-in", true);
    let link = s.web_link().unwrap();
    assert!(link.ends_with(&format!(":{port}/app/?key={}", key(&s))), "{link}");

    // Nothing without signing in.
    let r = request(port, "GET", "/app/", &[], b"");
    assert_eq!(r.status, 200);
    assert!(r.text().contains("Access code") && !r.text().contains("QUIVER_WEB"), "the sign-in page");
    assert_eq!(request(port, "GET", "/app/app.js", &[], b"").status, 401);
    assert_eq!(request(port, "POST", "/app/api/state", &[("X-Quiver", "1")], b"{}").status, 401);

    // The link: a cookie, and the key gone from the address.
    let r = request(port, "GET", &format!("/app/?key={}", key(&s)), &[], b"");
    assert_eq!(r.status, 303);
    assert_eq!(r.header("location"), Some("/app/"));
    let set = r.header("set-cookie").unwrap();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict") && set.contains("Path=/app"), "{set}");
    let cookie = r.cookie().unwrap();
    assert_eq!(cookie, format!("quiver_web={}", key(&s)));

    // An old link.
    let r = request(port, "GET", "/app/?key=00000000000000000000beef", &[], b"");
    assert_eq!(r.status, 401);
    assert!(r.text().contains("out of date") && r.cookie().is_none());

    // The access code, typed with spaces and in capitals.
    let typed: String = key(&s).to_uppercase().as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join(" ");
    let r = request(port, "POST", "/app/sign-in", &[("Content-Type", "application/json")], json!({ "code": typed }).to_string().as_bytes());
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.cookie().unwrap(), cookie, "the cookie holds the key as it's kept");
    let t = Instant::now();
    let r = request(port, "POST", "/app/sign-in", &[("Content-Type", "application/json")], br#"{"code":"1234"}"#);
    assert_eq!(r.status, 401);
    assert!(r.json()["error"].as_str().unwrap().contains("isn't right"));
    assert!(t.elapsed() >= Duration::from_millis(400), "wrong codes are slowed down");

    // Signed in: the window, with web.js in front of its scripts.
    let r = request(port, "GET", "/app/", &[("Cookie", &cookie)], b"");
    assert_eq!(r.status, 200);
    let page = r.text();
    let web = page.find("<script src=\"web.js\"></script>").expect("web.js");
    assert!(page.contains("window.QUIVER_WEB = {"));
    assert!(web < page.find("<script src=\"app.js\"></script>").unwrap());
    for (file, kind) in [("app.js", "text/javascript"), ("show.js", "text/javascript"), ("design.js", "text/javascript"), ("web.js", "text/javascript"), ("app.css", "text/css"), ("gfx/ogfx.js", "text/javascript"), ("gfx/ogfx.css", "text/css"), ("gfx/fonts/Antonio-Variable.ttf", "font/ttf"), ("gfx/samples/player.png", "image/png")] {
        let r = request(port, "GET", &format!("/app/{file}"), &[("Cookie", &cookie)], b"");
        assert_eq!(r.status, 200, "{file}");
        assert!(r.header("content-type").unwrap().starts_with(kind), "{file}");
    }
    assert_eq!(request(port, "GET", "/app/../Cargo.toml", &[("Cookie", &cookie)], b"").status, 404);
    let r = request(port, "GET", "/favicon.ico", &[], b"");
    assert_eq!((r.status, r.header("content-type")), (200, Some("image/png")), "Quiver's icon in the browser's tab");
    assert_eq!(request(port, "GET", "/app/nothing.js", &[("Cookie", &cookie)], b"").status, 404);

    // Signing out forgets the cookie.
    let r = request(port, "POST", "/app/sign-out", &[("Cookie", &cookie)], b"");
    assert!(r.header("set-cookie").unwrap().contains("Max-Age=0"));
}

#[test]
fn the_windows_commands_run_the_show_here() {
    let (s, port) = start("commands", true);
    let cookie = sign_in(port, &s);

    // A change needs web.js's header, which another site's page can't send.
    let r = request(port, "POST", "/app/api/state", &[("Cookie", &cookie), ("Content-Type", "application/json")], b"{}");
    assert_eq!(r.status, 403);

    let st = api(port, &cookie, "state", json!({})).json();
    assert_eq!(st["settings"]["web"]["enabled"], true);
    assert_eq!(st["notices"], json!([]), "notices are for the window on this computer");
    assert!(st["show"]["rundown"].is_array() && st["scoreboard"]["display"].is_object());
    let src = api(port, &cookie, "sources", json!({})).json();
    assert!(src["phoneQr"].as_str().unwrap().contains("<svg"), "the phone code to scan from the browser");

    // Run the show: a graphic into the rundown, then on air.
    let mut g: Graphic = serde_json::from_value(json!({ "id": "lt1", "template": "lower-third-name", "fields": { "name": "Coach Dana Price" } })).unwrap();
    g.layer = s.templates()["lower-third-name"]["layer"].as_str().unwrap().to_string();
    let r = api(port, &cookie, "show", json!({ "action": { "type": "save", "item": g, "list": "rundown" } }));
    assert_eq!(r.status, 200, "{}", r.text());
    let r = api(port, &cookie, "show", json!({ "action": { "type": "take", "item": "lt1" } }));
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(s.state()["show"]["live"].to_string().contains("lt1"), "on air here");

    // Keep score.
    let r = api(port, &cookie, "act", json!({ "action": { "type": "score", "team": "home", "delta": 3 } }));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(s.state()["scoreboard"]["display"]["home"]["score"], "3");

    // Settings: some, not all.
    assert_eq!(api(port, &cookie, "save_general", json!({ "patch": { "rtmpPort": 1940 } })).status, 200);
    assert_eq!(s.settings().rtmp_port, 1940);
    for patch in [json!({ "web": { "enabled": false } }), json!({ "openAtLogin": true }), json!({ "phone": { "port": 18200 } })] {
        let r = api(port, &cookie, "save_general", json!({ "patch": patch }));
        assert_eq!(r.status, 400, "{patch}");
        assert!(r.json().as_str().unwrap().contains("running Quiver"), "{}", r.text());
    }
    assert!(s.settings().web.enabled && !s.settings().open_at_login);
    for cmd in ["install_update", "show_data_folder", "new_web_link", "pick_logo", "launch_rockets"] {
        assert_eq!(api(port, &cookie, cmd, json!({})).status, 400, "{cmd}");
    }

    // The window here lists the computer, but doesn't announce this one.
    assert_eq!(s.web_clients().iter().map(|c| c.address.as_str()).collect::<Vec<_>>(), ["127.0.0.1"]);
    assert!(s.take_notices().iter().all(|n| !n.contains("web control")));
}

#[test]
fn files_come_from_the_browser_and_go_to_it() {
    let (s, port) = start("files", true);
    let cookie = sign_in(port, &s);
    let png = include_bytes!("../../../app/ui/gfx/samples/player.png");

    // A logo.
    let r = upload(port, &cookie, "logo", "name=logo.png&team=away", png);
    assert_eq!((r.status, r.json()), (200, json!(true)), "{}", r.text());
    assert!(s.logo_path(Side::Away).is_some());
    let r = request(port, "GET", "/app/logo/away", &[("Cookie", &cookie)], b"");
    assert_eq!((r.status, r.body.len()), (200, png.len()));
    assert_eq!(upload(port, &cookie, "logo", "name=notes.txt&team=home", b"hello").status, 400);

    // A picture for a graphic, and back.
    let name = upload(port, &cookie, "media", "name=sponsor.png", png).json().as_str().unwrap().to_string();
    let r = request(port, "GET", &format!("/app/media/{name}"), &[("Cookie", &cookie)], b"");
    assert_eq!((r.status, r.header("content-type")), (200, Some("image/png")));
    assert_eq!(request(port, "GET", &format!("/app/media/{name}"), &[], b"").status, 401);

    // A scene: export downloads it, import uploads it.
    let r = request(port, "GET", "/app/download/scene/lower-third-name", &[("Cookie", &cookie)], b"");
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.header("content-disposition").unwrap().starts_with("attachment; filename=\""));
    let imported = upload(port, &cookie, "scene", "name=scene.json", &r.body);
    assert_eq!(imported.status, 200, "{}", imported.text());
    assert!(imported.json()["id"].is_string());
    assert_eq!(upload(port, &cookie, "scene", "name=scene.json", b"not a scene").status, 400);

    // A roster: kept with Quiver's settings, linked, and downloadable.
    let csv = b"#,Name,Position\n1,Jordan Smith,Guard\n23,Riley Moore,Forward\n";
    let r = upload(port, &cookie, "roster", "name=..%2F..%2FHornets.csv&team=home", csv);
    assert_eq!(r.status, 200, "{}", r.text());
    let path = s.roster_path(Side::Home).unwrap();
    assert_eq!(path, s.data_dir().join("Uploads").join("Rosters").join("Hornets.csv"), "no folders from the browser");
    let end = Instant::now() + Duration::from_secs(5);
    while s.state()["rosters"]["home"]["players"].as_array().map_or(0, Vec::len) < 2 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(s.state()["rosters"]["home"]["players"].as_array().unwrap().len(), 2, "{}", s.state()["rosters"]);
    let r = request(port, "GET", "/app/download/roster/home", &[("Cookie", &cookie)], b"");
    assert_eq!((r.status, r.body.as_slice()), (200, &csv[..]));
    assert_eq!(upload(port, &cookie, "roster", "name=roster.exe&team=home", b"MZ").status, 400);
    assert_eq!(request(port, "GET", "/app/download/roster/away", &[("Cookie", &cookie)], b"").status, 404);

    // A video of the scoreboard, for the reader.
    let video = vec![7u8; 300_000];
    let r = upload(port, &cookie, "video", "name=board.mp4", &video);
    assert_eq!(r.status, 200, "{}", r.text());
    let at = PathBuf::from(r.json().as_str().unwrap());
    assert_eq!(at, s.data_dir().join("Uploads").join("Videos").join("board.mp4"));
    assert_eq!(std::fs::read(&at).unwrap(), video);
    assert_eq!(upload(port, &cookie, "video", "name=board.txt", b"x").status, 400);
    assert_eq!(upload(port, &cookie, "nothing", "name=x", b"x").status, 404);

    // Not without signing in, or from another site's page.
    assert_eq!(request(port, "POST", "/app/upload/media?name=x.png", &[("X-Quiver", "1")], png).status, 401);
    assert_eq!(request(port, "POST", "/app/upload/media?name=x.png", &[("Cookie", &cookie)], png).status, 403);
}

#[test]
fn a_new_link_signs_every_browser_out() {
    let (s, port) = start("new-link", true);
    let cookie = sign_in(port, &s);
    assert_eq!(api(port, &cookie, "state", json!({})).status, 200);
    let old = key(&s);
    s.update(|x| x.web.key = String::new()).unwrap();
    assert_ne!(key(&s), old);
    assert_eq!(api(port, &cookie, "state", json!({})).status, 401);
    assert!(request(port, "GET", "/app/", &[("Cookie", &cookie)], b"").text().contains("Access code"));
    // Turning web control off signs browsers out too.
    let cookie = sign_in(port, &s);
    s.update(|x| x.web.enabled = false).unwrap();
    assert_eq!(s.state()["phoneError"], Value::Null, "the server came back on the same port");
    let end = Instant::now() + Duration::from_secs(5);
    let mut status = 0;
    while Instant::now() < end {
        if let Ok(mut c) = TcpStream::connect(("127.0.0.1", port)) {
            drop(c.write_all(b""));
            status = api(port, &cookie, "state", json!({})).status;
            if status == 401 {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(status, 401);
    // Going off the network and back on, the server comes back on the same port.
    for _ in 0..3 {
        s.update(|x| x.phone.enabled = false).unwrap();
        assert_eq!(s.state()["phoneError"], Value::Null);
        s.update(|x| x.web.enabled = true).unwrap();
        assert_eq!(s.state()["phoneError"], Value::Null);
        s.update(|x| {
            x.web.enabled = false;
            x.phone.enabled = true;
        })
        .unwrap();
    }
    // Web control alone: the phone controls still answer this computer.
    s.update(|x| {
        x.phone.enabled = false;
        x.web.enabled = true;
    })
    .unwrap();
    let r = request(port, "GET", &format!("/api/state?key={}", s.settings().phone.key), &[], b"");
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(api(port, &sign_in(port, &s), "state", json!({})).status, 200);
}

#[test]
fn the_program_monitor_gets_the_graphics() {
    let (s, port) = start("monitor", true);
    let cookie = sign_in(port, &s);
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(c, "GET /app/gfx/events HTTP/1.1\r\nHost: localhost\r\nCookie: {cookie}\r\n\r\n").unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 65536];
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end && !String::from_utf8_lossy(&got).contains("\"templates\"") {
        match c.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
    let text = String::from_utf8_lossy(&got);
    assert!(text.starts_with("HTTP/1.1 200") && text.contains("text/event-stream"), "{}", &text[..text.len().min(300)]);
    assert!(text.contains("data:") && text.contains("\"templates\""), "everything once, to start");
    let r = request(port, "GET", "/app/gfx/events", &[], b"");
    assert_eq!(r.status, 401);
}
