//! Video coming in for the scoreboard reader on Windows: cameras and capture
//! cards, and video files played on a loop, through Media Foundation's
//! source reader.

use crate::com::{self, Moved};
use crate::mf;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::{GUID, HSTRING, PWSTR};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

/// A frame, BGRA, top row first.
pub struct Bgra {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub data: Vec<u8>,
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

fn err(what: &str, e: windows::core::Error) -> String {
    format!("{what}: {} ({:#010X})", e.message(), e.code().0)
}

unsafe fn string_attr(a: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut p = PWSTR::null();
    let mut len = 0u32;
    unsafe {
        a.GetAllocatedString(key, &mut p, &mut len).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// Attributes naming video capture devices, or one of them.
fn vidcap(link: Option<&str>) -> windows::core::Result<IMFAttributes> {
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 2)?;
        let a = a.ok_or_else(windows::core::Error::empty)?;
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        if let Some(l) = link {
            a.SetString(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, &HSTRING::from(l))?;
        }
        Ok(a)
    }
}

/// Cameras and capture cards: (id, name). The id is the device's path,
/// which stays the same while it's plugged into the same port.
pub fn cameras() -> Vec<(String, String)> {
    com::mta();
    let mut out = Vec::new();
    if mf::started().is_err() {
        return out;
    }
    unsafe {
        let Ok(attrs) = vidcap(None) else { return out };
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut n = 0u32;
        if MFEnumDeviceSources(&attrs, &mut list, &mut n).is_err() || list.is_null() {
            return out;
        }
        for i in 0..n as usize {
            if let Some(a) = (*list.add(i)).take() {
                let name = string_attr(&a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
                let link = string_attr(&a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK);
                if let (Some(name), Some(link)) = (name, link) {
                    out.push((link, name));
                }
            }
        }
        CoTaskMemFree(Some(list as *const _));
    }
    out
}

/// Reader settings: convert whatever comes in (YUV, MJPEG) to RGB32.
fn reader_attrs() -> windows::core::Result<IMFAttributes> {
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 2)?;
        let a = a.ok_or_else(windows::core::Error::empty)?;
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        a.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 0)?;
        Ok(a)
    }
}

/// The camera's best picture for reading a scoreboard: the most pixels up
/// to 1080p, then the highest frame rate up to 60, then uncompressed.
unsafe fn pick_native_type(reader: &IMFSourceReader) {
    let mut best: Option<((u64, u32, bool, i64), IMFMediaType)> = None;
    for i in 0..200 {
        let Ok(t) = (unsafe { reader.GetNativeMediaType(VIDEO, i) }) else { break };
        let (w, h) = unpack(unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE) }.unwrap_or(0));
        if w == 0 || h == 0 {
            continue;
        }
        let (n, d) = unpack(unsafe { t.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap_or(0));
        let fps = if d > 0 { n as f64 / d as f64 } else { 0.0 };
        let sub = unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.unwrap_or_default();
        let raw = sub == MFVideoFormat_NV12 || sub == MFVideoFormat_YUY2 || sub == MFVideoFormat_RGB32;
        let pixels = w as u64 * h as u64;
        let score = (pixels.min(1920 * 1080), (fps.min(60.0) * 100.0) as u32, raw, -(pixels as i64));
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, t));
        }
    }
    if let Some((_, t)) = best {
        let _ = unsafe { reader.SetCurrentMediaType(VIDEO, None, &t) };
    }
}

/// Ask for RGB32 out of the first video stream, and nothing else.
unsafe fn want_rgb32(reader: &IMFSourceReader) -> windows::core::Result<()> {
    unsafe {
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        reader.SetStreamSelection(VIDEO, true)?;
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(VIDEO, None, &t)
    }
}

/// The output's size and default stride (negative when bottom-up).
unsafe fn layout(reader: &IMFSourceReader) -> (usize, usize, i32) {
    let Ok(t) = (unsafe { reader.GetCurrentMediaType(VIDEO) }) else { return (0, 0, 0) };
    let (w, h) = unpack(unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE) }.unwrap_or(0));
    let stride = unsafe { t.GetUINT32(&MF_MT_DEFAULT_STRIDE) }.map(|s| s as i32).unwrap_or(w as i32 * 4);
    (w as usize, h as usize, stride)
}

/// Copy a sample's picture out as top-down BGRA (opaque).
unsafe fn copy_sample(sample: &IMFSample, width: usize, height: usize, default_stride: i32) -> Option<Bgra> {
    if width == 0 || height == 0 {
        return None;
    }
    let row = width * 4;
    let mut data = vec![0u8; row * height];
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().ok()?;
        // A 2D buffer says where the top row is and which way rows go.
        let mut copied = false;
        if let Ok(b2) = windows::core::Interface::cast::<IMF2DBuffer>(&buffer) {
            let (mut top, mut pitch) = (std::ptr::null_mut(), 0i32);
            if b2.Lock2D(&mut top, &mut pitch).is_ok() {
                if !top.is_null() && pitch.unsigned_abs() as usize >= row {
                    for y in 0..height {
                        let src = top.offset(y as isize * pitch as isize);
                        std::ptr::copy_nonoverlapping(src, data.as_mut_ptr().add(y * row), row);
                    }
                    copied = true;
                }
                let _ = b2.Unlock2D();
            }
        }
        if !copied {
            let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut p, None, Some(&mut len)).ok()?;
            let stride = default_stride.unsigned_abs() as usize;
            let ok = !p.is_null() && stride >= row && len as usize >= stride * (height - 1) + row;
            if ok {
                for y in 0..height {
                    let src_row = if default_stride < 0 { height - 1 - y } else { y };
                    std::ptr::copy_nonoverlapping(p.add(src_row * stride), data.as_mut_ptr().add(y * row), row);
                }
            }
            let _ = buffer.Unlock();
            if !ok {
                return None;
            }
        }
    }
    // RGB32 leaves the fourth byte undefined.
    for px in data.chunks_exact_mut(4) {
        px[3] = 255;
    }
    Some(Bgra { width, height, stride: row, data })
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

fn camera_error(e: windows::core::Error) -> String {
    if e.code() == E_ACCESSDENIED {
        "Windows isn't letting Overlay Studio use cameras. Turn on Settings → Privacy & security → Camera → Let desktop apps access your camera.".into()
    } else {
        err("Couldn't open that camera", e)
    }
}

/// A camera or capture card, read on a thread of its own; the newest
/// frame waits for the reader.
pub struct Camera {
    slot: Arc<Slot>,
    stop: Arc<AtomicBool>,
    source: Moved<IMFMediaSource>,
}

impl Camera {
    pub fn open(id: &str) -> Result<Camera, String> {
        com::mta();
        mf::started()?;
        if !cameras().iter().any(|(link, _)| link == id) {
            return Err("That camera isn't connected.".into());
        }
        let (source, reader, (w, h, stride)) = unsafe {
            let attrs = vidcap(Some(id)).map_err(camera_error)?;
            let source = MFCreateDeviceSource(&attrs).map_err(camera_error)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &reader_attrs().map_err(|e| err("camera", e))?).map_err(camera_error)?;
            pick_native_type(&reader);
            want_rgb32(&reader).map_err(|e| err("That camera's picture can't be converted", e))?;
            let l = layout(&reader);
            (source, reader, l)
        };
        log::info!("camera: {w}x{h}");
        let slot = Arc::new(Slot::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (sl, st, rd) = (slot.clone(), stop.clone(), Moved(reader));
        std::thread::Builder::new()
            .name("camera".into())
            .spawn(move || {
                com::mta();
                let reader = rd;
                let (mut w, mut h, mut stride) = (w, h, stride);
                while !st.load(Ordering::SeqCst) {
                    let (mut flags, mut sample) = (0u32, None);
                    let r = unsafe { reader.0.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample)) };
                    if let Err(e) = r {
                        if !st.load(Ordering::SeqCst) {
                            log::warn!("camera stopped: {}", e.message());
                        }
                        break;
                    }
                    if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        log::warn!("camera stopped (flags {flags:#x})");
                        break;
                    }
                    if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                        (w, h, stride) = unsafe { layout(&reader.0) };
                    }
                    if let Some(s) = sample {
                        if let Some(f) = unsafe { copy_sample(&s, w, h, stride) } {
                            sl.put(f);
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Camera { slot, stop, source: Moved(source) })
    }

    pub fn next(&mut self, timeout: Duration) -> Option<Bgra> {
        self.slot.take(timeout)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Ends a read that's waiting; the thread then finishes on its own.
        let _ = unsafe { self.source.0.Shutdown() };
    }
}

/// A video file, played in real time on a loop.
pub struct VideoFile {
    reader: Moved<IMFSourceReader>,
    size: (usize, usize, i32),
    started: Instant,
    first: Option<i64>,
}

impl VideoFile {
    pub fn open(path: &Path) -> Result<VideoFile, String> {
        if !path.is_file() {
            return Err("That video file isn't there.".into());
        }
        com::mta();
        mf::started()?;
        let cant = |e: windows::core::Error| {
            format!(
                "Windows couldn't read that video file ({}). H.264 in MP4 or MOV works; HEVC needs Microsoft's HEVC Video Extensions.",
                e.message()
            )
        };
        let reader = unsafe {
            let attrs = reader_attrs().map_err(|e| err("video file", e))?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs).map_err(cant)?;
            want_rgb32(&reader).map_err(cant)?;
            reader
        };
        let size = unsafe { layout(&reader) };
        log::info!("video file: {}x{}", size.0, size.1);
        Ok(VideoFile { reader: Moved(reader), size, started: Instant::now(), first: None })
    }

    fn restart(&mut self) -> bool {
        let start = PROPVARIANT::from(0i64);
        let ok = unsafe { self.reader.0.SetCurrentPosition(&GUID::zeroed(), &start) }.is_ok();
        self.started = Instant::now();
        self.first = None;
        ok
    }

    pub fn next(&mut self, timeout: Duration) -> Option<Bgra> {
        com::mta();
        for _ in 0..8 {
            let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
            unsafe { self.reader.0.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)) }.ok()?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return None;
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.size = unsafe { layout(&self.reader.0) };
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                // The end: start over.
                if !self.restart() {
                    return None;
                }
                continue;
            }
            let Some(sample) = sample else { continue }; // a gap in the stream
            let first = *self.first.get_or_insert(time);
            // Play at the file's own pace (times are in 100 ns).
            let due = self.started + Duration::from_nanos(((time - first).max(0) as u64) * 100);
            let now = Instant::now();
            if due > now {
                std::thread::sleep((due - now).min(timeout));
            }
            let (w, h, stride) = self.size;
            return unsafe { copy_sample(&sample, w, h, stride) };
        }
        None
    }
}
