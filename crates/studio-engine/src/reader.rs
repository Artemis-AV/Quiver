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
use studio_core::settings::{DigitStyle, Picture, ReadBox, ReaderSettings, ReaderSourceKind};
use studio_core::{Field, Scoreboard};
use studio_mac::ndi;
use studio_reader::{auto_cuts, read_regions, Frame, PixelFormat, Region, Tuning};
use studio_render::frame::{bgra_to_rgba, preview_jpeg, PreviewBackdrop};
use studio_render::Rgb;

/// The preview id for the reader's video.
pub const PREVIEW: &str = "reader";
/// The whole picture as the reader sees it, as Scoreboard OCR shows it: lit
/// white, the rest black, with each box laid over it in its field's colour.
pub const VIEW: &str = "reader-view";

/// The picture controls as the reader takes them.
pub fn tuning_of(p: &Picture) -> Tuning {
    Tuning {
        levels: (!p.auto_levels).then_some((p.black, p.white)),
        high_contrast: p.high_contrast,
        dark_digits: if p.auto_invert { None } else { Some(p.invert) },
        connect: p.connectivity,
        erode: p.erode,
        dilate: p.dilate,
        italic: p.italic as f32,
    }
}

/// A box as the reader reads it, with the picture controls.
pub fn region_of(b: &ReadBox, p: &Picture) -> Region {
    Region { x: b.x, y: b.y, w: b.w, h: b.h, slant: b.slant, tuning: tuning_of(p) }
}

/// Where hand-set levels take over from: a black and a white level either
/// side of the boxes' automatic cut (the middle one, when they differ), so
/// moving a slider doesn't make the picture jump.
pub fn levels_from_cut(cut: u8) -> [u8; 2] {
    [cut.saturating_sub(32), cut.saturating_add(32).max(cut.saturating_sub(32) + 1)]
}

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
    /// While the levels are automatic: the black and white levels that match
    /// what the reader is doing, for the sliders to show and start from.
    pub auto_levels: Option<[u8; 2]>,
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
    /// Boxes or picture controls changed while reading, to take up without
    /// reopening the video.
    setup: Mutex<Option<(Vec<ReadBox>, Picture)>>,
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

    /// Read with these boxes and picture controls from the next frame on,
    /// keeping the video open: moving a box or a slider mid-game doesn't drop
    /// a reading.
    pub fn set_setup(&self, boxes: Vec<ReadBox>, picture: Picture) {
        *self.shared.setup.lock().unwrap() = Some((boxes, picture));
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

type TextBox = (Field, (f32, f32, f32, f32));

fn split_boxes(boxes: &[ReadBox], picture: &Picture) -> (Vec<(Field, Region)>, Vec<TextBox>) {
    let segment = boxes.iter().filter(|b| b.style == DigitStyle::Segments).filter_map(|b| b.field.map(|f| (f, region_of(b, picture)))).collect();
    let text = boxes.iter().filter(|b| b.style == DigitStyle::Text).filter_map(|b| b.field.map(|f| (f, (b.x, b.y, b.w, b.h)))).collect();
    (segment, text)
}

/// Each field's colour on the reader tab (`FIELD_COLORS` in app.js), for its
/// box in the reader view.
fn field_color(f: Field) -> [u8; 3] {
    let hex = match f {
        Field::HomeScore => 0x3e8ef7,
        Field::AwayScore => 0xe5484d,
        Field::Clock => 0xf5a524,
        Field::Period => 0xa78bfa,
        Field::ShotClock => 0x30a46c,
        Field::HomeFouls => 0x7dd3fc,
        Field::AwayFouls => 0xfda4af,
        Field::Down => 0xf472b6,
        Field::ToGo => 0xfb923c,
        Field::BallOn => 0xfacc15,
        Field::HomeTimeouts => 0x67e8f9,
        Field::AwayTimeouts => 0xfca5a5,
        Field::Inning => 0xa78bfa,
        Field::Balls => 0x4ade80,
        Field::Strikes => 0xf87171,
        Field::Outs => 0xfbbf24,
    };
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

/// The middle of the boxes' automatic cuts, if any box is lit.
fn middle_cut(cuts: &[Option<u8>]) -> Option<u8> {
    let mut c: Vec<u8> = cuts.iter().flatten().copied().collect();
    c.sort_unstable();
    c.get(c.len() / 2).copied()
}

/// The whole picture as the reader sees it, the way Scoreboard OCR shows it:
/// lit white and the rest black, by the picture controls (outside the boxes
/// at the boxes' middle cut when the levels are automatic). Inside each box
/// is exactly what that box reads, under a see-through wash of its field's
/// colour with a solid edge.
fn reader_view(frame: &OwnedFrame, rgba: &mut [u8], boxes: &[(Field, Region)], tuning: Tuning, cut: u8) {
    for px in rgba.chunks_exact_mut(4) {
        let bright = px[0].max(px[1]).max(px[2]);
        let on = if tuning.lit(bright, cut) { 255 } else { 0 };
        px[..3].fill(on);
    }
    let f = Frame { data: &frame.data, width: frame.width, height: frame.height, stride: frame.stride, format: PixelFormat::Bgra };
    let (fw, fh) = (frame.width as f32, frame.height as f32);
    for (field, r) in boxes {
        let (x0, y0) = ((r.x * fw) as usize, (r.y * fh) as usize);
        let (x1, y1) = ((((r.x + r.w) * fw) as usize).min(frame.width), (((r.y + r.h) * fh) as usize).min(frame.height));
        if x1 <= x0 + 2 || y1 <= y0 + 2 {
            continue;
        }
        let v = studio_reader::view(&f, *r).filter(|v| v.w > 0 && v.h > 0);
        let c = field_color(*field);
        let edge = ((x1 - x0).min(y1 - y0) / 60).max(2);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * frame.width + x) * 4;
                let on = match &v {
                    Some(v) => v.get(((x - x0) * v.w / (x1 - x0)).min(v.w - 1), ((y - y0) * v.h / (y1 - y0)).min(v.h - 1)),
                    None => rgba[i],
                };
                let border = x < x0 + edge || x >= x1 - edge || y < y0 + edge || y >= y1 - edge;
                for (k, ch) in c.iter().enumerate() {
                    // Lit shows through the wash a light tint of the colour; unlit, a dark one.
                    rgba[i + k] = if border { *ch } else { ((on as u16 * 6 + *ch as u16 * 4) / 10) as u8 };
                }
            }
        }
    }
}

fn video_loop(cfg: &ReaderSettings, env: &ReaderEnv, sh: &Shared, mut src: Box<dyn FrameSource>) {
    let mut picture = cfg.picture.clone();
    let (mut segment, mut text) = split_boxes(&cfg.boxes, &picture);
    // At 30 a second, every frame: a little early is fine, so a frame that
    // comes a touch soon isn't skipped.
    let every = Duration::from_millis((800 / cfg.rate.max(1)) as u64);
    // Text recognition is slower: at most 10 a second.
    let text_every = every.max(Duration::from_millis(100));
    let mut last_read = Instant::now() - every;
    let mut last_text = Instant::now() - text_every;
    let mut last_cut = Instant::now() - Duration::from_secs(1);
    let mut cut: Option<u8> = None;
    let mut last_frame = Instant::now();
    // NDI takes a few seconds to find and connect to a source, so wait longer for the first picture.
    let mut grace = Duration::from_secs(10);
    let mut last_preview = Instant::now() - Duration::from_secs(1);
    let mut last_kept = Instant::now() - Duration::from_secs(1);
    let mut count = 0u32;
    let mut since = Instant::now();
    let mut rgba = Vec::new();
    let mut last_view = Instant::now() - Duration::from_secs(1);
    let mut view_rgba = Vec::new();
    while !sh.stop.load(Ordering::SeqCst) {
        if let Some((boxes, p)) = sh.setup.lock().unwrap().take() {
            picture = p;
            (segment, text) = split_boxes(&boxes, &picture);
            last_cut = Instant::now() - Duration::from_secs(1);
        }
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
            let with_text = !text.is_empty() && last_text.elapsed() >= text_every;
            if with_text {
                last_text = Instant::now();
            }
            read_frame(env, &frame, &segment, if with_text { &text } else { &[] });
            count += 1;
        }
        // Where the automatic levels are cutting, twice a second: for the
        // sliders to show, and for the reader view outside the boxes.
        if last_cut.elapsed() >= Duration::from_millis(500) {
            last_cut = Instant::now();
            let f = Frame { data: &frame.data, width: frame.width, height: frame.height, stride: frame.stride, format: PixelFormat::Bgra };
            let regions: Vec<Region> = segment.iter().map(|(_, r)| *r).collect();
            cut = middle_cut(&auto_cuts(&f, &regions));
            let auto = picture.auto_levels.then_some(()).and(cut.map(levels_from_cut));
            set_status(sh, |s| s.auto_levels = auto);
        }
        if last_preview.elapsed() >= Duration::from_millis(200) && env.previews.wanted(PREVIEW) {
            last_preview = Instant::now();
            rgba.resize(frame.width * frame.height * 4, 0);
            bgra_to_rgba(&frame.data, frame.stride, &mut rgba, frame.width, frame.height);
            let jpeg = preview_jpeg(&rgba, frame.width as u32, frame.height as u32, 960, 75, PreviewBackdrop::Color(Rgb::BLACK));
            env.previews.publish(PREVIEW, jpeg);
        }
        if last_view.elapsed() >= Duration::from_millis(150) && env.previews.wanted(VIEW) {
            last_view = Instant::now();
            view_rgba.resize(frame.width * frame.height * 4, 0);
            bgra_to_rgba(&frame.data, frame.stride, &mut view_rgba, frame.width, frame.height);
            reader_view(&frame, &mut view_rgba, &segment, tuning_of(&picture), cut.unwrap_or(127));
            let jpeg = preview_jpeg(&view_rgba, frame.width as u32, frame.height as u32, 960, 80, PreviewBackdrop::Color(Rgb::BLACK));
            env.previews.publish(VIEW, jpeg);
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

fn read_frame(env: &ReaderEnv, frame: &OwnedFrame, segment: &[(Field, Region)], text: &[TextBox]) {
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
        Ok(NdiSource { recv: ndi::Receiver::new(n, source, "Quiver scoreboard reader")? })
    }
}

impl FrameSource for NdiSource {
    fn next(&mut self, timeout: Duration) -> Option<OwnedFrame> {
        let v = self.recv.video(timeout.as_millis() as u32)?;
        // BGRA or BGRX, four bytes a pixel either way.
        Some(OwnedFrame { width: v.width(), height: v.height(), stride: v.stride(), data: v.data().to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey frame (90) with a bright red bar (a lit "1") inside the box, and
    /// a dimmer one (140) outside it.
    fn bars() -> OwnedFrame {
        let (w, h) = (200usize, 100usize);
        let mut data = vec![90u8; w * h * 4];
        for y in 20..80 {
            for x in 100..110 {
                let i = (y * w + x) * 4;
                data[i..i + 3].copy_from_slice(&[40, 40, 250]); // BGRA: red
            }
            for x in 20..30 {
                let i = (y * w + x) * 4;
                data[i..i + 3].copy_from_slice(&[30, 30, 140]);
            }
        }
        OwnedFrame { width: w, height: h, stride: w * 4, data }
    }

    #[test]
    fn the_reader_view_shows_the_whole_picture_black_and_white_with_the_boxes_over_it() {
        let frame = bars();
        let (w, h) = (frame.width, frame.height);
        let b = ReadBox { field: Some(Field::HomeScore), x: 0.4, y: 0.1, w: 0.2, h: 0.8, ..ReadBox::default() };
        let view = |p: &Picture, cut: u8| {
            let (segment, _) = split_boxes(&[b.clone()], p);
            let mut rgba = vec![0u8; w * h * 4];
            bgra_to_rgba(&frame.data, frame.stride, &mut rgba, w, h);
            reader_view(&frame, &mut rgba, &segment, tuning_of(p), cut);
            move |x: usize, y: usize| [rgba[(y * w + x) * 4], rgba[(y * w + x) * 4 + 1], rgba[(y * w + x) * 4 + 2]]
        };
        // Automatic: outside the box, lit from the boxes' cut up.
        let at = view(&Picture::default(), 120);
        assert_eq!(at(25, 50), [255; 3], "the dimmer bar outside the box is over the cut");
        assert_eq!(at(10, 50), [0; 3], "the face is black");
        let [r, g, bl] = at(105, 50);
        assert!(r > 170 && g > 170 && bl > 170, "the lit bar shows light through the box's wash: {:?}", [r, g, bl]);
        let [r, g, bl] = at(85, 50);
        assert!(r < 60 && g < 120 && bl > 60, "the unlit face inside the box shows the box's colour, dark: {:?}", [r, g, bl]);
        assert_eq!(at(81, 50), [0x3e, 0x8e, 0xf7], "the box's edge is solid");
        // Levels by hand: a black level above the dimmer bar drops it.
        let at = view(&Picture { auto_levels: false, black: 160, white: 255, ..Picture::default() }, 120);
        assert_eq!(at(25, 50), [0; 3]);
    }

    #[test]
    fn the_picture_controls_reach_the_reader() {
        let p = Picture { auto_levels: false, black: 10, white: 200, invert: true, auto_invert: false, high_contrast: true, italic: -4, connectivity: 3, erode: 1, dilate: 2 };
        let t = region_of(&ReadBox { slant: 5.0, ..ReadBox::default() }, &p);
        assert_eq!(t.slant, 5.0);
        let t = t.tuning;
        assert_eq!((t.levels, t.dark_digits, t.high_contrast, t.italic, t.connect, t.erode, t.dilate), (Some((10, 200)), Some(true), true, -4.0, 3, 1, 2));
        assert_eq!(region_of(&ReadBox::default(), &Picture::default()).tuning, Tuning::default());
        assert_eq!(levels_from_cut(100), [68, 132]);
        assert_eq!(levels_from_cut(10), [0, 42]);
        assert_eq!(levels_from_cut(250), [218, 255]);
        assert_eq!(middle_cut(&[Some(90), None, Some(120), Some(100)]), Some(100));
        assert_eq!(middle_cut(&[None]), None);
    }
}
