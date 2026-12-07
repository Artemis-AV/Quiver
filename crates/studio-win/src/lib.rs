//! Overlay Studio's Windows layer: what the Mac does with its own frameworks,
//! done with Windows': web overlays through WebView2, H.264 through Media
//! Foundation, displays as outputs, cameras and video files, text
//! recognition, keeping the PC awake, fonts, and opening at sign-in.
//! (NDI is shared with the Mac, in studio-mac.)

pub mod nv12;
pub mod textprep;

#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod com;
#[cfg(windows)]
pub mod crash;
#[cfg(windows)]
pub mod display;
#[cfg(windows)]
pub mod mf;
#[cfg(windows)]
pub mod ocr;
#[cfg(windows)]
pub mod system;
#[cfg(windows)]
pub mod web;
