//! Helpers for the interop tests: real H.264 from ffmpeg, and decoding what
//! receivers got. The tests skip themselves when the tools aren't installed.

#![allow(dead_code)]

use std::process::{Command, Stdio};
use studio_stream::h264::{annexb_nalus, nal_type, to_avcc};
use studio_stream::{AvcConfig, VideoFrame};

pub fn have(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

/// A clip of `frames` frames at 30 fps, encoded the way the app's encoder
/// produces them (no B-frames, a keyframe each second), split into frames.
pub fn h264_clip(frames: u32) -> (AvcConfig, Vec<VideoFrame>) {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30"])
        .args(["-frames:v", &frames.to_string(), "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency"])
        .args(["-bf", "0", "-g", "30", "-pix_fmt", "yuv420p", "-x264-params", "aud=1", "-f", "h264", "-"])
        .output()
        .expect("ffmpeg runs");
    assert!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    let nalus = annexb_nalus(&out.stdout);
    let mut cfg = AvcConfig::default();
    let mut list: Vec<VideoFrame> = Vec::new();
    let mut cur: Vec<&[u8]> = Vec::new();
    let mut key = false;
    let mut flush = |cur: &mut Vec<&[u8]>, key: &mut bool, list: &mut Vec<VideoFrame>| {
        if !cur.is_empty() {
            let n = list.len() as u64;
            list.push(VideoFrame { avcc: to_avcc(cur), keyframe: *key, pts_us: n * 1_000_000 / 30 });
            cur.clear();
            *key = false;
        }
    };
    for n in nalus {
        match nal_type(n) {
            9 => flush(&mut cur, &mut key, &mut list),
            7 => cfg.sps = n.to_vec(),
            8 => cfg.pps = n.to_vec(),
            6 => {} // SEI: leave out, as VideoToolbox frames carry none we need
            t => {
                if t == 5 {
                    key = true;
                }
                cur.push(n);
            }
        }
    }
    flush(&mut cur, &mut key, &mut list);
    (cfg, list)
}

/// Video frames ffmpeg can decode from a file, and any errors it printed.
pub fn decode_frames(path: &str) -> (usize, String) {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i", path, "-map", "0:v:0", "-f", "framecrc", "-"])
        .output()
        .expect("ffmpeg runs");
    let text = String::from_utf8_lossy(&out.stdout);
    let frames = text.lines().filter(|l| !l.starts_with('#') && l.starts_with("0,")).count();
    (frames, String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Streams present in a file, by codec name.
pub fn codecs(path: &str) -> Vec<String> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_name", "-of", "csv=p=0", path])
        .output()
        .expect("ffprobe runs");
    String::from_utf8_lossy(&out.stdout).lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

pub fn tmp(name: &str) -> String {
    let dir = std::env::temp_dir().join("studio-stream-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}
