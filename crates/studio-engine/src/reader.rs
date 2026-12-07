//! The scoreboard reader: reads the score, clocks, period and fouls from a
//! camera, capture card, NDI source or video file (or takes them from a
//! ScoreSight-style data feed) and hands them to the scoreboard.

use crate::clock;
use crate::platform::{FrameSource, OwnedFrame, Platform};
use crate::preview::PreviewHub;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use studio_core::feed::{parse_feed, usable_state};
use studio_core::settings::{DigitStyle, ReaderSettings, ReaderSourceKind};
use studio_core::{Field, Scoreboard};
use studio_mac::ndi;
use studio_reader::{read_regions, Frame, PixelFormat, Region};
use studio_render::frame::{bgra_to_rgba, preview_jpeg, PreviewBackdrop};
use studio_render::Rgb;

/// The preview id for the reader's video.
pub const PREVIEW: &str = "reader";

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderStatus {
    pub running: bool,
    pub source: String,
    /// Readings per second actually made.
    pub rate: f32,
    pub width: usize,
    pub height: usize,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct ReaderEnv {
    pub platform: Arc<dyn Platform>,
    pub scoreboard: Arc<Mutex<Scoreboard>>,
    pub previews: Arc<PreviewHub>,
    pub ndi_lib: String,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    status: Mutex<ReaderStatus>,
    /// The newest video frame, for setting boxes up.
    frame: Mutex<Option<Arc<OwnedFrame>>>,
}

pub struct ReaderHandle {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    scoreboard: Arc<Mutex<Scoreboard>>,
}

impl ReaderHandle {
    pub fn start(cfg: ReaderSettings, env: ReaderEnv) -> ReaderHandle {
        let shared = Arc::new(Shared::default());
        let scoreboard = env.scoreboard.clone();
        let sh = shared.clone();
        let thread = std::thread::Builder::new().name("reader".into()).spawn(move || run(cfg, env, sh)).expect("reader thread");
        ReaderHandle { shared, thread: Some(thread), scoreboard }
    }

    pub fn status(&self) -> ReaderStatus {
        self.shared.status.lock().unwrap().clone()
    }

    pub fn frame(&self) -> Option<Arc<OwnedFrame>> {
        self.shared.frame.lock().unwrap().clone()
    }
}

impl Drop for ReaderHandle {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // Keep showing what was last read, as manual values.
        self.scoreboard.lock().unwrap().forget_readings(true, clock::now_ms());
    }
}

fn set_status(sh: &Shared, f: impl FnOnce(&mut ReaderStatus)) {
    f(&mut sh.status.lock().unwrap());
}

fn run(cfg: ReaderSettings, env: ReaderEnv, sh: Arc<Shared>) {
    set_status(&sh, |s| s.running = true);
    match cfg.kind {
        ReaderSourceKind::None => set_status(&sh, |s| s.error = Some("Pick what to read the scoreboard from.".into())),
        ReaderSourceKind::Feed => feed_loop(&cfg, &env, &sh),
        kind => {
            let source: Result<Box<dyn FrameSource>, String> = match kind {
                ReaderSourceKind::Camera => env.platform.camera(&cfg.device),
                ReaderSourceKind::File => env.platform.video_file(&PathBuf::from(&cfg.path)),
                _ => NdiSource::open(&env.ndi_lib, &cfg.device).map(|s| Box::new(s) as Box<dyn FrameSource>),
            };
            match source {
                Ok(src) => video_loop(&cfg, &env, &sh, src),
                Err(e) => set_status(&sh, |s| s.error = Some(e)),
            }
        }
    }
    set_status(&sh, |s| s.running = false);
}

/// ScoreSight (or anything serving XML or JSON): poll it and map its fields.
fn feed_loop(cfg: &ReaderSettings, env: &ReaderEnv, sh: &Shared) {
    set_status(sh, |s| s.source = cfg.url.clone());
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(2))).build().into();
    let every = Duration::from_millis((1000 / cfg.rate.max(1)) as u64).max(Duration::from_millis(100));
    let mut count = 0u32;
    let mut since = Instant::now();
    while !sh.stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        let result = agent.get(&cfg.url).call().map_err(|e| e.to_string()).and_then(|mut r| r.body_mut().read_to_string().map_err(|e| e.to_string()));
        match result.and_then(|body| parse_feed(&body)) {
            Ok(doc) => {
                let now = clock::now_ms();
                let mut sb = env.scoreboard.lock().unwrap();
                for f in Field::ALL {
                    let Some(name) = cfg.feed_map.get(&f) else { continue };
                    if let Some(v) = doc.fields.get(name) {
                        if usable_state(&v.state) {
                            sb.apply_reading(f, &v.value, now);
                        }
                    }
                }
                drop(sb);
                count += 1;
                set_status(sh, |s| s.error = None);
            }
            Err(e) => set_status(sh, |s| s.error = Some(format!("Can't read {}: {e}", cfg.url))),
        }
        if since.elapsed() >= Duration::from_secs(2) {
            let rate = count as f32 / since.elapsed().as_secs_f32();
            set_status(sh, |s| s.rate = rate);
            count = 0;
            since = Instant::now();
        }
        sleep_until(sh, started + every);
    }
}

fn sleep_until(sh: &Shared, t: Instant) {
    while !sh.stop.load(Ordering::SeqCst) {
        let now = Instant::now();
        if now >= t {
            return;
        }
        std::thread::sleep((t - now).min(Duration::from_millis(50)));
    }
}

fn video_loop(cfg: &ReaderSettings, env: &ReaderEnv, sh: &Shared, mut src: Box<dyn FrameSource>) {
    let segment: Vec<(Field, Region)> = cfg
        .boxes
        .iter()
        .filter(|b| b.style == DigitStyle::Segments)
        .filter_map(|b| b.field.map(|f| (f, Region { x: b.x, y: b.y, w: b.w, h: b.h, slant: b.slant })))
        .collect();
    let text: Vec<(Field, (f32, f32, f32, f32))> =
        cfg.boxes.iter().filter(|b| b.style == DigitStyle::Text).filter_map(|b| b.field.map(|f| (f, (b.x, b.y, b.w, b.h)))).collect();
    let every = Duration::from_millis((1000 / cfg.rate.max(1)) as u64);
    let mut last_read = Instant::now() - every;
    let mut last_frame = Instant::now();
    // NDI takes a few seconds to find and connect to a source, so wait longer for the first picture.
    let mut grace = Duration::from_secs(10);
    let mut last_preview = Instant::now() - Duration::from_secs(1);
    let mut last_kept = Instant::now() - Duration::from_secs(1);
    let mut count = 0u32;
    let mut since = Instant::now();
    let mut rgba = Vec::new();
    while !sh.stop.load(Ordering::SeqCst) {
        let Some(frame) = src.next(Duration::from_millis(300)) else {
            if last_frame.elapsed() > grace {
                set_status(sh, |s| s.error = Some("No video is coming in.".into()));
            }
            continue;
        };
        last_frame = Instant::now();
        grace = Duration::from_secs(3);
        set_status(sh, |s| {
            s.error = None;
            s.width = frame.width;
            s.height = frame.height;
        });
        if last_read.elapsed() >= every {
            last_read = Instant::now();
            read_frame(env, &frame, &segment, &text);
            count += 1;
        }
        if last_preview.elapsed() >= Duration::from_millis(200) && env.previews.wanted(PREVIEW) {
            last_preview = Instant::now();
            rgba.resize(frame.width * frame.height * 4, 0);
            bgra_to_rgba(&frame.data, frame.stride, &mut rgba, frame.width, frame.height);
            let jpeg = preview_jpeg(&rgba, frame.width as u32, frame.height as u32, 960, 75, PreviewBackdrop::Color(Rgb::BLACK));
            env.previews.publish(PREVIEW, jpeg);
        }
        if since.elapsed() >= Duration::from_secs(2) {
            let rate = count as f32 / since.elapsed().as_secs_f32();
            set_status(sh, |s| s.rate = rate);
            count = 0;
            since = Instant::now();
        }
        if last_kept.elapsed() >= Duration::from_millis(200) {
            last_kept = Instant::now();
            *sh.frame.lock().unwrap() = Some(Arc::new(frame));
        }
    }
}

fn read_frame(env: &ReaderEnv, frame: &OwnedFrame, segment: &[(Field, Region)], text: &[(Field, (f32, f32, f32, f32))]) {
    let f = Frame { data: &frame.data, width: frame.width, height: frame.height, stride: frame.stride, format: PixelFormat::Bgra };
    let regions: Vec<Region> = segment.iter().map(|(_, r)| *r).collect();
    let readings = read_regions(&f, &regions);
    let texts: Vec<(Field, Option<String>)> = text.iter().map(|(field, r)| (*field, env.platform.recognize_text(frame, *r))).collect();
    let now = clock::now_ms();
    let mut sb = env.scoreboard.lock().unwrap();
    for ((field, _), reading) in segment.iter().zip(readings) {
        if let Some(r) = reading {
            sb.apply_reading(*field, &r.text, now);
        }
    }
    for (field, t) in texts {
        if let Some(t) = t {
            sb.apply_reading(field, &t, now);
        }
    }
}

/// Video from an NDI source.
struct NdiSource {
    recv: ndi::Receiver,
}

impl NdiSource {
    fn open(lib: &str, source: &str) -> Result<NdiSource, String> {
        if source.trim().is_empty() {
            return Err("Pick an NDI source.".into());
        }
        let lib = (!lib.is_empty()).then(|| PathBuf::from(lib));
        let n = ndi::load(lib.as_deref())?;
        Ok(NdiSource { recv: ndi::Receiver::new(n, source, "Overlay Studio scoreboard reader")? })
    }
}

impl FrameSource for NdiSource {
    fn next(&mut self, timeout: Duration) -> Option<OwnedFrame> {
        let v = self.recv.video(timeout.as_millis() as u32)?;
        // BGRA or BGRX, four bytes a pixel either way.
        Some(OwnedFrame { width: v.width(), height: v.height(), stride: v.stride(), data: v.data().to_vec() })
    }
}
