//! Overlay Studio's graphics: the scorebug, drawn natively, stacked with web
//! overlays into each feed's frames, and converted for each kind of output.

pub mod blur;
pub mod color;
pub mod compose;
pub mod ease;
pub mod frame;
pub mod scorebug;
pub mod text;

pub use color::Rgb;
pub use compose::{Compositor, WebFrame};
pub use scorebug::Scorebug;
