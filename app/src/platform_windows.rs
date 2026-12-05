//! The engine's view of Windows. For now this is the interface: the show,
//! the designer, the game controls and the preview and program monitors all
//! work, since they draw in the app's own window. Turning graphics into video
//! for NDI, SRT, RTMP and HDMI, cameras and reading a scoreboard come later;
//! until then those say so instead of starting.

use std::sync::Arc;
use studio_engine::platform::{DisplayOut, EncodedSink, Encoder, Platform, WebLayer};

const NOT_YET: &str = "Not in the Windows test build yet: it's the interface only, without outputs.";

#[derive(Default)]
pub struct WinPlatform;

impl Platform for WinPlatform {
    fn encoder(&self, _width: u32, _height: u32, _fps: f64, _kbps: u32, _sink: EncodedSink) -> Result<Box<dyn Encoder>, String> {
        Err(NOT_YET.into())
    }

    fn display(&self, _screen: &str, _key_screen: &str, _width: u32, _height: u32) -> Result<Box<dyn DisplayOut>, String> {
        Err(NOT_YET.into())
    }

    fn web_layer(&self, _url: &str, _width: u32, _height: u32, _fps: f64) -> Result<Arc<dyn WebLayer>, String> {
        Err(NOT_YET.into())
    }
}

/// The platform the app runs the engine on.
pub fn new_platform() -> Arc<dyn Platform> {
    Arc::new(WinPlatform)
}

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
