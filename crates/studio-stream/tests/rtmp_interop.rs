//! The RTMP server against ffmpeg as a player, with real H.264.

mod common;

use common::*;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use studio_stream::rtmp::RtmpServer;

fn player(port: u16, key: &str, name: &str, secs: u32) -> (Child, String) {
    let out = tmp(&format!("{name}.flv"));
    let child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-rw_timeout", "8000000"])
        .args(["-i", &format!("rtmp://127.0.0.1:{port}/live/{key}"), "-t", &secs.to_string(), "-c", "copy", &out])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ffmpeg runs");
    (child, out)
}

fn wait_exit(child: &mut Child, secs: u64) -> Option<bool> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Ok(Some(st)) = child.try_wait() {
            return Some(st.success());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    None
}

#[test]
fn players_get_video_and_join_midway_at_a_keyframe() {
    if !have("ffmpeg", &["-version"]) {
        eprintln!("skipping: needs ffmpeg");
        return;
    }
    let (cfg, frames) = h264_clip(150);
    let server = RtmpServer::bind(0).unwrap();
    server.register("scorebug", 640, 360, 30.0);
    let (mut early, early_out) = player(server.port(), "scorebug", "early", 3);
    let deadline = Instant::now() + Duration::from_secs(10);
    while server.players("scorebug") == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(server.players("Scorebug"), 1, "keys aren't case-sensitive");
    let start = Instant::now();
    let mut late = None;
    for f in &frames {
        let due = Duration::from_micros(f.pts_us);
        if let Some(w) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(w);
        }
        server.push("scorebug", &cfg, f);
        // A second player joins 1.6 s in, mid-GOP.
        if late.is_none() && f.pts_us >= 1_600_000 {
            late = Some(player(server.port(), "scorebug", "late", 2));
        }
    }
    let (mut late, late_out) = late.unwrap();
    assert_eq!(wait_exit(&mut early, 10), Some(true), "early player finished");
    assert_eq!(wait_exit(&mut late, 10), Some(true), "late player finished");
    let (n, err) = decode_frames(&early_out);
    assert!(n >= 85, "early player decoded {n} frames (3 s at 30 fps): {err}");
    assert!(err.is_empty(), "decode errors: {err}");
    let (n, err) = decode_frames(&late_out);
    assert!(n >= 55, "late player decoded {n} frames: {err}");
    assert!(err.is_empty(), "the late player started cleanly at a keyframe: {err}");
    let c = codecs(&early_out);
    assert!(c.contains(&"h264".to_string()) && c.contains(&"aac".to_string()), "{c:?}");

    // An unknown key is refused.
    let (mut nope, _) = player(server.port(), "nothing-here", "nope", 1);
    assert_eq!(wait_exit(&mut nope, 15), Some(false));
}
