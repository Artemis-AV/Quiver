//! Overlay Studio's platform layer: NDI (any platform with an NDI runtime),
//! and on the Mac the hardware H.264 encoder, display output, web layers,
//! camera capture and text recognition.

pub mod ndi;
#[cfg(target_os = "macos")]
pub mod vt;
