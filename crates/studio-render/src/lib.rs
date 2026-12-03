//! Overlay Studio's frames: the show's graphics and web overlays (captured
//! pages) stacked into each feed's frames, and converted for each kind of
//! output.

pub mod color;
pub mod compose;
pub mod ease;
pub mod frame;

pub use color::Rgb;
pub use compose::{Compositor, WebFrame};

/// Can this file be shown as a picture (a logo someone picked)?
pub fn is_picture(path: &std::path::Path) -> bool {
    image::ImageReader::open(path).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_dimensions().ok()).map(|(w, h)| w > 0 && h > 0).unwrap_or(false)
}
