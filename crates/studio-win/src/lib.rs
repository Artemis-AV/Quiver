//! Overlay Studio's Windows layer: what the Mac does with its own frameworks,
//! done with Windows': web overlays through WebView2, H.264 through Media
//! Foundation, displays as outputs, cameras and video files, text
//! recognition, keeping the PC awake, fonts, and opening at sign-in.
//! (NDI is shared with the Mac, in studio-mac.)

#[cfg(windows)]
pub mod com;
#[cfg(windows)]
pub mod crash;
#[cfg(windows)]
pub mod web;
