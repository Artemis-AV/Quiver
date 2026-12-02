//! What the engine needs from the operating system: an H.264 encoder,
//! display output, web overlays, cameras and video files, and text
//! recognition. The Mac provides all of these (see the app); tests use a
//! software encoder and nothing else.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use studio_render::compose::WebFrame;
use studio_stream::{AvcConfig, VideoFrame};

/// Where encoded frames go. May be called on the encoder's own thread.
pub type EncodedSink = Box<dyn Fn(&AvcConfig, &VideoFrame) + Send + Sync>;

pub trait Encoder: Send {
    /// Encode one frame; `fill` writes it as BGRA into (buffer, stride).
    fn encode(&mut self, pts_us: u64, keyframe: bool, fill: &mut dyn FnMut(&mut [u8], usize)) -> Result<(), String>;
}

/// A display used as a video output (HDMI into a switcher).
pub trait DisplayOut: Send {
    /// Show a frame: BGRA fill, and the key (alpha as grey) if there's a key display.
    fn show(&mut self, fill: &[u8], key: Option<&[u8]>, stride: usize);
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    /// Stable across restarts while the same display is connected.
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// The screen with the menu bar.
    pub main: bool,
}

/// A web overlay rendered off screen.
pub trait WebLayer: Send + Sync {
    /// The newest frame and its number (which goes up when the page changes).
    fn latest(&self) -> Option<(u64, Arc<WebFrame>)>;
    /// Loading, showing, or what went wrong.
    fn status(&self) -> String;
}

/// An owned video frame, BGRA.
pub struct OwnedFrame {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub data: Vec<u8>,
}

/// Video coming in, for the scoreboard reader.
pub trait FrameSource: Send {
    fn next(&mut self, timeout: Duration) -> Option<OwnedFrame>;
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

pub trait Platform: Send + Sync + 'static {
    fn encoder(&self, width: u32, height: u32, fps: f64, kbps: u32, sink: EncodedSink) -> Result<Box<dyn Encoder>, String>;

    fn screens(&self) -> Vec<Screen> {
        Vec::new()
    }

    fn display(&self, _screen: &str, _key_screen: &str, _width: u32, _height: u32) -> Result<Box<dyn DisplayOut>, String> {
        Err("Display output needs the Mac app.".into())
    }

    fn web_layer(&self, _url: &str, _width: u32, _height: u32, _fps: f64) -> Result<Arc<dyn WebLayer>, String> {
        Err("Web overlays need the Mac app.".into())
    }

    fn cameras(&self) -> Vec<Device> {
        Vec::new()
    }

    fn camera(&self, _id: &str) -> Result<Box<dyn FrameSource>, String> {
        Err("Cameras need the Mac app.".into())
    }

    fn video_file(&self, _path: &Path) -> Result<Box<dyn FrameSource>, String> {
        Err("Video files need the Mac app.".into())
    }

    /// Live video is (or isn't) going out: keep the app running at full
    /// speed in the background, and the computer awake.
    fn keep_running(&self, _on: bool) {}

    /// Read printed or dot-matrix text in a region (fractions of the frame).
    fn recognize_text(&self, _frame: &OwnedFrame, _region: (f32, f32, f32, f32)) -> Option<String> {
        None
    }
}
