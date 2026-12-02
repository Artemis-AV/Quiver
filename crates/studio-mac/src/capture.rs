//! Video coming in for the scoreboard reader: cameras and capture cards
//! (AVFoundation), and video files played on a loop.

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice,
    AVCaptureDeviceInput, AVCaptureOutput, AVCaptureSession, AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate,
    AVMediaTypeVideo, AVURLAsset,
};
use objc2_core_foundation::CFString;
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{NSDictionary, NSNumber, NSObjectProtocol, NSString, NSURL};
use std::path::Path;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A frame, BGRA.
pub struct Bgra {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub data: Vec<u8>,
}

/// Copy a sample buffer's image out (it must be BGRA).
fn copy_frame(sample: &CMSampleBuffer) -> Option<Bgra> {
    unsafe {
        let pb = sample.image_buffer()?;
        CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(1));
        let base = CVPixelBufferGetBaseAddress(&pb) as *const u8;
        let (w, h, stride) = (CVPixelBufferGetWidth(&pb), CVPixelBufferGetHeight(&pb), CVPixelBufferGetBytesPerRow(&pb));
        let frame = (!base.is_null() && w > 0 && h > 0).then(|| Bgra { width: w, height: h, stride, data: std::slice::from_raw_parts(base, stride * h).to_vec() });
        CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags(1));
        frame
    }
}

fn bgra_settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    let key: &NSString = unsafe { &*(kCVPixelBufferPixelFormatTypeKey as *const CFString as *const NSString) };
    let value = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
    NSDictionary::from_slices(&[key], &[&*value as &AnyObject])
}

#[derive(Default)]
struct Slot {
    frame: Mutex<Option<Bgra>>,
    ready: Condvar,
}

impl Slot {
    fn put(&self, f: Bgra) {
        *self.frame.lock().unwrap() = Some(f);
        self.ready.notify_all();
    }

    fn take(&self, timeout: Duration) -> Option<Bgra> {
        let guard = self.frame.lock().unwrap();
        let (mut guard, _) = self.ready.wait_timeout_while(guard, timeout, |f| f.is_none()).unwrap();
        guard.take()
    }
}

struct Ivars {
    slot: Arc<Slot>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OverlayStudioCameraOutput"]
    #[ivars = Ivars]
    struct Receiver;

    unsafe impl NSObjectProtocol for Receiver {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Receiver {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn did_output(&self, _output: &AVCaptureOutput, sample: &CMSampleBuffer, _connection: &AVCaptureConnection) {
            if let Some(f) = copy_frame(sample) {
                self.ivars().slot.put(f);
            }
        }
    }
);

/// Cameras and capture cards: (unique id, name).
pub fn cameras() -> Vec<(String, String)> {
    unsafe {
        let Some(video) = AVMediaTypeVideo else { return Vec::new() };
        #[allow(deprecated)]
        let list = AVCaptureDevice::devicesWithMediaType(video);
        list.iter().map(|d| (d.uniqueID().to_string(), d.localizedName().to_string())).collect()
    }
}

/// Ask for camera access if it hasn't been decided; true when allowed.
fn camera_allowed() -> Result<(), String> {
    let video = unsafe { AVMediaTypeVideo }.ok_or("no video")?;
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) };
    if status == AVAuthorizationStatus::Authorized {
        return Ok(());
    }
    if status == AVAuthorizationStatus::NotDetermined {
        let (tx, rx) = mpsc::channel();
        let block = block2::RcBlock::new(move |ok: Bool| {
            let _ = tx.send(ok.as_bool());
        });
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &block) };
        if rx.recv_timeout(Duration::from_secs(120)).unwrap_or(false) {
            return Ok(());
        }
    }
    Err("Overlay Studio isn't allowed to use cameras. Turn it on in System Settings → Privacy & Security → Camera.".into())
}

pub struct Camera {
    session: Retained<AVCaptureSession>,
    _receiver: Retained<Receiver>,
    _queue: DispatchRetained<DispatchQueue>,
    slot: Arc<Slot>,
}

unsafe impl Send for Camera {}

impl Camera {
    pub fn open(id: &str) -> Result<Camera, String> {
        camera_allowed()?;
        unsafe {
            let device = AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)).ok_or("That camera isn't connected.")?;
            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|e| e.localizedDescription().to_string())?;
            let session = AVCaptureSession::new();
            session.beginConfiguration();
            if !session.canAddInput(&input) {
                return Err("That camera is busy.".into());
            }
            session.addInput(&input);
            let output = AVCaptureVideoDataOutput::new();
            output.setVideoSettings(Some(&bgra_settings()));
            output.setAlwaysDiscardsLateVideoFrames(true);
            let slot = Arc::new(Slot::default());
            let receiver = Receiver::alloc().set_ivars(Ivars { slot: slot.clone() });
            let receiver: Retained<Receiver> = msg_send![super(receiver), init];
            let queue = DispatchQueue::new("overlay-studio.camera", None);
            output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*receiver)), Some(&queue));
            if !session.canAddOutput(&output) {
                return Err("Couldn't read from that camera.".into());
            }
            session.addOutput(&output);
            session.commitConfiguration();
            session.startRunning();
            Ok(Camera { session, _receiver: receiver, _queue: queue, slot })
        }
    }

    pub fn next(&mut self, timeout: Duration) -> Option<Bgra> {
        self.slot.take(timeout)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe { self.session.stopRunning() };
    }
}

/// A video file, played in real time on a loop.
pub struct VideoFile {
    url: Retained<NSURL>,
    reader: Option<(Retained<AVAssetReader>, Retained<AVAssetReaderTrackOutput>)>,
    started: Instant,
    first_pts: Option<f64>,
}

unsafe impl Send for VideoFile {}

impl VideoFile {
    pub fn open(path: &Path) -> Result<VideoFile, String> {
        if !path.is_file() {
            return Err("That video file isn't there.".into());
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        let mut v = VideoFile { url, reader: None, started: Instant::now(), first_pts: None };
        v.restart()?;
        Ok(v)
    }

    fn restart(&mut self) -> Result<(), String> {
        unsafe {
            let asset = AVURLAsset::URLAssetWithURL_options(&self.url, None);
            let video = AVMediaTypeVideo.ok_or("no video")?;
            #[allow(deprecated)]
            let tracks = asset.tracksWithMediaType(video);
            let track = tracks.firstObject().ok_or("That file has no video.")?;
            let reader = AVAssetReader::assetReaderWithAsset_error(&asset).map_err(|e| e.localizedDescription().to_string())?;
            let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(&track, Some(&bgra_settings()));
            output.setAlwaysCopiesSampleData(false);
            reader.addOutput(&output);
            if !reader.startReading() {
                return Err("Couldn't read that video file.".into());
            }
            self.reader = Some((reader, output));
            self.started = Instant::now();
            self.first_pts = None;
        }
        Ok(())
    }

    pub fn next(&mut self, timeout: Duration) -> Option<Bgra> {
        for _ in 0..2 {
            let sample = {
                let (reader, output) = self.reader.as_ref()?;
                let s = unsafe { output.copyNextSampleBuffer() };
                if s.is_none() || unsafe { reader.status() } != AVAssetReaderStatus::Reading {
                    None
                } else {
                    s
                }
            };
            let Some(sample) = sample else {
                // The end: start over.
                self.restart().ok()?;
                continue;
            };
            let pts = unsafe { sample.presentation_time_stamp() };
            let t = if pts.timescale > 0 { pts.value as f64 / pts.timescale as f64 } else { 0.0 };
            let first = *self.first_pts.get_or_insert(t);
            // Play at the file's own pace.
            let due = self.started + Duration::from_secs_f64((t - first).max(0.0));
            let now = Instant::now();
            if due > now {
                std::thread::sleep((due - now).min(timeout));
            }
            return copy_frame(&sample);
        }
        None
    }
}
