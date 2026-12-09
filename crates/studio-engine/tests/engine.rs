//! The engine end to end on any machine with ffmpeg and srt-live-transmit:
//! a feed with the show's graphics out over SRT and RTMP, phone control,
//! previews, and importing Overlay Relay's settings.
//!
//! There's no web view here, so a stand-in page follows the graphics the way
//! the real one does (over the graphics server's events) and draws a bar
//! where the scorebug goes while it's on air.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::io::BufRead;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use studio_core::playout::{Graphic, PlayoutAction};
use studio_core::settings::{Feed, Layer};
use studio_core::{Action, Side};
use studio_engine::platform::{EncodedSink, Encoder, Platform, WebLayer};
use studio_engine::soft::SoftPlatform;
use studio_engine::{Paths, Studio};
use studio_render::WebFrame;

/// The software encoder, and stand-in pages for the graphics.
struct TestPlatform;

impl Platform for TestPlatform {
    fn encoder(&self, width: u32, height: u32, fps: f64, kbps: u32, sink: EncodedSink) -> Result<Box<dyn Encoder>, String> {
        SoftPlatform.encoder(width, height, fps, kbps, sink)
    }

    fn web_layer(&self, url: &str, width: u32, height: u32, _fps: f64) -> Result<Arc<dyn WebLayer>, String> {
        OPENED.lock().unwrap().push(url.to_string());
        StandIn::open(url, width, height)
    }
}

/// Every page the outputs opened, in order.
static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Follows the program over the graphics server's events, like the real page.
struct StandIn {
    latest: Mutex<Option<(u64, Arc<WebFrame>)>>,
}

impl StandIn {
    fn open(url: &str, w: u32, h: u32) -> Result<Arc<dyn WebLayer>, String> {
        let rest = url.strip_prefix("http://127.0.0.1:").ok_or("not the graphics page")?;
        let (port, path) = rest.split_once('/').ok_or("no path")?;
        let port: u16 = port.parse().map_err(|_| "bad port")?;
        assert!(path.starts_with("gfx/program.html?t="), "the graphics page: {path}");
        let token = path.split("t=").nth(1).unwrap().split('&').next().unwrap().to_string();
        // The channel it shows, as the real page reads it.
        let channel = path.split("channel=").nth(1).map(|c| c.split('&').next().unwrap().to_string()).unwrap_or_else(|| "1".into());
        let page = Arc::new(StandIn { latest: Mutex::new(None) });
        let me = page.clone();
        std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET /gfx/events?t={token} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut serial = 0;
            let mut on = false;
            for line in std::io::BufReader::new(s).lines() {
                let Ok(line) = line else { return };
                let Some(data) = line.strip_prefix("data:") else { continue };
                let msg: Value = serde_json::from_str(data.trim()).unwrap();
                if let Some(p) = msg.get("program") {
                    on = p["channels"][&channel].get("scorebug").is_some();
                }
                // The scorebug's bar, scaled from the 1920x1080 stage.
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                if on {
                    let (x0, x1, y0, y1) = (272 * w / 1920, 1648 * w / 1920, 920 * h / 1080, 1016 * h / 1080);
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let i = ((y * w + x) * 4) as usize;
                            rgba[i..i + 4].copy_from_slice(&[255, 0, 255, 255]);
                        }
                    }
                }
                serial += 1;
                *me.latest.lock().unwrap() = Some((serial, Arc::new(WebFrame { width: w, height: h, rgba })));
            }
        });
        Ok(page)
    }
}

impl WebLayer for StandIn {
    fn latest(&self) -> Option<(u64, Arc<WebFrame>)> {
        self.latest.lock().unwrap().clone()
    }
    fn status(&self) -> String {
        "Showing".into()
    }
}

/// Does a JPEG arrive on a feed's preview stream within `secs`?
fn preview_jpeg(port: u16, feed_id: &str, key: &str, secs: u64) -> bool {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(secs))).unwrap();
    write!(s, "GET /preview/{feed_id}?key={key} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 8192];
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) && !got.windows(2).any(|w| w == [0xff, 0xd9]) {
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
    got.windows(3).any(|w| w == [0xff, 0xd8, 0xff])
}

fn have(cmd: &str, arg: &str) -> bool {
    Command::new(cmd).arg(arg).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn free_port(udp: bool) -> u16 {
    if udp {
        std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    } else {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("studio-engine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A minimal HTTP request; returns (status, headers + body as text).
fn http(port: u16, method: &str, path: &str, body: Option<&Value>) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).to_string();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (status, text)
}

fn ffmpeg_has_srt() -> bool {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-protocols"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim() == "srt"))
        .unwrap_or(false)
}

/// One decoded frame (RGB24) pulled from an SRT or RTMP URL with ffmpeg (and
/// srt-live-transmit, when this ffmpeg has no SRT).
fn grab(url: &str, w: usize, h: usize) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-rw_timeout", "10000000"]);
    let mut receiver = None;
    if url.starts_with("srt://") && !ffmpeg_has_srt() {
        let port = url.trim_start_matches("srt://").split(&[':', '?'][..]).nth(1).unwrap_or("");
        let slt = std::env::var("SRT_LIVE_TRANSMIT").unwrap_or_else(|_| "srt-live-transmit".into());
        let mut child = Command::new(slt)
            .args([&format!("srt://127.0.0.1:{port}?mode=caller&latency=120"), "file://con"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        cmd.stdin(child.stdout.take().unwrap()).args(["-f", "mpegts", "-i", "pipe:0"]);
        receiver = Some(child);
    } else {
        cmd.args(["-i", url]);
    }
    let out = cmd
        .args(["-vf", "select=gte(n\\,10)", "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .map_err(|e| e.to_string());
    if let Some(mut c) = receiver {
        let _ = c.kill();
        let _ = c.wait();
    }
    let out = out?;
    if out.stdout.len() != w * h * 3 {
        return Err(format!("got {} bytes: {}", out.stdout.len(), String::from_utf8_lossy(&out.stderr)));
    }
    Ok(out.stdout)
}

fn px(frame: &[u8], w: usize, x: usize, y: usize) -> [u8; 3] {
    let i = (y * w + x) * 3;
    [frame[i], frame[i + 1], frame[i + 2]]
}

fn wait_for(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn scorebug_over_srt_and_rtmp_with_phone_control() {
    if !have("ffmpeg", "-version") || !have("srt-live-transmit", "-version") {
        eprintln!("skipping: needs ffmpeg and srt-live-transmit");
        return;
    }
    let dir = tmp("outputs");
    let (srt_port, rtmp_port, phone_port) = (free_port(true), free_port(false), free_port(false));
    // Settings as the app would save them.
    let mut feed = Feed { name: "Game".into(), ndi: false, srt: true, srt_port, rtmp: true, background: "#00ff00".into(), ..Feed::default() };
    feed.normalize();
    let settings = json!({ "feeds": [feed], "rtmpPort": rtmp_port, "phone": { "enabled": true, "port": phone_port, "key": "00112233445566778899aabb" } });
    std::fs::write(dir.join("settings.json"), settings.to_string()).unwrap();
    let studio = Studio::start(Arc::new(TestPlatform), Paths::at(&dir), "2.0.0");
    let feed_id = studio.settings().feeds[0].id.clone();
    let key = "00112233445566778899aabb";

    // Phone control: the key is required, actions change the score.
    assert_eq!(http(phone_port, "GET", "/api/state?key=nope", None).0, 401);
    let (code, text) = http(phone_port, "GET", &format!("/api/state?key={key}"), None);
    assert_eq!(code, 200, "{text}");
    let (code, _) = http(phone_port, "POST", &format!("/api/action?key={key}"), Some(&json!({ "type": "score", "team": "home", "delta": 3 })));
    assert_eq!(code, 200);
    assert_eq!(studio.state()["scoreboard"]["display"]["home"]["score"], "3");
    studio.act(&Action::OnAir { on: true }).unwrap();
    assert_eq!(studio.state()["show"]["live"]["1"]["scorebug"]["template"], "basketball-bold");
    assert_eq!(studio.state()["scoreboard"]["config"]["show"]["bug"], true);
    let (code, page) = http(phone_port, "GET", "/", None);
    assert!(code == 200 && page.contains("Quiver"));

    // The graphics server: the page and runtime for anyone on this Mac, the
    // program and pictures only with its token.
    let link = studio.state()["graphics"].clone();
    let gfx_port: u16 = link["base"].as_str().unwrap().rsplit(':').next().unwrap().parse().unwrap();
    let token = link["token"].as_str().unwrap().to_string();
    let (code, page) = http(gfx_port, "GET", "/gfx/program.html", None);
    assert!(code == 200 && page.contains("OGFX.connect"), "{page}");
    let (code, js) = http(gfx_port, "GET", "/gfx/ogfx.js", None);
    assert!(code == 200 && js.contains("class Stage"));
    assert_eq!(http(gfx_port, "GET", "/gfx/events?t=nope", None).0, 401);
    assert_eq!(http(gfx_port, "GET", "/media/x.png?t=nope", None).0, 401);
    assert_eq!(http(gfx_port, "GET", &format!("/media/..%2Fsettings.json?t={token}"), None).0, 404);

    // SRT: the scorebug over the green background.
    let srt = format!("srt://127.0.0.1:{srt_port}?mode=caller&latency=120");
    std::thread::sleep(Duration::from_millis(800));
    let frame = grab(&srt, 1920, 1080).expect("an SRT frame");
    let above = px(&frame, 1920, 300, 600);
    assert!(above[1] > 200 && above[0] < 60 && above[2] < 60, "above the scorebug is the green background: {above:?}");
    let bar: Vec<[u8; 3]> = (300..1600).step_by(50).map(|x| px(&frame, 1920, x, 968)).collect();
    assert!(bar.iter().filter(|p| !(p[1] > 200 && p[0] < 60)).count() > 20, "the scorebug bar is drawn: {bar:?}");
    assert!(wait_for(5, || studio.feed_statuses()[0].1.srt.as_ref().is_some_and(|s| s.ok)), "SRT status ok");

    // RTMP from the same feed.
    let frame = grab(&format!("rtmp://127.0.0.1:{rtmp_port}/live/game"), 1920, 1080).expect("an RTMP frame");
    assert!(px(&frame, 1920, 300, 600)[1] > 200);

    // A preview for the app and phones.
    assert!(preview_jpeg(phone_port, &feed_id, &key, 5), "a JPEG arrives on the preview stream");
    // Someone who starts watching a picture that isn't changing gets it at
    // once, not when it next changes (Windows' capture brings no frame
    // while a page is still).
    assert!(preview_jpeg(phone_port, &feed_id, &key, 2), "a second viewer of a still picture gets it right away");

    // The show: a lower third into the rundown, on air, and off.
    let lt = Graphic { name: "Coach".into(), template: "lower-third-name".into(), layer: "lower-third".into(), ..Graphic::default() };
    studio.show(&PlayoutAction::Save { item: lt, list: String::new() }).unwrap();
    studio.show(&PlayoutAction::Next).unwrap();
    assert_eq!(studio.state()["show"]["live"]["1"]["lower-third"]["template"], "lower-third-name");
    studio.show(&PlayoutAction::Clear { layer: "lower-third".into(), channel: 0 }).unwrap();
    assert!(studio.state()["show"]["live"]["1"].get("lower-third").is_none());

    // Channels: the scorebug moved to CG 2 leaves this output, which shows CG 1...
    let mut bug = studio.settings().playout.scorebug.clone();
    bug.channel = 2;
    studio.show(&PlayoutAction::Save { item: bug, list: String::new() }).unwrap();
    assert_eq!(studio.state()["show"]["live"]["2"]["scorebug"]["template"], "basketball-bold");
    assert!(studio.state()["show"]["live"]["1"].get("scorebug").is_none());
    assert_eq!(studio.state()["show"]["channels"][1]["name"], "CG 2");
    std::thread::sleep(Duration::from_millis(1200));
    let bar = px(&grab(&srt, 1920, 1080).expect("an SRT frame"), 1920, 700, 968);
    assert!(bar[1] > 200 && bar[0] < 60, "CG 2's scorebug isn't on CG 1's output: {bar:?}");
    // ...and comes back when the output shows CG 2.
    let mut f = studio.settings().feeds[0].clone();
    f.layers[0].channel = 2;
    studio.set_feed(f).unwrap();
    let frame = grab(&srt, 1920, 1080).expect("an SRT frame from the restarted output");
    let bar: Vec<[u8; 3]> = (300..1600).step_by(50).map(|x| px(&frame, 1920, x, 968)).collect();
    assert!(bar.iter().filter(|p| !(p[1] > 200 && p[0] < 60)).count() > 20, "an output on CG 2 shows CG 2's scorebug: {bar:?}");

    // Off air: the bar goes away.
    studio.act(&Action::OnAir { on: false }).unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    let frame = grab(&srt, 1920, 1080).expect("an SRT frame");
    let bar = px(&frame, 1920, 700, 968);
    assert!(bar[1] > 200 && bar[0] < 60, "off air shows only the background: {bar:?}");

    // Changing the feed restarts it on the new port.
    let new_port = free_port(true);
    let mut f = studio.settings().feeds[0].clone();
    f.srt_port = new_port;
    studio.set_feed(f).unwrap();
    assert!(grab(&format!("srt://127.0.0.1:{new_port}?mode=caller&latency=120"), 1920, 1080).is_ok());
    studio.shutdown();

    // Saved: the new port, and the channels.
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["feeds"][0]["srtPort"], new_port);
    assert_eq!(saved["feeds"][0]["layers"][0]["channel"], 2);
    assert_eq!(saved["playout"]["scorebug"]["channel"], 2);
}

#[test]
fn an_output_can_show_two_channels() {
    if !have("ffmpeg", "-version") || !have("srt-live-transmit", "-version") {
        eprintln!("skipping: needs ffmpeg and srt-live-transmit");
        return;
    }
    let dir = tmp("two-channels");
    let srt_port = free_port(true);
    // CG 1's scorebug layer only, behind all of CG 2.
    let layers = vec![
        Layer { channel: 1, only: vec!["scorebug".into()], ..Layer::default() },
        Layer { channel: 2, ..Layer::default() },
    ];
    let mut feed = Feed { name: "Board".into(), ndi: false, srt: true, srt_port, background: "#00ff00".into(), layers, ..Feed::default() };
    feed.normalize();
    let settings = json!({ "feeds": [feed], "phone": { "enabled": false, "port": free_port(false) } });
    std::fs::write(dir.join("settings.json"), settings.to_string()).unwrap();
    let studio = Studio::start(Arc::new(TestPlatform), Paths::at(&dir), "2.0.0");
    assert!(wait_for(10, || studio.feed_statuses().first().is_some_and(|(_, s)| s.layers.len() == 2 && s.layers.iter().all(|l| l.status == "Showing"))));
    let opened = OPENED.lock().unwrap().clone();
    assert!(opened.iter().any(|u| u.contains("&channel=1&layers=scorebug")), "{opened:?}");
    assert!(opened.iter().any(|u| u.contains("&channel=2") && !u.contains("layers=")), "{opened:?}");

    // The scorebug shows on this output from CG 1 or CG 2, but not from CG 3.
    let srt = format!("srt://127.0.0.1:{srt_port}?mode=caller&latency=120");
    let bar_drawn = |studio: &Studio| {
        std::thread::sleep(Duration::from_millis(1200));
        let frame = grab(&srt, 1920, 1080).expect("an SRT frame");
        (300..1600).step_by(50).map(|x| px(&frame, 1920, x, 968)).filter(|p| !(p[1] > 200 && p[0] < 60)).count() > 20 && studio.feed_statuses()[0].1.running
    };
    studio.act(&Action::OnAir { on: true }).unwrap();
    assert!(bar_drawn(&studio), "the scorebug from CG 1");
    for (channel, shown) in [(2, true), (3, false), (1, true)] {
        let mut bug = studio.settings().playout.scorebug.clone();
        bug.channel = channel;
        studio.show(&PlayoutAction::Save { item: bug, list: String::new() }).unwrap();
        assert_eq!(bar_drawn(&studio), shown, "the scorebug on CG {channel}");
    }
    studio.shutdown();
}

#[test]
fn imports_overlay_relay_once() {
    let base = tmp("import");
    let (data, old) = (base.join("Quiver"), base.join("Overlay Relay"));
    std::fs::create_dir_all(old.join("scoreboard/logos")).unwrap();
    // A 1x1 PNG.
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4,
        0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d,
        0x1d, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    std::fs::write(old.join("scoreboard/logos/home-0123456789abcdef.png"), png).unwrap();
    let config = json!({
        "outputs": [{ "id": "a1", "name": "Bug", "url": "http://127.0.0.1:18100/scorebug", "width": 1280, "height": 720, "ndi": false, "srt": false }],
        "scoreboard": { "teams": { "home": { "name": "EAGLES", "color": "#123456", "logo": "home-0123456789abcdef.png" }, "away": { "name": "HAWKS" } },
                        "port": free_port(false), "lan": false, "key": "ffeeddccbbaa99887766554433221100",
                        "source": { "enabled": false, "url": "http://127.0.0.1:18099/xml" } },
    });
    std::fs::write(old.join("config.json"), config.to_string()).unwrap();
    let studio = Studio::start(Arc::new(SoftPlatform), Paths { data: data.clone(), old_data: old.clone() }, "2.0.0");
    let s = studio.settings();
    assert_eq!(s.imported_from, "Overlay Relay");
    assert_eq!(s.scoreboard.teams.home.name, "EAGLES");
    assert_eq!(s.phone.key, "ffeeddccbbaa99887766554433221100");
    assert!(data.join("logos/home-0123456789abcdef.png").exists(), "the logo came across");
    assert_eq!(studio.take_notices().len(), 1);
    studio.set_logo(Side::Away, &std::fs::read(data.join("logos/home-0123456789abcdef.png")).unwrap()).unwrap();
    assert!(studio.logo_path(Side::Away).unwrap().exists());
    studio.shutdown();
    // The second start uses the saved settings, not the old ones.
    std::fs::write(old.join("config.json"), json!({ "scoreboard": { "teams": { "home": { "name": "OTHER" } } } }).to_string()).unwrap();
    let again = Studio::start(Arc::new(SoftPlatform), Paths { data, old_data: old }, "2.0.0");
    assert_eq!(again.settings().scoreboard.teams.home.name, "EAGLES");
    assert!(again.take_notices().is_empty());
    again.shutdown();
}

/// Rosters: a team linked to a spreadsheet, a lower third linked to a player
/// in it and a lineup linked to its starters, which follow the spreadsheet
/// whenever it's saved (on air too), and another sheet for the next game.
#[test]
fn graphics_follow_a_roster_spreadsheet() {
    use studio_core::roster::RosterLink;
    let dir = tmp("roster");
    std::fs::write(dir.join("settings.json"), json!({ "feeds": [], "phone": { "enabled": false } }).to_string()).unwrap();
    let studio = Studio::start(Arc::new(SoftPlatform), Paths::at(&dir.join("data")), "2.0.0");
    let csv = dir.join("hornets.csv");
    std::fs::write(&csv, "#,Name,Position,Grade,Stat,Starter\n1,Jordan Smith,G,Senior,8.5 PPG,x\n2,Riley Moore,F,Sophomore,,\n15,Morgan Hayes,C,Junior,6 REB,x\n").unwrap();
    studio.set_roster(Side::Home, RosterLink { path: csv.to_string_lossy().to_string(), sheet: String::new() }).unwrap();
    let state = studio.state();
    let home = &state["rosters"]["home"];
    assert_eq!(home["file"], "hornets.csv");
    assert_eq!(home["players"].as_array().unwrap().len(), 3);
    assert!(home["error"].is_null(), "{home}");
    assert!(state["rosters"]["away"].is_null());
    // The roster link is this computer's own setting.
    assert_eq!(studio.settings().rosters.home.path, csv.to_string_lossy());

    let save = |template: &str, layer: &str, fields: Value| {
        let g: Graphic = serde_json::from_value(json!({ "template": template, "layer": layer, "channel": 2, "fields": fields })).unwrap();
        let id = g.id.clone();
        studio.show(&PlayoutAction::Save { item: g, list: "rundown".into() }).unwrap();
        let rundown = studio.state()["show"]["rundown"].as_array().unwrap().clone();
        if id.is_empty() { rundown.last().unwrap()["id"].as_str().unwrap().to_string() } else { id }
    };
    let field = |id: &str, f: &str| -> String {
        let s = studio.state();
        let g = s["show"]["rundown"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap().clone();
        g["fields"][f].as_str().unwrap_or("").to_string()
    };
    // Saved with only the link, the lower third fills in from the roster.
    let l3 = save("lower-third-player", "lower-third", json!({ "roster": "home:1:Jordan Smith", "team": "away" }));
    assert_eq!(field(&l3, "name"), "Jordan Smith");
    assert_eq!(field(&l3, "number"), "1");
    assert_eq!(field(&l3, "details"), "Senior · G");
    assert_eq!(field(&l3, "stat"), "8.5 PPG");
    assert_eq!(field(&l3, "team"), "home");
    let lineup = save("fullscreen-lineup", "fullscreen", json!({ "roster": "home:starters", "title": "Hornets starters" }));
    assert_eq!(field(&lineup, "players"), "1, Jordan Smith, G\n15, Morgan Hayes, C");
    assert_eq!(field(&lineup, "title"), "Hornets starters", "fields the roster doesn't have are left as typed");

    // On air on CG 2.
    studio.show(&PlayoutAction::Take { item: l3.clone(), stay: true }).unwrap();
    let on_air = |studio: &Studio| studio.settings().playout.live.get("2:lower-third").and_then(|l| l.graphic.fields.get("stat").cloned()).unwrap_or_default();
    assert_eq!(on_air(&studio), "8.5 PPG");

    // The spreadsheet is saved with a new stat and new starters: the graphics
    // follow within a couple of seconds, the one on air included.
    std::thread::sleep(Duration::from_millis(1100)); // a new modified time, on file systems that keep whole seconds
    std::fs::write(&csv, "#,Name,Position,Grade,Stat,Starter\n1,Jordan Smith,G,Senior,11 PTS TONIGHT,x\n2,Riley Moore,F,Sophomore,,x\n15,Morgan Hayes,C,Junior,6 REB,\n").unwrap();
    assert!(wait_for(5, || field(&l3, "stat") == "11 PTS TONIGHT"), "the rundown graphic follows the spreadsheet");
    assert!(wait_for(2, || on_air(&studio) == "11 PTS TONIGHT"), "and so does the one on air");
    assert!(wait_for(2, || field(&lineup, "players") == "1, Jordan Smith, G\n2, Riley Moore, F"));

    // A broken save keeps the last good roster, and says what's wrong.
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(&csv, "Position,Grade\nG,Senior\n").unwrap();
    assert!(wait_for(5, || studio.state()["rosters"]["home"]["error"].as_str().is_some_and(|e| e.contains("Name"))));
    assert_eq!(field(&l3, "stat"), "11 PTS TONIGHT");

    // The next game: the boys' sheet of a workbook. The lineup follows; the
    // lower third's player isn't on it, so it keeps what it said.
    let book = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../studio-core/tests/data/rosters.xlsx");
    studio.set_roster(Side::Home, RosterLink { path: book.to_string_lossy().to_string(), sheet: "Boys".into() }).unwrap();
    let state = studio.state();
    assert_eq!(state["rosters"]["home"]["sheet"], "Boys");
    assert_eq!(state["rosters"]["home"]["sheets"], json!(["Girls", "Boys"]));
    assert_eq!(field(&lineup, "players"), "", "no one is marked as a starter on that sheet");
    assert_eq!(field(&l3, "name"), "Jordan Smith");

    // Unlinked: graphics keep what they say.
    studio.set_roster(Side::Home, RosterLink::default()).unwrap();
    assert!(studio.state()["rosters"]["home"].is_null());
    assert_eq!(field(&l3, "name"), "Jordan Smith");
    studio.shutdown();
}
