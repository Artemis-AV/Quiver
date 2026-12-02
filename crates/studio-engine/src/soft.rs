//! A software H.264 encoder through ffmpeg, for tests and for running the
//! engine where there's no hardware encoder.

use crate::platform::{EncodedSink, Encoder, Platform};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use studio_stream::h264::{annexb_nalus, nal_type, to_avcc};
use studio_stream::{AvcConfig, VideoFrame};

pub struct FfmpegEncoder {
    child: Child,
    stdin: Option<ChildStdin>,
    reader: Option<std::thread::JoinHandle<()>>,
    width: usize,
    height: usize,
    buf: Vec<u8>,
    pts: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<u64>>>,
}

impl FfmpegEncoder {
    pub fn new(width: u32, height: u32, fps: f64, kbps: u32, sink: EncodedSink) -> Result<FfmpegEncoder, String> {
        let gop = (fps * 2.0).round().max(1.0) as u32;
        let mut child = Command::new(std::env::var("FFMPEG").unwrap_or_else(|_| "ffmpeg".into()))
            .args(["-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra"])
            .args(["-s", &format!("{width}x{height}"), "-r", &format!("{fps}"), "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-bf", "0", "-g", &gop.to_string()])
            .args(["-b:v", &format!("{kbps}k"), "-pix_fmt", "yuv420p", "-x264-params", "aud=1:repeat-headers=1"])
            .args(["-f", "h264", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let stdin = child.stdin.take();
        let mut stdout = child.stdout.take().ok_or("ffmpeg has no output")?;
        let pts = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
        let pts2 = pts.clone();
        let reader = std::thread::spawn(move || {
            let mut pending = Vec::new();
            let mut cfg = AvcConfig::default();
            let mut chunk = vec![0u8; 1 << 16];
            let emit = |au: &[u8], cfg: &mut AvcConfig| {
                let nalus = annexb_nalus(au);
                let mut keyframe = false;
                let mut keep = Vec::new();
                for n in nalus {
                    match nal_type(n) {
                        7 => cfg.sps = n.to_vec(),
                        8 => cfg.pps = n.to_vec(),
                        9 | 6 => {}
                        t => {
                            keyframe |= t == 5;
                            keep.push(n);
                        }
                    }
                }
                if keep.is_empty() {
                    return;
                }
                let pts_us = pts2.lock().unwrap().pop_front().unwrap_or(0);
                sink(cfg, &VideoFrame { avcc: to_avcc(&keep), keyframe, pts_us });
            };
            loop {
                let n = match stdout.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                pending.extend_from_slice(&chunk[..n]);
                // Access units start with an AUD (00 00 00 01 09); emit each complete one.
                loop {
                    let starts: Vec<usize> = (0..pending.len().saturating_sub(4))
                        .filter(|&i| pending[i..i + 4] == [0, 0, 0, 1] && pending[i + 4] & 0x1f == 9)
                        .take(2)
                        .collect();
                    if starts.len() < 2 {
                        break;
                    }
                    let au: Vec<u8> = pending.drain(..starts[1]).collect();
                    emit(&au, &mut cfg);
                }
            }
            if !pending.is_empty() {
                emit(&pending, &mut cfg);
            }
        });
        Ok(FfmpegEncoder { child, stdin, reader: Some(reader), width: width as usize, height: height as usize, buf: Vec::new(), pts })
    }
}

impl Encoder for FfmpegEncoder {
    fn encode(&mut self, pts_us: u64, _keyframe: bool, fill: &mut dyn FnMut(&mut [u8], usize)) -> Result<(), String> {
        let stride = self.width * 4;
        self.buf.resize(stride * self.height, 0);
        fill(&mut self.buf, stride);
        self.pts.lock().unwrap().push_back(pts_us);
        let stdin = self.stdin.as_mut().ok_or("the encoder stopped")?;
        stdin.write_all(&self.buf).map_err(|e| format!("ffmpeg: {e}"))
    }
}

impl Drop for FfmpegEncoder {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
    }
}

/// A platform with only a software encoder: SRT, RTMP and NDI work, the rest
/// reports that it needs the Mac app.
pub struct SoftPlatform;

impl Platform for SoftPlatform {
    fn encoder(&self, width: u32, height: u32, fps: f64, kbps: u32, sink: EncodedSink) -> Result<Box<dyn Encoder>, String> {
        Ok(Box::new(FfmpegEncoder::new(width, height, fps, kbps, sink)?))
    }
}
