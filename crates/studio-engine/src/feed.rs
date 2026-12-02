//! A running feed: one thread drawing its frames at its frame rate and
//! handing them to its outputs (NDI, SRT, RTMP, a display, previews).
//!
//! Frames are drawn only when something changed; outputs keep getting the
//! last frame. SRT and RTMP encode only while someone is watching.

use crate::clock;
use crate::platform::{DisplayOut, EncodedSink, Encoder, Platform, WebLayer};
use crate::preview::PreviewHub;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use studio_core::settings::{Feed, LayerKind};
use studio_core::{Display, Scoreboard};
use studio_mac::ndi;
use studio_render::frame::{preview_jpeg, to_bgra_key, to_bgra_over, to_bgra_straight, PreviewBackdrop};
use studio_render::{Compositor, Rgb};
use studio_stream::rtmp::RtmpServer;
use studio_stream::srt::server::{Event, SrtServer};
use studio_stream::ts::TsMuxer;

/// How one output is doing, for the app's status lights.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputStatus {
    pub ok: bool,
    pub detail: String,
    /// Receivers, players or viewers connected.
    pub watching: usize,
}

impl OutputStatus {
    fn ok(detail: impl Into<String>, watching: usize) -> Option<OutputStatus> {
        Some(OutputStatus { ok: true, detail: detail.into(), watching })
    }
    fn failed(detail: impl Into<String>) -> Option<OutputStatus> {
        Some(OutputStatus { ok: false, detail: detail.into(), watching: 0 })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerStatus {
    pub id: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedStatus {
    pub running: bool,
    pub fps: f32,
    /// Where each frame's time went, on average over the last second.
    pub timing: String,
    pub ndi: Option<OutputStatus>,
    pub srt: Option<OutputStatus>,
    pub rtmp: Option<OutputStatus>,
    pub display: Option<OutputStatus>,
    pub layers: Vec<LayerStatus>,
}

#[derive(Default)]
pub struct FeedShared {
    stop: AtomicBool,
    pub status: Mutex<FeedStatus>,
    visible: Mutex<HashMap<String, bool>>,
    reload_logos: AtomicBool,
    keyframe: AtomicBool,
}

/// What a feed's thread needs from the rest of the app.
#[derive(Clone)]
pub struct FeedEnv {
    pub platform: Arc<dyn Platform>,
    pub scoreboard: Arc<Mutex<Scoreboard>>,
    pub previews: Arc<PreviewHub>,
    pub rtmp: Option<Arc<RtmpServer>>,
    pub logos: PathBuf,
    pub ndi_lib: String,
}

pub struct FeedHandle {
    pub cfg: Feed,
    pub shared: Arc<FeedShared>,
    thread: Option<JoinHandle<()>>,
}

impl FeedHandle {
    pub fn start(cfg: Feed, env: FeedEnv) -> FeedHandle {
        let shared = Arc::new(FeedShared::default());
        {
            let mut vis = shared.visible.lock().unwrap();
            for l in &cfg.layers {
                vis.insert(l.id.clone(), l.visible);
            }
        }
        let (c, s) = (cfg.clone(), shared.clone());
        let thread = std::thread::Builder::new()
            .name(format!("feed {}", cfg.name))
            .spawn(move || run(c, env, s))
            .expect("feed thread");
        FeedHandle { cfg, shared, thread: Some(thread) }
    }

    /// The same running feed, now known by its new settings (when the change
    /// didn't need a restart).
    pub fn with_cfg(mut self, cfg: Feed) -> FeedHandle {
        self.cfg = cfg;
        self
    }

    pub fn status(&self) -> FeedStatus {
        self.shared.status.lock().unwrap().clone()
    }

    /// Show or hide a web overlay without restarting the feed.
    pub fn set_visible(&self, layer: &str, visible: bool) {
        self.shared.visible.lock().unwrap().insert(layer.to_string(), visible);
    }

    pub fn reload_logos(&self) {
        self.shared.reload_logos.store(true, Ordering::SeqCst);
    }

    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for FeedHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Does changing a feed from `a` to `b` need a restart? Showing or hiding a
/// web overlay doesn't.
pub fn needs_restart(a: &Feed, b: &Feed) -> bool {
    let strip = |f: &Feed| {
        let mut f = f.clone();
        for l in &mut f.layers {
            l.visible = true;
        }
        f
    };
    strip(a) != strip(b)
}

struct Web {
    id: String,
    layer: Option<Arc<dyn WebLayer>>,
    error: String,
    serial: u64,
}

fn run(cfg: Feed, env: FeedEnv, shared: Arc<FeedShared>) {
    clock::realtime_thread();
    let (w, h) = (cfg.width, cfg.height);
    let (wu, hu) = (w as usize, h as usize);
    let stride = wu * 4;
    let (rate_n, rate_d) = cfg.frame_rate();
    let fps = rate_n as f64 / rate_d as f64;
    let period = Duration::from_secs_f64(rate_d as f64 / rate_n as f64);
    let period_us = 1_000_000.0 * rate_d as f64 / rate_n as f64;
    let bg = Rgb::hex(&cfg.background).unwrap_or(Rgb::BLACK);

    let mut comp = Compositor::new(w, h);
    let list: Vec<(String, bool)> = cfg.layers.iter().map(|l| (l.id.clone(), l.kind == LayerKind::Web)).collect();
    comp.set_layers(&list, Some(env.logos.clone()));
    let mut webs: Vec<Web> = Vec::new();
    for l in cfg.layers.iter().filter(|l| l.kind == LayerKind::Web) {
        match env.platform.web_layer(&l.url, w, h, fps) {
            Ok(layer) => webs.push(Web { id: l.id.clone(), layer: Some(layer), error: String::new(), serial: 0 }),
            Err(e) => webs.push(Web { id: l.id.clone(), layer: None, error: e, serial: 0 }),
        }
    }
    let mut shown: HashMap<String, bool> = HashMap::new();

    // Outputs.
    let ndi_name = cfg.name.clone();
    let mut ndi_out = None;
    let mut ndi_status = None;
    if cfg.ndi {
        let lib = (!env.ndi_lib.is_empty()).then(|| PathBuf::from(&env.ndi_lib));
        match ndi::load(lib.as_deref()).and_then(|n| ndi::Sender::new(n, &ndi_name, &cfg.ndi_groups)) {
            Ok(s) => ndi_out = Some(s),
            Err(e) => ndi_status = OutputStatus::failed(e),
        }
    }
    let mut srt: Option<Arc<SrtServer>> = None;
    let mut srt_status = None;
    if cfg.srt {
        match SrtServer::bind(cfg.srt_port, cfg.srt_latency, &cfg.srt_passphrase) {
            Ok(s) => {
                let sh = shared.clone();
                s.on_event(move |e| {
                    if let Event::Connected { .. } = e {
                        sh.keyframe.store(true, Ordering::SeqCst);
                    }
                });
                srt = Some(Arc::new(s));
            }
            Err(e) => srt_status = OutputStatus::failed(format!("Port {} is busy ({e}). Pick another port.", cfg.srt_port)),
        }
    }
    let rtmp = if cfg.rtmp { env.rtmp.clone() } else { None };
    if let Some(r) = &rtmp {
        r.register(&cfg.rtmp_key, w, h, fps);
    }
    let mut display: Option<Box<dyn DisplayOut>> = None;
    let mut display_status = None;
    if cfg.display {
        match env.platform.display(&cfg.display_screen, &cfg.key_screen, w, h) {
            Ok(d) => display = Some(d),
            Err(e) => display_status = OutputStatus::failed(e),
        }
    }
    let muxer = Arc::new(Mutex::new(TsMuxer::new(true)));
    let mut encoder: Option<Box<dyn Encoder>> = None;
    let mut encoder_error: Option<String> = None;
    let mut no_viewers_since = Instant::now();

    let mut over = vec![0u8; stride * hu];
    let mut key: Vec<u8> = if cfg.display && !cfg.key_screen.is_empty() { vec![0u8; stride * hu] } else { Vec::new() };
    let mut serial = 0u64;
    let mut over_serial = u64::MAX;
    let mut shown_serial = u64::MAX;
    let mut preview_serial = u64::MAX;
    let mut last_preview = Instant::now() - Duration::from_secs(1);
    let mut last_display: Option<Display> = None;
    let mut ndi_receivers = 0usize;
    let mut ndi_serials = [u64::MAX; 2];
    let mut ndi_checked = Instant::now() - Duration::from_secs(1);
    let mut status_at = Instant::now();
    let mut frames_this_second = 0u32;
    // draw, NDI, encode, display and preview, everything else, asleep, overslept
    let mut spent = [Duration::ZERO; 7];
    let mut n: u64 = 0;
    let mut frame_no: u64 = 0;
    let mut start = Instant::now();
    let mut first = true;
    let mut was_animating = false;

    shared.status.lock().unwrap().running = true;
    while !shared.stop.load(Ordering::SeqCst) {
        let top = Instant::now();
        let now_s = clock::now_s();
        let now_ms = clock::now_ms();
        let mut changed = first;
        first = false;

        // What the scorebug shows.
        let d = env.scoreboard.lock().unwrap().display(now_ms);
        if last_display.as_ref() != Some(&d) {
            comp.set_display(&d, now_s);
            last_display = Some(d);
            changed = true;
        }
        if shared.reload_logos.swap(false, Ordering::SeqCst) {
            comp.reload_logos();
            changed = true;
        }
        // Web overlays: new frames, shown or hidden.
        let vis = shared.visible.lock().unwrap().clone();
        for web in &mut webs {
            let want = vis.get(&web.id).copied().unwrap_or(true);
            if shown.get(&web.id) != Some(&want) {
                comp.set_web_visible(&web.id, want, now_s);
                shown.insert(web.id.clone(), want);
                changed = true;
            }
            if let Some((s, frame)) = web.layer.as_ref().and_then(|l| l.latest()) {
                if s != web.serial {
                    web.serial = s;
                    comp.set_web_frame(&web.id, frame);
                    changed = true;
                }
            }
        }
        let t0 = Instant::now();
        // Draw while anything moves, and once more after it stops, so the
        // last frame shows where animations ended (not a step before).
        let animating = comp.animating(now_s);
        if changed || animating || was_animating {
            comp.compose(now_s);
            serial += 1;
        }
        was_animating = animating;
        let t_compose = t0.elapsed();
        let px = comp.canvas().data();
        let mut make_over = |over: &mut Vec<u8>| {
            if over_serial != serial {
                to_bgra_over(px, over, wu, hu, stride, bg);
                over_serial = serial;
            }
        };

        // NDI: straight alpha, or over the background.
        let t1 = Instant::now();
        if let Some(s) = ndi_out.as_mut() {
            if ndi_checked.elapsed() >= Duration::from_millis(500) {
                ndi_receivers = s.connections();
                ndi_checked = Instant::now();
            }
            if ndi_receivers > 0 {
                // Each of the two buffers is redrawn only when the frame changed.
                let i = s.next_index();
                if ndi_serials[i] != serial {
                    if cfg.ndi_background {
                        make_over(&mut over);
                        s.buffer(stride * hu).copy_from_slice(&over);
                    } else {
                        to_bgra_straight(px, s.buffer(stride * hu), wu, hu, stride);
                    }
                    ndi_serials[i] = serial;
                }
                s.send(w, h, stride, !cfg.ndi_background, (rate_n as i32, rate_d as i32));
            }
        }

        let t_ndi = t1.elapsed();
        let t2 = Instant::now();

        // SRT and RTMP share one encoder, running only while someone watches.
        let srt_receivers = srt.as_ref().map(|s| s.receivers()).unwrap_or(0);
        let rtmp_players = rtmp.as_ref().map(|r| r.players(&cfg.rtmp_key)).unwrap_or(0);
        if srt_receivers + rtmp_players > 0 {
            no_viewers_since = Instant::now();
            if encoder.is_none() {
                let (m, sv, rv, k) = (muxer.clone(), srt.clone(), rtmp.clone(), cfg.rtmp_key.clone());
                let sink: EncodedSink = Box::new(move |avc, frame| {
                    if let Some(s) = &sv {
                        if s.receivers() > 0 {
                            let mut ts = Vec::with_capacity(frame.avcc.len() + 2048);
                            m.lock().unwrap().write(avc, frame, &mut ts);
                            s.send_ts(&ts);
                        }
                    }
                    if let Some(r) = &rv {
                        r.push(&k, avc, frame);
                    }
                });
                match env.platform.encoder(w, h, fps, cfg.bitrate_kbps(), sink) {
                    Ok(e) => {
                        encoder = Some(e);
                        encoder_error = None;
                        shared.keyframe.store(true, Ordering::SeqCst);
                    }
                    Err(e) => encoder_error = Some(e),
                }
            }
            if let Some(e) = encoder.as_mut() {
                make_over(&mut over);
                let keyframe = shared.keyframe.swap(false, Ordering::SeqCst);
                let pts = (frame_no as f64 * period_us) as u64;
                let mut fill = |buf: &mut [u8], dst_stride: usize| {
                    for y in 0..hu {
                        buf[y * dst_stride..y * dst_stride + stride].copy_from_slice(&over[y * stride..(y + 1) * stride]);
                    }
                };
                if let Err(err) = e.encode(pts, keyframe, &mut fill) {
                    log::warn!("feed {}: {err}", cfg.name);
                    encoder = None;
                    encoder_error = Some(err);
                }
            }
        } else if encoder.is_some() && no_viewers_since.elapsed() > Duration::from_secs(10) {
            encoder = None; // nobody's watching: save the power
        }

        let t_encode = t2.elapsed();
        let t3 = Instant::now();

        // A display shows the frame until the next one changes it.
        if let Some(dp) = display.as_mut() {
            if shown_serial != serial {
                make_over(&mut over);
                if !key.is_empty() {
                    to_bgra_key(px, &mut key, wu, hu, stride);
                }
                dp.show(&over, (!key.is_empty()).then_some(&key[..]), stride);
                shown_serial = serial;
            }
        }

        // Previews for the app and phones, ten a second at most.
        if preview_serial != serial && last_preview.elapsed() >= Duration::from_millis(100) && env.previews.wanted(&cfg.id) {
            let jpeg = preview_jpeg(px, w, h, 640, 70, PreviewBackdrop::Checkerboard);
            env.previews.publish(&cfg.id, jpeg);
            preview_serial = serial;
            last_preview = Instant::now();
        }

        let t_rest = t3.elapsed();
        spent[0] += t_compose;
        spent[1] += t_ndi;
        spent[2] += t_encode;
        spent[3] += t_rest;
        spent[4] += top.elapsed().saturating_sub(t_compose + t_ndi + t_encode + t_rest);
        frames_this_second += 1;
        if status_at.elapsed() >= Duration::from_secs(1) {
            let secs = status_at.elapsed().as_secs_f32();
            let mut st = shared.status.lock().unwrap();
            st.fps = frames_this_second as f32 / secs;
            let ms = |d: Duration| d.as_secs_f64() * 1000.0 / frames_this_second.max(1) as f64;
            st.timing = format!(
                "draw {:.1} ms, NDI {:.1} ms, encode {:.1} ms, display and preview {:.1} ms, other {:.1} ms, idle {:.1} ms ({:.1} ms late)",
                ms(spent[0]),
                ms(spent[1]),
                ms(spent[2]),
                ms(spent[3]),
                ms(spent[4]),
                ms(spent[5]),
                ms(spent[6])
            );
            spent = [Duration::ZERO; 7];
            frames_this_second = 0;
            status_at = Instant::now();
            st.ndi = if !cfg.ndi {
                None
            } else if ndi_out.is_some() {
                OutputStatus::ok(format!("\"{ndi_name}\""), ndi_receivers)
            } else {
                ndi_status.clone()
            };
            st.srt = if !cfg.srt {
                None
            } else if let Some(s) = &srt {
                let kbps = s.stats().kbps;
                match &encoder_error {
                    Some(e) => OutputStatus::failed(e.clone()),
                    None => OutputStatus::ok(format!("port {}{}", s.port(), if kbps > 0 { format!(", {kbps} kbps") } else { String::new() }), srt_receivers),
                }
            } else {
                srt_status.clone()
            };
            st.rtmp = if !cfg.rtmp {
                None
            } else if let Some(r) = &rtmp {
                match &encoder_error {
                    Some(e) => OutputStatus::failed(e.clone()),
                    None => OutputStatus::ok(format!("live/{}", cfg.rtmp_key), r.players(&cfg.rtmp_key)),
                }
            } else {
                OutputStatus::failed("The RTMP server isn't running.")
            };
            st.display = if !cfg.display {
                None
            } else if display.is_some() {
                OutputStatus::ok("showing", 1)
            } else {
                display_status.clone()
            };
            st.layers = webs
                .iter()
                .map(|wb| LayerStatus {
                    id: wb.id.clone(),
                    status: wb.layer.as_ref().map(|l| l.status()).unwrap_or_else(|| wb.error.clone()),
                })
                .collect();
        }

        // Keep time: frame n is due n periods after the start.
        frame_no += 1;
        n += 1;
        let due = start + period.mul_f64(n as f64);
        let now = Instant::now();
        if now > due + period * 3 {
            // Fell well behind (the Mac was asleep, or very busy): carry on from now.
            start = now;
            n = 0;
        } else if due > now {
            std::thread::sleep(due - now);
            let woke = Instant::now();
            spent[5] += woke - now;
            spent[6] += woke.saturating_duration_since(due);
        }
    }

    // Stop the outputs; the encoder first, as it feeds the others.
    drop(encoder);
    if let Some(r) = &rtmp {
        r.unregister(&cfg.rtmp_key);
    }
    drop(srt);
    drop(ndi_out);
    drop(display);
    drop(webs);
    env.previews.clear(&cfg.id);
    *shared.status.lock().unwrap() = FeedStatus::default();
}
