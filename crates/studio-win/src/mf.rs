//! H.264 for SRT and RTMP with Media Foundation's encoder (Windows' own,
//! which every Windows 10 and 11 PC has, apart from N editions without the
//! Media Feature Pack): constant bitrate, no B-frames, low latency, a
//! keyframe every two seconds and whenever a receiver joins.

use crate::nv12;
use std::mem::ManuallyDrop;
use std::sync::OnceLock;
use studio_stream::h264::{annexb_nalus, nal_type, to_avcc};
use studio_stream::{AvcConfig, VideoFrame};
use windows::core::{Interface, GUID};
use windows::Win32::Foundation::VARIANT_BOOL;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_UI4};

/// Where encoded frames go.
pub type Sink = Box<dyn Fn(&AvcConfig, &VideoFrame) + Send + Sync>;

fn err(what: &str, e: windows::core::Error) -> String {
    format!("{what}: {} ({:#010X})", e.message(), e.code().0)
}

/// Media Foundation, started once for the app.
pub(crate) fn started() -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }.map_err(|e| err("Media Foundation didn't start", e))).clone()
}

fn pack(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | lo as u64
}

/// A frame rate as a fraction (29.97 is 30000/1001).
pub fn rate(fps: f64) -> (u32, u32) {
    let whole = fps.round();
    if (fps - whole).abs() < 0.001 {
        (whole.max(1.0) as u32, 1)
    } else {
        ((fps * 1001.0).round() as u32, 1001)
    }
}

fn variant_u32(v: u32) -> VARIANT {
    let mut var = VARIANT::default();
    unsafe {
        (*var.Anonymous.Anonymous).vt = VT_UI4;
        (*var.Anonymous.Anonymous).Anonymous.ulVal = v;
    }
    var
}

fn variant_bool(b: bool) -> VARIANT {
    let mut var = VARIANT::default();
    unsafe {
        (*var.Anonymous.Anonymous).vt = VT_BOOL;
        (*var.Anonymous.Anonymous).Anonymous.boolVal = VARIANT_BOOL(if b { -1 } else { 0 });
    }
    var
}

fn video_type(subtype: &GUID, width: u32, height: u32, (n, d): (u32, u32)) -> windows::core::Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack(n, d))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    }
}

pub struct Encoder {
    mft: IMFTransform,
    codec: Option<ICodecAPI>,
    width: usize,
    height: usize,
    frame_100ns: i64,
    bgra: Vec<u8>,
    nv12: Vec<u8>,
    out_size: u32,
    provides_samples: bool,
    cfg: AvcConfig,
    sink: Sink,
}

// Media Foundation's objects are free-threaded; the encoder is used from
// one thread at a time (the output's).
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new(width: u32, height: u32, fps: f64, kbps: u32, sink: Sink) -> Result<Encoder, String> {
        crate::com::mta();
        started()?;
        if width % 2 != 0 || height % 2 != 0 {
            return Err("H.264 needs an even width and height.".into());
        }
        let r = rate(fps);
        let gop = (fps * 2.0).round().max(1.0) as u32;
        unsafe {
            let mft: IMFTransform = CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| err("Windows' H.264 encoder isn't available (an N edition of Windows needs the Media Feature Pack)", e))?;
            // The encoder wants its output type before its input type.
            let out = video_type(&MFVideoFormat_H264, width, height, r).map_err(|e| err("encoder output", e))?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, kbps.saturating_mul(1000)).map_err(|e| err("bitrate", e))?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32).map_err(|e| err("profile", e))?;
            mft.SetOutputType(0, &out, 0).map_err(|e| err("The encoder didn't take its output format", e))?;
            let input = video_type(&MFVideoFormat_NV12, width, height, r).map_err(|e| err("encoder input", e))?;
            mft.SetInputType(0, &input, 0).map_err(|e| err("The encoder didn't take its input format", e))?;
            let codec = mft.cast::<ICodecAPI>().ok();
            if let Some(c) = &codec {
                // Best effort: an encoder that ignores one still encodes.
                let _ = c.SetValue(&CODECAPI_AVEncCommonRateControlMode, &variant_u32(eAVEncCommonRateControlMode_CBR.0 as u32));
                let _ = c.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &variant_u32(kbps.saturating_mul(1000)));
                let _ = c.SetValue(&CODECAPI_AVEncMPVGOPSize, &variant_u32(gop));
                let _ = c.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &variant_u32(0));
                let _ = c.SetValue(&CODECAPI_AVEncCommonLowLatency, &variant_bool(true));
            }
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(|e| err("The encoder didn't start", e))?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(|e| err("The encoder didn't start", e))?;
            let info = mft.GetOutputStreamInfo(0).map_err(|e| err("encoder output", e))?;
            let provides_samples = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
            log::info!("H.264 encoder: {width}x{height} at {}/{} fps, {kbps} kb/s", r.0, r.1);
            Ok(Encoder {
                mft,
                codec,
                width: width as usize,
                height: height as usize,
                frame_100ns: (10_000_000f64 * r.1 as f64 / r.0 as f64).round() as i64,
                bgra: Vec::new(),
                nv12: Vec::new(),
                out_size: info.cbSize.max((width * height) as u32),
                provides_samples,
                cfg: AvcConfig::default(),
                sink,
            })
        }
    }

    /// Encode one frame; `fill` draws it as BGRA into (buffer, stride).
    pub fn encode(&mut self, pts_us: u64, keyframe: bool, fill: &mut dyn FnMut(&mut [u8], usize)) -> Result<(), String> {
        let stride = self.width * 4;
        self.bgra.resize(stride * self.height, 0);
        fill(&mut self.bgra, stride);
        nv12::from_bgra(&self.bgra, self.width, self.height, stride, &mut self.nv12);
        unsafe {
            let buffer = MFCreateMemoryBuffer(self.nv12.len() as u32).map_err(|e| err("frame buffer", e))?;
            let mut ptr = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None).map_err(|e| err("frame buffer", e))?;
            std::ptr::copy_nonoverlapping(self.nv12.as_ptr(), ptr, self.nv12.len());
            let _ = buffer.Unlock();
            buffer.SetCurrentLength(self.nv12.len() as u32).map_err(|e| err("frame buffer", e))?;
            let sample = MFCreateSample().map_err(|e| err("frame", e))?;
            sample.AddBuffer(&buffer).map_err(|e| err("frame", e))?;
            sample.SetSampleTime(pts_us as i64 * 10).map_err(|e| err("frame", e))?;
            sample.SetSampleDuration(self.frame_100ns).map_err(|e| err("frame", e))?;
            if keyframe {
                if let Some(c) = &self.codec {
                    let _ = c.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &variant_u32(1));
                }
            }
            match self.mft.ProcessInput(0, &sample, 0) {
                Ok(()) => {}
                Err(e) if e.code() == MF_E_NOTACCEPTING => {
                    // It has output waiting: take that, then give it the frame.
                    self.drain()?;
                    self.mft.ProcessInput(0, &sample, 0).map_err(|e| err("encoding failed", e))?;
                }
                Err(e) => return Err(err("encoding failed", e)),
            }
        }
        self.drain()
    }

    /// Take every encoded frame the encoder has ready.
    fn drain(&mut self) -> Result<(), String> {
        loop {
            let mine = if self.provides_samples {
                None
            } else {
                unsafe {
                    let s = MFCreateSample().map_err(|e| err("output", e))?;
                    let b = MFCreateMemoryBuffer(self.out_size).map_err(|e| err("output", e))?;
                    s.AddBuffer(&b).map_err(|e| err("output", e))?;
                    Some(s)
                }
            };
            let mut out = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(mine), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
            let mut status = 0u32;
            let result = unsafe { self.mft.ProcessOutput(0, &mut out, &mut status) };
            let sample = unsafe { ManuallyDrop::take(&mut out[0].pSample) };
            drop(unsafe { ManuallyDrop::take(&mut out[0].pEvents) });
            match result {
                Ok(()) => {
                    if let Some(s) = sample {
                        self.emit(&s)?;
                    }
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => unsafe {
                    // The encoder settled its output format: take it and go on.
                    let t = self.mft.GetOutputAvailableType(0, 0).map_err(|e| err("output format", e))?;
                    self.mft.SetOutputType(0, &t, 0).map_err(|e| err("output format", e))?;
                },
                Err(e) => return Err(err("encoding failed", e)),
            }
        }
    }

    fn emit(&mut self, sample: &IMFSample) -> Result<(), String> {
        let (bytes, time) = unsafe {
            let buffer = sample.ConvertToContiguousBuffer().map_err(|e| err("encoded frame", e))?;
            let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut ptr, None, Some(&mut len)).map_err(|e| err("encoded frame", e))?;
            let bytes = std::slice::from_raw_parts(ptr, len as usize).to_vec();
            let _ = buffer.Unlock();
            (bytes, sample.GetSampleTime().unwrap_or(0))
        };
        let mut keyframe = false;
        let mut keep = Vec::new();
        for n in annexb_nalus(&bytes) {
            match nal_type(n) {
                7 => self.cfg.sps = n.to_vec(),
                8 => self.cfg.pps = n.to_vec(),
                9 | 6 | 12 => {} // delimiters, SEI and filler
                t => {
                    keyframe |= t == 5;
                    keep.push(n);
                }
            }
        }
        if self.cfg.sps.is_empty() || self.cfg.pps.is_empty() {
            self.read_parameter_sets();
        }
        if keep.is_empty() {
            return Ok(());
        }
        let frame = VideoFrame { avcc: to_avcc(&keep), keyframe, pts_us: (time.max(0) / 10) as u64 };
        (self.sink)(&self.cfg, &frame);
        Ok(())
    }

    /// The SPS and PPS from the output format, when the stream didn't carry them.
    fn read_parameter_sets(&mut self) {
        unsafe {
            let Ok(t) = self.mft.GetOutputCurrentType(0) else { return };
            let Ok(n) = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else { return };
            let mut blob = vec![0u8; n as usize];
            if t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut blob, None).is_err() {
                return;
            }
            for nal in annexb_nalus(&blob) {
                match nal_type(nal) {
                    7 => self.cfg.sps = nal.to_vec(),
                    8 => self.cfg.pps = nal.to_vec(),
                    _ => {}
                }
            }
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        }
    }
}
