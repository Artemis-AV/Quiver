//! The engine's view of Windows: web overlays and the show's graphics drawn
//! by WebView2, and (as each lands) the H.264 encoder, displays, cameras,
//! video files and text recognition.

use std::sync::Arc;
use studio_engine::platform::{DisplayOut, EncodedSink, Encoder, Platform, Screen, WebLayer};
use studio_render::WebFrame;
use studio_win::{display, mf, web};

const NOT_YET: &str = "Not in the Windows test build yet.";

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
}

/// The platform the app runs the engine on.
pub fn new_platform() -> Arc<dyn Platform> {
    Arc::new(WinPlatform)
}

/// A panic on the main thread is shown in a message box (and logged).
pub const PANIC_HOOK: Option<fn(&str, bool)> = Some(studio_win::crash::on_panic);

/// Fonts that come with Windows 11, for the designer's font menu. Any other
/// installed font can be typed in by name.
pub fn font_families() -> Vec<String> {
    [
        "Arial", "Arial Black", "Bahnschrift", "Calibri", "Cambria", "Candara", "Cascadia Code", "Consolas", "Constantia", "Corbel",
        "Franklin Gothic Medium", "Gabriola", "Georgia", "Impact", "Segoe UI", "Segoe UI Black", "Segoe UI Semibold", "Sitka Text",
        "Tahoma", "Trebuchet MS", "Verdana",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}
