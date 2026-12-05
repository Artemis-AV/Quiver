//! The engine's view of Windows: web overlays and the show's graphics drawn
//! by WebView2, Windows' H.264 encoder, displays as video outputs, cameras,
//! capture cards and video files for the reader, and Windows' text
//! recognition.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use studio_engine::platform::{Device, DisplayOut, EncodedSink, Encoder, FrameSource, OwnedFrame, Platform, Screen, WebLayer};
use studio_render::WebFrame;
use studio_win::{capture, display, mf, ocr, system, web};

#[derive(Default)]
pub struct WinPlatform;

struct MfEncoder(mf::Encoder);

impl Encoder for MfEncoder {
    fn encode(&mut self, pts_us: u64, keyframe: bool, fill: &mut dyn FnMut(&mut [u8], usize)) -> Result<(), String> {
        self.0.encode(pts_us, keyframe, fill)
    }
}

struct Display(display::DisplayOutput);

impl DisplayOut for Display {
    fn show(&mut self, fill: &[u8], key: Option<&[u8]>, stride: usize) {
        self.0.show(fill, key, stride)
    }
}

struct Web(web::WebLayer);

impl WebLayer for Web {
    fn latest(&self) -> Option<(u64, Arc<WebFrame>)> {
        self.0.latest()
    }
    fn status(&self) -> String {
        self.0.status()
    }
}

fn owned(f: capture::Bgra) -> OwnedFrame {
    OwnedFrame { width: f.width, height: f.height, stride: f.stride, data: f.data }
}

struct Camera(capture::Camera);

impl FrameSource for Camera {
    fn next(&mut self, timeout: Duration) -> Option<OwnedFrame> {
        self.0.next(timeout).map(owned)
    }
}

struct File(capture::VideoFile);

impl FrameSource for File {
    fn next(&mut self, timeout: Duration) -> Option<OwnedFrame> {
        self.0.next(timeout).map(owned)
    }
}

impl Platform for WinPlatform {
    fn encoder(&self, width: u32, height: u32, fps: f64, kbps: u32, sink: EncodedSink) -> Result<Box<dyn Encoder>, String> {
        Ok(Box::new(MfEncoder(mf::Encoder::new(width, height, fps, kbps, sink)?)))
    }

    fn screens(&self) -> Vec<Screen> {
        display::screens()
            .into_iter()
            .map(|s| Screen { id: s.id, name: s.name, width: s.width, height: s.height, main: s.main })
            .collect()
    }

    fn display(&self, screen: &str, key_screen: &str, width: u32, height: u32) -> Result<Box<dyn DisplayOut>, String> {
        Ok(Box::new(Display(display::DisplayOutput::open(screen, key_screen, width, height)?)))
    }

    fn web_layer(&self, url: &str, width: u32, height: u32, fps: f64) -> Result<Arc<dyn WebLayer>, String> {
        Ok(Arc::new(Web(web::WebLayer::open(url, width, height, fps)?)))
    }

    fn cameras(&self) -> Vec<Device> {
        capture::cameras().into_iter().map(|(id, name)| Device { id, name }).collect()
    }

    fn camera(&self, id: &str) -> Result<Box<dyn FrameSource>, String> {
        if id.is_empty() {
            return Err("Pick a camera or capture card.".into());
        }
        Ok(Box::new(Camera(capture::Camera::open(id)?)))
    }

    fn video_file(&self, path: &Path) -> Result<Box<dyn FrameSource>, String> {
        Ok(Box::new(File(capture::VideoFile::open(path)?)))
    }

    fn keep_running(&self, on: bool) {
        system::keep_running(on)
    }

    fn recognize_text(&self, frame: &OwnedFrame, region: (f32, f32, f32, f32)) -> Option<String> {
        ocr::recognize(&frame.data, frame.width, frame.height, frame.stride, region)
    }
}

/// The platform the app runs the engine on.
pub fn new_platform() -> Arc<dyn Platform> {
    Arc::new(WinPlatform)
}

/// A panic on the main thread is shown in a message box (and logged).
pub const PANIC_HOOK: Option<fn(&str, bool)> = Some(studio_win::crash::on_panic);

/// The fonts installed on this PC (or, if Windows can't list them, the ones
/// Windows 11 comes with), for the designer's font menu.
pub fn font_families() -> Vec<String> {
    let installed = system::font_families();
    if !installed.is_empty() {
        return installed;
    }
    [
        "Arial", "Arial Black", "Bahnschrift", "Calibri", "Cambria", "Candara", "Cascadia Code", "Consolas", "Constantia", "Corbel",
        "Franklin Gothic Medium", "Gabriola", "Georgia", "Impact", "Segoe UI", "Segoe UI Black", "Segoe UI Semibold", "Sitka Text",
        "Tahoma", "Trebuchet MS", "Verdana",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}
