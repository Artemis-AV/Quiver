//! H.264 with the Mac's hardware encoder (VideoToolbox).

use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{kCMSampleAttachmentKey_NotSync, kCMVideoCodecType_H264, CMSampleBuffer, CMTime, CMVideoFormatDescriptionGetH264ParameterSetAtIndex};
use objc2_core_video::{
    kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
    kCVPixelFormatType_32BGRA, CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferPool, CVPixelBufferUnlockBaseAddress,
};
use objc2_video_toolbox::{
    kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_AverageBitRate, kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_RealTime, kVTEncodeFrameOptionKey_ForceKeyFrame, kVTProfileLevel_H264_High_AutoLevel,
    kVTVideoEncoderSpecification_EnableLowLatencyRateControl, VTCompressionSession, VTEncodeInfoFlags, VTSessionSetProperty,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use studio_stream::{AvcConfig, VideoFrame};

/// Where encoded frames go. Called on the encoder's own thread.
pub type Sink = Box<dyn Fn(&AvcConfig, &VideoFrame) + Send + Sync>;

struct Callback {
    sink: Sink,
    cfg: std::sync::Mutex<AvcConfig>,
}

pub struct Encoder {
    session: CFRetained<VTCompressionSession>,
    pool: CFRetained<CVPixelBufferPool>,
    callback: *mut Callback,
    pub width: u32,
    pub height: u32,
}

unsafe impl Send for Encoder {}

fn num_i32(v: i32) -> CFRetained<CFNumber> {
    CFNumber::new_i32(v)
}

fn set(session: &VTCompressionSession, key: &CFString, value: &CFType) -> Result<(), String> {
    let status = unsafe { VTSessionSetProperty(session.as_ref(), key, Some(value)) };
    if status != 0 {
        return Err(format!("setting {key} failed ({status})"));
    }
    Ok(())
}

impl Encoder {
    pub fn new(width: u32, height: u32, fps: f64, kbps: u32, sink: Sink) -> Result<Encoder, String> {
        let callback = Box::into_raw(Box::new(Callback { sink, cfg: std::sync::Mutex::new(AvcConfig::default()) }));
        unsafe {
            let spec = CFDictionary::<CFString, CFType>::from_slices(
                &[kVTVideoEncoderSpecification_EnableLowLatencyRateControl],
                &[CFBoolean::new(true).as_ref()],
            );
            let (w, h, fmt) = (num_i32(width as i32), num_i32(height as i32), num_i32(kCVPixelFormatType_32BGRA as i32));
            let iosurface = CFDictionary::<CFString, CFType>::empty();
            let attrs = CFDictionary::<CFString, CFType>::from_slices(
                &[kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey],
                &[fmt.as_ref(), w.as_ref(), h.as_ref(), iosurface.as_ref()],
            );
            let mut out: *mut VTCompressionSession = std::ptr::null_mut();
            let status = VTCompressionSession::create(
                None,
                width as i32,
                height as i32,
                kCMVideoCodecType_H264,
                Some(spec.as_opaque()),
                Some(attrs.as_opaque()),
                None,
                Some(on_encoded),
                callback as *mut c_void,
                NonNull::from(&mut out),
            );
            let Some(session) = NonNull::new(out).filter(|_| status == 0) else {
                drop(Box::from_raw(callback));
                return Err(format!("the hardware H.264 encoder didn't start ({status})"));
            };
            let session = CFRetained::from_raw(session);
            let gop = (fps * 2.0).round().max(1.0) as i32;
            let settings: [(&CFString, CFRetained<CFType>); 7] = [
                (kVTCompressionPropertyKey_RealTime, CFRetained::retain(NonNull::from(CFBoolean::new(true).as_ref()))),
                (kVTCompressionPropertyKey_AllowFrameReordering, CFRetained::retain(NonNull::from(CFBoolean::new(false).as_ref()))),
                (kVTCompressionPropertyKey_ProfileLevel, CFRetained::retain(NonNull::from(kVTProfileLevel_H264_High_AutoLevel.as_ref()))),
                (kVTCompressionPropertyKey_MaxKeyFrameInterval, CFRetained::retain(NonNull::from(num_i32(gop).as_ref()))),
                (kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, CFRetained::retain(NonNull::from(CFNumber::new_f64(2.0).as_ref()))),
                (kVTCompressionPropertyKey_AverageBitRate, CFRetained::retain(NonNull::from(num_i32(kbps as i32 * 1000).as_ref()))),
                (kVTCompressionPropertyKey_ExpectedFrameRate, CFRetained::retain(NonNull::from(CFNumber::new_f64(fps).as_ref()))),
            ];
            for (k, v) in &settings {
                if let Err(e) = set(&session, k, v) {
                    log::warn!("encoder: {e}");
                }
            }
            let Some(pool) = session.pixel_buffer_pool() else {
                session.invalidate();
                drop(Box::from_raw(callback));
                return Err("the encoder has no frame buffers".into());
            };
            Ok(Encoder { session, pool, callback, width, height })
        }
    }

    /// Encode one frame: `draw` fills the BGRA buffer (bytes, stride).
    pub fn encode(&mut self, pts_us: u64, keyframe: bool, draw: impl FnOnce(&mut [u8], usize)) -> Result<(), String> {
        unsafe {
            let mut pb: *mut CVPixelBuffer = std::ptr::null_mut();
            let status = CVPixelBufferPool::create_pixel_buffer(None, &self.pool, NonNull::from(&mut pb));
            let Some(pb) = NonNull::new(pb).filter(|_| status == 0) else {
                return Err(format!("no frame buffer ({status})"));
            };
            let pb = CFRetained::from_raw(pb);
            CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(0));
            let base = CVPixelBufferGetBaseAddress(&pb) as *mut u8;
            let stride = CVPixelBufferGetBytesPerRow(&pb);
            if !base.is_null() {
                draw(std::slice::from_raw_parts_mut(base, stride * self.height as usize), stride);
            }
            CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags(0));
            let props = keyframe.then(|| {
                CFDictionary::<CFString, CFType>::from_slices(&[kVTEncodeFrameOptionKey_ForceKeyFrame], &[CFBoolean::new(true).as_ref()])
            });
            let pts = CMTime::new(pts_us as i64, 1_000_000);
            let status = self.session.encode_frame(
                &pb,
                pts,
                CMTime::new(0, 0),
                props.as_deref().map(|p| p.as_opaque()),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if status != 0 {
                return Err(format!("encoding failed ({status})"));
            }
        }
        Ok(())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.session.complete_frames(CMTime::new(0, 0));
            self.session.invalidate();
            drop(Box::from_raw(self.callback));
        }
    }
}

unsafe extern "C-unwind" fn on_encoded(refcon: *mut c_void, _frame: *mut c_void, status: i32, flags: VTEncodeInfoFlags, sample: *mut CMSampleBuffer) {
    if refcon.is_null() || sample.is_null() || status != 0 || flags.0 & VTEncodeInfoFlags::FrameDropped.0 != 0 {
        return;
    }
    let cb = &*(refcon as *const Callback);
    let sample = &*sample;
    // Keyframes have no "not sync" attachment.
    let mut keyframe = true;
    if let Some(list) = sample.sample_attachments_array(false) {
        if list.count() > 0 {
            let first = list.value_at_index(0) as *const CFDictionary;
            if !first.is_null() {
                let d = &*(first as *const CFDictionary<CFString, CFType>);
                if let Some(v) = d.get(kCMSampleAttachmentKey_NotSync) {
                    keyframe = !v.downcast_ref::<CFBoolean>().map(|b| b.as_bool()).unwrap_or(true);
                }
            }
        }
    }
    let mut cfg = cb.cfg.lock().unwrap();
    if let Some(desc) = sample.format_description() {
        let mut sets: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
        for (i, out) in sets.iter_mut().enumerate() {
            let (mut ptr, mut size, mut count, mut header) = (std::ptr::null(), 0usize, 0usize, 0i32);
            let st = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(&desc, i, &mut ptr, &mut size, &mut count, &mut header);
            if st == 0 && !ptr.is_null() {
                *out = std::slice::from_raw_parts(ptr, size).to_vec();
            }
        }
        let [sps, pps] = sets;
        if !sps.is_empty() && !pps.is_empty() && (cfg.sps != sps || cfg.pps != pps) {
            *cfg = AvcConfig { sps, pps };
        }
    }
    let Some(block) = sample.data_buffer() else { return };
    let len = block.data_length();
    let mut avcc = vec![0u8; len];
    if len == 0 || block.copy_data_bytes(0, len, NonNull::new_unchecked(avcc.as_mut_ptr() as *mut c_void)) != 0 {
        return;
    }
    let pts = sample.presentation_time_stamp();
    let pts_us = if pts.timescale > 0 { (pts.value as i128 * 1_000_000 / pts.timescale as i128).max(0) as u64 } else { 0 };
    let frame = VideoFrame { avcc, keyframe, pts_us };
    (cb.sink)(&cfg, &frame);
}
