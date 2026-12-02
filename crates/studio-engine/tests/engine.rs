//! The engine end to end on any machine with ffmpeg and srt-live-transmit:
//! a feed with the scorebug out over SRT and RTMP, phone control, previews,
//! and importing Overlay Relay's settings.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use studio_core::settings::Feed;
use studio_core::{Action, Side};
use studio_engine::soft::SoftPlatform;
use studio_engine::{Paths, Studio};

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
    let studio = Studio::start(Arc::new(SoftPlatform), Paths::at(&dir), "2.0.0");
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
    let (code, page) = http(phone_port, "GET", "/", None);
    assert!(code == 200 && page.contains("Overlay Studio"));

    // SRT: the scorebug over the green background.
    let srt = format!("srt://127.0.0.1:{srt_port}?mode=caller&latency=120");
    std::thread::sleep(Duration::from_millis(800)); // let the wipe-on finish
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
    let mut s = TcpStream::connect(("127.0.0.1", phone_port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(s, "GET /preview/{feed_id}?key={key} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 8192];
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) && !got.windows(2).any(|w| w == [0xff, 0xd9]) {
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
    assert!(got.windows(3).any(|w| w == [0xff, 0xd8, 0xff]), "a JPEG arrives on the preview stream");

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

    // Saved: the score and the new port.
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["feeds"][0]["srtPort"], new_port);
}

#[test]
fn imports_overlay_relay_once() {
    let base = tmp("import");
    let (data, old) = (base.join("Overlay Studio"), base.join("Overlay Relay"));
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
