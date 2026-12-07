//! NDI through whichever NDI runtime (libndi) is installed: nothing is
//! linked at build time, and the app runs fine without one.

use libloading::Library;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(target_os = "macos")]
const LIB_NAME: &str = "libndi.dylib";
#[cfg(target_os = "windows")]
const LIB_NAME: &str = "Processing.NDI.Lib.x64.dll";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const LIB_NAME: &str = "libndi.so";

const fn fourcc(a: u8, b: u8, c: u8, d: u8) -> i32 {
    (a as i32) | (b as i32) << 8 | (c as i32) << 16 | (d as i32) << 24
}
pub const FOURCC_BGRA: i32 = fourcc(b'B', b'G', b'R', b'A');
pub const FOURCC_BGRX: i32 = fourcc(b'B', b'G', b'R', b'X');
pub const FOURCC_RGBA: i32 = fourcc(b'R', b'G', b'B', b'A');
pub const FOURCC_RGBX: i32 = fourcc(b'R', b'G', b'B', b'X');
const PROGRESSIVE: i32 = 1;
const TIMECODE_SYNTHESIZE: i64 = i64::MAX;

#[repr(C)]
struct SendCreate {
    name: *const c_char,
    groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
pub struct VideoFrame {
    pub xres: i32,
    pub yres: i32,
    pub fourcc: i32,
    pub frame_rate_n: i32,
    pub frame_rate_d: i32,
    pub aspect: f32,
    pub format: i32,
    pub timecode: i64,
    pub data: *mut u8,
    pub stride: i32,
    pub metadata: *const c_char,
    pub timestamp: i64,
}

impl VideoFrame {
    fn empty() -> VideoFrame {
        VideoFrame {
            xres: 0,
            yres: 0,
            fourcc: 0,
            frame_rate_n: 0,
            frame_rate_d: 0,
            aspect: 0.0,
            format: PROGRESSIVE,
            timecode: TIMECODE_SYNTHESIZE,
            data: std::ptr::null_mut(),
            stride: 0,
            metadata: std::ptr::null(),
            timestamp: 0,
        }
    }
}

#[repr(C)]
struct FindCreate {
    show_local_sources: bool,
    groups: *const c_char,
    extra_ips: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Source {
    name: *const c_char,
    url: *const c_char,
}

#[repr(C)]
struct RecvCreate {
    source: Source,
    color_format: i32,
    bandwidth: i32,
    allow_video_fields: bool,
    name: *const c_char,
}

const RECV_BGRX_BGRA: i32 = 0;
const RECV_BANDWIDTH_HIGHEST: i32 = 100;
const FRAME_VIDEO: i32 = 1;

type Instance = *mut c_void;

struct Fns {
    initialize: unsafe extern "C" fn() -> bool,
    version: unsafe extern "C" fn() -> *const c_char,
    send_create: unsafe extern "C" fn(*const SendCreate) -> Instance,
    send_destroy: unsafe extern "C" fn(Instance),
    send_video_async: unsafe extern "C" fn(Instance, *const VideoFrame),
    send_connections: unsafe extern "C" fn(Instance, u32) -> i32,
    find_create: unsafe extern "C" fn(*const FindCreate) -> Instance,
    find_destroy: unsafe extern "C" fn(Instance),
    find_sources: unsafe extern "C" fn(Instance, *mut u32) -> *const Source,
    recv_create: unsafe extern "C" fn(*const RecvCreate) -> Instance,
    recv_destroy: unsafe extern "C" fn(Instance),
    recv_capture: unsafe extern "C" fn(Instance, *mut VideoFrame, *mut c_void, *mut c_void, u32) -> i32,
    recv_free_video: unsafe extern "C" fn(Instance, *const VideoFrame),
}

/// A loaded NDI runtime.
pub struct Ndi {
    fns: Fns,
    pub path: PathBuf,
    pub version: String,
    _lib: Library,
}

// The runtime is thread-safe; instances are used from one thread at a time.
unsafe impl Send for Ndi {}
unsafe impl Sync for Ndi {}

/// Where an NDI runtime usually lives: the official runtime first, then the
/// SDKs, then the copy inside the NDI Tools apps.
pub fn candidate_paths(preferred: Option<&Path>) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = Vec::new();
    if let Some(p) = preferred.filter(|p| !p.as_os_str().is_empty()) {
        list.push(p.to_path_buf());
    }
    for var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5"] {
        if let Some(dir) = std::env::var_os(var) {
            list.push(PathBuf::from(dir).join(LIB_NAME));
        }
    }
    if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(contents) = exe.parent().and_then(|p| p.parent()) {
                list.push(contents.join("Frameworks").join(LIB_NAME));
            }
        }
        for dir in ["Quiver", "Overlay Studio", "Overlay Relay"] {
            list.push(home.join("Library/Application Support").join(dir).join(LIB_NAME));
        }
        for p in [
            "/usr/local/lib/libndi.dylib",
            "/usr/local/lib/libndi.6.dylib",
            "/usr/local/lib/libndi.5.dylib",
            "/opt/homebrew/lib/libndi.dylib",
            "/Library/NDI SDK for Apple/lib/macOS/libndi.dylib",
            "/Library/NDI 6 SDK for Apple/lib/macOS/libndi.dylib",
            "/Library/NDI Advanced SDK for Apple/lib/macOS/libndi_advanced.dylib",
        ] {
            list.push(PathBuf::from(p));
        }
        for app in ndi_apps(&[PathBuf::from("/Applications"), home.join("Applications")]) {
            let fw = app.join("Contents/Frameworks");
            list.push(fw.join("libndi.dylib"));
            list.push(fw.join("libndi_advanced.dylib"));
        }
    } else if cfg!(windows) {
        // Next to the app, in its data folder, then where NDI's runtime, NDI
        // Tools and the SDKs install it, then apps that carry their own copy.
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            list.push(dir.join(LIB_NAME));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            for dir in ["Quiver", "Overlay Studio"] {
                list.push(PathBuf::from(&appdata).join(dir).join(LIB_NAME));
            }
        }
        for base in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os) {
            let base = PathBuf::from(base);
            for sub in [
                "NDI/NDI 6 Runtime/v6",
                "NDI/NDI 5 Runtime/v5",
                "NDI/NDI 6 Tools/Runtime",
                "NDI/NDI 6 SDK/Bin/x64",
                "NDI/NDI 5 SDK/Bin/x64",
                "NewTek/NDI 5 Runtime/v5",
                "NewTek/NewTek NDI 4 Runtime/v4",
                "vMix",
            ] {
                list.push(base.join(sub).join(LIB_NAME));
            }
        }
    } else {
        for p in ["/usr/lib/libndi.so", "/usr/local/lib/libndi.so", "/usr/lib/x86_64-linux-gnu/libndi.so", "/usr/local/lib/libndi.so.6", "/usr/lib/libndi.so.6"] {
            list.push(PathBuf::from(p));
        }
    }
    let mut seen = std::collections::HashSet::new();
    list.retain(|p| seen.insert(p.clone()));
    list
}

/// NDI Tools installs apps such as "NDI Video Monitor.app" that carry libndi.
fn ndi_apps(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut apps = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.to_ascii_lowercase().starts_with("ndi") {
                continue;
            }
            if name.ends_with(".app") {
                apps.push(e.path());
            } else if let Ok(inner) = std::fs::read_dir(e.path()) {
                // e.g. /Applications/NDI Tools/NDI Video Monitor.app
                apps.extend(inner.flatten().filter(|i| i.file_name().to_string_lossy().ends_with(".app")).map(|i| i.path()));
            }
        }
    }
    apps
}

fn load_from(path: &Path) -> Result<Ndi, String> {
    unsafe {
        let lib = Library::new(path).map_err(|e| e.to_string())?;
        macro_rules! sym {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $name))?
            };
        }
        let fns = Fns {
            initialize: sym!("NDIlib_initialize"),
            version: sym!("NDIlib_version"),
            send_create: sym!("NDIlib_send_create"),
            send_destroy: sym!("NDIlib_send_destroy"),
            send_video_async: sym!("NDIlib_send_send_video_async_v2"),
            send_connections: sym!("NDIlib_send_get_no_connections"),
            find_create: sym!("NDIlib_find_create_v2"),
            find_destroy: sym!("NDIlib_find_destroy"),
            find_sources: sym!("NDIlib_find_get_current_sources"),
            recv_create: sym!("NDIlib_recv_create_v3"),
            recv_destroy: sym!("NDIlib_recv_destroy"),
            recv_capture: sym!("NDIlib_recv_capture_v2"),
            recv_free_video: sym!("NDIlib_recv_free_video_v2"),
        };
        if !(fns.initialize)() {
            return Err("the NDI runtime didn't start (this Mac's processor may not be supported)".into());
        }
        let v = (fns.version)();
        let version = if v.is_null() { String::new() } else { short_version(&CStr::from_ptr(v).to_string_lossy()) };
        Ok(Ndi { fns, path: path.to_path_buf(), version, _lib: lib })
    }
}

/// The version number from what the runtime says about itself, such as
/// "NDI SDK WIN64 16:09:44 Nov 17 2026 6.4.0.2" (or all of it, if it ends
/// in something else).
fn short_version(v: &str) -> String {
    let last = v.split_whitespace().last().unwrap_or("");
    if last.contains('.') && last.chars().all(|c| c.is_ascii_digit() || c == '.') {
        last.to_string()
    } else {
        v.trim().to_string()
    }
}

static LOADED: OnceLock<Mutex<Option<Arc<Ndi>>>> = OnceLock::new();

/// Load the NDI runtime (once; later calls return the same one).
pub fn load(preferred: Option<&Path>) -> Result<Arc<Ndi>, String> {
    let cell = LOADED.get_or_init(|| Mutex::new(None));
    let mut slot = cell.lock().unwrap();
    if let Some(n) = slot.as_ref() {
        return Ok(n.clone());
    }
    let mut last = format!("No NDI runtime found. Install NDI Tools from ndi.video, then restart Quiver.");
    for p in candidate_paths(preferred) {
        if !p.is_file() {
            continue;
        }
        match load_from(&p) {
            Ok(n) => {
                log::info!("NDI {} from {}", n.version, p.display());
                let n = Arc::new(n);
                *slot = Some(n.clone());
                return Ok(n);
            }
            Err(e) => last = format!("{}: {e}", p.display()),
        }
    }
    Err(last)
}

/// One NDI source on the network, sending frames.
pub struct Sender {
    ndi: Arc<Ndi>,
    inst: Instance,
    _name: CString,
    _groups: CString,
    buffers: [Vec<u8>; 2],
    next: usize,
}

unsafe impl Send for Sender {}

impl Sender {
    pub fn new(ndi: Arc<Ndi>, name: &str, groups: &str) -> Result<Sender, String> {
        let cname = CString::new(name).map_err(|_| "bad NDI name")?;
        let cgroups = CString::new(groups).map_err(|_| "bad NDI groups")?;
        let create = SendCreate {
            name: cname.as_ptr(),
            groups: if groups.is_empty() { std::ptr::null() } else { cgroups.as_ptr() },
            clock_video: false,
            clock_audio: false,
        };
        let inst = unsafe { (ndi.fns.send_create)(&create) };
        if inst.is_null() {
            return Err(format!("couldn't create the NDI source \"{name}\""));
        }
        Ok(Sender { ndi, inst, _name: cname, _groups: cgroups, buffers: [Vec::new(), Vec::new()], next: 0 })
    }

    /// Which of the two buffers [`buffer`](Self::buffer) hands out next.
    pub fn next_index(&self) -> usize {
        self.next
    }

    /// A buffer to fill with the next frame (`stride * height` bytes, BGRA).
    pub fn buffer(&mut self, len: usize) -> &mut [u8] {
        let b = &mut self.buffers[self.next];
        b.resize(len, 0);
        b
    }

    /// Send the frame written into [`buffer`](Self::buffer). Doesn't block:
    /// NDI reads it while the next frame is drawn into the other buffer.
    pub fn send(&mut self, width: u32, height: u32, stride: usize, alpha: bool, rate: (i32, i32)) {
        let b = &mut self.buffers[self.next];
        let frame = VideoFrame {
            xres: width as i32,
            yres: height as i32,
            fourcc: if alpha { FOURCC_BGRA } else { FOURCC_BGRX },
            frame_rate_n: rate.0,
            frame_rate_d: rate.1,
            aspect: width as f32 / height as f32,
            data: b.as_mut_ptr(),
            stride: stride as i32,
            ..VideoFrame::empty()
        };
        unsafe { (self.ndi.fns.send_video_async)(self.inst, &frame) };
        self.next ^= 1;
    }

    /// How many receivers are connected.
    pub fn connections(&self) -> usize {
        unsafe { (self.ndi.fns.send_connections)(self.inst, 0).max(0) as usize }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        unsafe {
            // Release the buffer NDI may still be reading, then the source.
            (self.ndi.fns.send_video_async)(self.inst, std::ptr::null());
            (self.ndi.fns.send_destroy)(self.inst);
        }
    }
}

/// Finds NDI sources on the network.
pub struct Finder {
    ndi: Arc<Ndi>,
    inst: Instance,
}

unsafe impl Send for Finder {}

impl Finder {
    pub fn new(ndi: Arc<Ndi>) -> Result<Finder, String> {
        let create = FindCreate { show_local_sources: true, groups: std::ptr::null(), extra_ips: std::ptr::null() };
        let inst = unsafe { (ndi.fns.find_create)(&create) };
        if inst.is_null() {
            return Err("couldn't look for NDI sources".into());
        }
        Ok(Finder { ndi, inst })
    }

    pub fn sources(&self) -> Vec<String> {
        let mut n = 0u32;
        let list = unsafe { (self.ndi.fns.find_sources)(self.inst, &mut n) };
        if list.is_null() {
            return Vec::new();
        }
        (0..n as usize)
            .filter_map(|i| {
                let s = unsafe { *list.add(i) };
                (!s.name.is_null()).then(|| unsafe { CStr::from_ptr(s.name) }.to_string_lossy().to_string())
            })
            .collect()
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        unsafe { (self.ndi.fns.find_destroy)(self.inst) }
    }
}

/// A received video frame, BGRA. Freed when dropped.
pub struct Received<'a> {
    recv: &'a Receiver,
    frame: VideoFrame,
}

impl Received<'_> {
    pub fn width(&self) -> usize {
        self.frame.xres as usize
    }
    pub fn height(&self) -> usize {
        self.frame.yres as usize
    }
    pub fn stride(&self) -> usize {
        self.frame.stride as usize
    }
    pub fn fourcc(&self) -> i32 {
        self.frame.fourcc
    }
    pub fn rate(&self) -> (i32, i32) {
        (self.frame.frame_rate_n, self.frame.frame_rate_d)
    }
    pub fn data(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.frame.data, self.stride() * self.height()) }
    }
}

impl Drop for Received<'_> {
    fn drop(&mut self) {
        unsafe { (self.recv.ndi.fns.recv_free_video)(self.recv.inst, &self.frame) }
    }
}

/// Receives video from one NDI source.
pub struct Receiver {
    ndi: Arc<Ndi>,
    inst: Instance,
}

unsafe impl Send for Receiver {}

impl Receiver {
    pub fn new(ndi: Arc<Ndi>, source: &str, name: &str) -> Result<Receiver, String> {
        let csource = CString::new(source).map_err(|_| "bad NDI source name")?;
        let cname = CString::new(name).map_err(|_| "bad name")?;
        let create = RecvCreate {
            source: Source { name: csource.as_ptr(), url: std::ptr::null() },
            color_format: RECV_BGRX_BGRA,
            bandwidth: RECV_BANDWIDTH_HIGHEST,
            allow_video_fields: false,
            name: cname.as_ptr(),
        };
        let inst = unsafe { (ndi.fns.recv_create)(&create) };
        if inst.is_null() {
            return Err(format!("couldn't connect to the NDI source \"{source}\""));
        }
        Ok(Receiver { ndi, inst })
    }

    /// Wait up to `timeout_ms` for the next video frame.
    pub fn video(&self, timeout_ms: u32) -> Option<Received<'_>> {
        let mut frame = VideoFrame::empty();
        let kind = unsafe { (self.ndi.fns.recv_capture)(self.inst, &mut frame, std::ptr::null_mut(), std::ptr::null_mut(), timeout_ms) };
        (kind == FRAME_VIDEO && !frame.data.is_null()).then_some(Received { recv: self, frame })
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        unsafe { (self.ndi.fns.recv_destroy)(self.inst) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_just_its_number() {
        assert_eq!(short_version("NDI SDK WIN64 16:09:44 Nov 17 2026 6.4.0.2"), "6.4.0.2");
        assert_eq!(short_version("NDI SDK APPLE 11:30:52 Mar 12 2025 6.1.1.0"), "6.1.1.0");
        assert_eq!(short_version("6.1.1"), "6.1.1");
        assert_eq!(short_version(" something else "), "something else");
    }

    #[test]
    fn fourccs_and_layout() {
        assert_eq!(FOURCC_BGRA, 0x41524742);
        // The C struct: 7 four-byte fields, then i64 (aligned at 32), a pointer,
        // an int, a pointer and an i64.
        assert_eq!(std::mem::size_of::<VideoFrame>(), 72);
        assert_eq!(std::mem::offset_of!(VideoFrame, timecode), 32);
        assert_eq!(std::mem::offset_of!(VideoFrame, data), 40);
        assert_eq!(std::mem::offset_of!(VideoFrame, stride), 48);
        assert_eq!(std::mem::offset_of!(VideoFrame, metadata), 56);
        assert!(candidate_paths(Some(Path::new("/x/libndi.dylib")))[0].ends_with("libndi.dylib"));
    }
}
