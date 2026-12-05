//! The engine's view of Windows: web overlays and the show's graphics drawn
//! by WebView2, and (as each lands) the H.264 encoder, displays, cameras,
//! video files and text recognition.

use std::sync::Arc;
use studio_engine::platform::{DisplayOut, EncodedSink, Encoder, Platform, WebLayer};
use studio_render::WebFrame;
use studio_win::web;

const NOT_YET: &str = "Not in the Windows test build yet.";

#[derive(Default)]
pub struct WinPlatform;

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
    fn encoder(&self, _width: u32, _height: u32, _fps: f64, _kbps: u32, _sink: EncodedSink) -> Result<Box<dyn Encoder>, String> {
        Err(NOT_YET.into())
    }

    fn display(&self, _screen: &str, _key_screen: &str, _width: u32, _height: u32) -> Result<Box<dyn DisplayOut>, String> {
        Err(NOT_YET.into())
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
