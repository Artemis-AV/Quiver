//! FLV tag bodies for RTMP: H.264 video, the silent AAC track, and onMetaData.

use crate::aac;
use crate::amf0::{self, Value};
use crate::h264::{AvcConfig, VideoFrame};

pub const AUDIO: u8 = 8;
pub const VIDEO: u8 = 9;
pub const DATA: u8 = 18;

/// The AVC sequence header (SPS and PPS).
pub fn avc_header(cfg: &AvcConfig) -> Vec<u8> {
    let mut b = vec![0x17, 0x00, 0, 0, 0];
    b.extend_from_slice(&cfg.record());
    b
}

pub fn avc_frame(frame: &VideoFrame) -> Vec<u8> {
    let mut b = Vec::with_capacity(5 + frame.avcc.len());
    b.push(if frame.keyframe { 0x17 } else { 0x27 });
    b.extend_from_slice(&[0x01, 0, 0, 0]); // NALUs, composition time 0 (no B-frames)
    b.extend_from_slice(&frame.avcc);
    b
}

/// AAC, 44 kHz flag (always set for AAC), 16-bit, stereo.
const AAC_FLAGS: u8 = 0xaf;

pub fn aac_header() -> Vec<u8> {
    let mut b = vec![AAC_FLAGS, 0x00];
    b.extend_from_slice(&aac::ASC);
    b
}

pub fn aac_silence() -> Vec<u8> {
    let mut b = vec![AAC_FLAGS, 0x01];
    b.extend_from_slice(&aac::SILENT_FRAME);
    b
}

pub fn metadata(width: u32, height: u32, fps: f64) -> Vec<u8> {
    amf0::encode(&[
        Value::String("onMetaData".into()),
        Value::EcmaArray(vec![
            ("width".into(), Value::Number(width as f64)),
            ("height".into(), Value::Number(height as f64)),
            ("framerate".into(), Value::Number(fps)),
            ("videocodecid".into(), Value::Number(7.0)),
            ("audiocodecid".into(), Value::Number(10.0)),
            ("audiosamplerate".into(), Value::Number(aac::SAMPLE_RATE as f64)),
            ("audiosamplesize".into(), Value::Number(16.0)),
            ("audiochannels".into(), Value::Number(2.0)),
            ("stereo".into(), Value::Bool(true)),
            ("encoder".into(), Value::String("Overlay Studio".into())),
        ]),
    ])
}
