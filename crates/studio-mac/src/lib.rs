//! Overlay Studio's platform layer: NDI (any platform with an NDI runtime),
//! and on the Mac the hardware H.264 encoder, display output, web layers,
//! camera capture and text recognition.

pub mod ndi;
#[cfg(target_os = "macos")]
pub mod vt;
#[cfg(target_os = "macos")]
pub mod display;
#[cfg(target_os = "macos")]
pub mod web;
#[cfg(target_os = "macos")]
pub mod capture;
#[cfg(target_os = "macos")]
pub mod vision;
#[cfg(target_os = "macos")]
pub mod activity;
#[cfg(target_os = "macos")]
pub mod fonts;
