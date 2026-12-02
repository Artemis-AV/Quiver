//! Overlay Studio's streaming: MPEG-TS for SRT, FLV for RTMP, a silent audio
//! track, an SRT listener and an RTMP server that players pull from.

pub mod aac;
pub mod amf0;
pub mod flv;
pub mod h264;
pub mod rtmp;
pub mod srt;
pub mod ts;

pub use h264::{AvcConfig, VideoFrame};
