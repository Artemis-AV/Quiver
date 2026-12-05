//! Displays as video outputs on Windows: a borderless window covering one
//! monitor shows the feed (HDMI into a switcher), and optionally a second
//! one shows its key. Displays are named from their EDID ("DELL P2314H")
//! and known by the monitor and the port it's on, which stays the same
//! across restarts.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use windows::core::{w, BOOL};
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, EnumDisplayMonitors, FillRect, GetMonitorInfoW, GetStockObject, InvalidateRect, SetBrushOrgEx, SetStretchBltMode,
    StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLACK_BRUSH, DIB_RGB_COLORS, HALFTONE, HBRUSH, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
    SetWindowPos, ShowWindow, TranslateMessage, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub main: bool,
    rect: RECT,
}

fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

/// Friendly names and stable ids by GDI device name (\\.\DISPLAY2).
fn names() -> HashMap<String, (String, String)> {
    let mut out = HashMap::new();
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).is_err() {
            return out;
        }
        for p in &paths[..np as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = p.sourceInfo.adapterId;
            source.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 {
                continue;
            }
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = p.targetInfo.adapterId;
            target.header.id = p.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let gdi = wide(&source.viewGdiDeviceName);
            let name = wide(&target.monitorFriendlyDeviceName);
            let id = if target.edidManufactureId != 0 || target.edidProductCodeId != 0 {
                format!("{:04x}-{:04x}-{}", target.edidManufactureId, target.edidProductCodeId, target.connectorInstance)
            } else {
                format!("t{}-{}", target.header.id, target.connectorInstance)
            };
            out.insert(gdi, (name, id));
        }
    }
    out
}

unsafe extern "system" fn each_monitor(m: HMONITOR, _dc: HDC, _r: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<(String, RECT, bool)>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(m, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) }.as_bool() {
        list.push((wide(&info.szDevice), info.monitorInfo.rcMonitor, info.monitorInfo.dwFlags & 1 != 0));
    }
    BOOL(1)
}

/// The displays connected now; the main one (with the taskbar) first.
pub fn screens() -> Vec<ScreenInfo> {
    let mut found: Vec<(String, RECT, bool)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each_monitor), LPARAM(&mut found as *mut _ as isize));
    }
    let names = names();
    let mut out: Vec<ScreenInfo> = found
        .into_iter()
        .enumerate()
        .map(|(i, (gdi, rect, main))| {
            let (name, id) = names.get(&gdi).cloned().unwrap_or_default();
            ScreenInfo {
                id: if id.is_empty() { gdi.trim_start_matches("\\\\.\\").to_string() } else { id },
                name: if name.is_empty() { format!("Display {}", i + 1) } else { name },
                width: (rect.right - rect.left).max(0) as u32,
                height: (rect.bottom - rect.top).max(0) as u32,
                main,
                rect,
            }
        })
        .collect();
    out.sort_by_key(|s| !s.main);
    out
}

/// A display by id: empty picks the first that isn't the main one, "main"
/// the main one.
fn find(id: &str) -> Option<ScreenInfo> {
    let all = screens();
    match id {
        "" => all.into_iter().find(|s| !s.main),
        "main" => all.into_iter().find(|s| s.main),
        _ => all.into_iter().find(|s| s.id == id),
    }
}

// ---- the windows, on a thread of their own ----

const WM_FRAME: u32 = WM_APP + 1;

#[derive(Default)]
struct Frames {
    fill: Vec<u8>,
    key: Vec<u8>,
    stride: usize,
    width: usize,
    height: usize,
}

struct Shared {
    frames: Mutex<Frames>,
    scheduled: AtomicBool,
}

struct Win {
    shared: Arc<Shared>,
    key: bool,
    screen: String,
}

thread_local! {
    static WINDOWS: std::cell::RefCell<HashMap<isize, Win>> = std::cell::RefCell::new(HashMap::new());
}

fn place(hwnd: HWND, screen: &str) {
    unsafe {
        match screens().into_iter().find(|s| s.id == screen) {
            Some(s) => {
                let r = s.rect;
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            // That display is gone: hide until it's back (Windows would
            // otherwise leave the window on another screen).
            None => {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

fn paint(hwnd: HWND, win_key: bool, shared: &Shared) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let (cw, ch) = (client.right - client.left, client.bottom - client.top);
        let f = shared.frames.lock().unwrap();
        let bits = if win_key { &f.key } else { &f.fill };
        if f.width == 0 || bits.len() < f.stride * f.height || cw <= 0 || ch <= 0 {
            FillRect(dc, &client, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        } else {
            // Fit the frame, keeping its shape; black around it.
            let (fw, fh) = (f.width as i32, f.height as i32);
            let scale = (cw as f64 / fw as f64).min(ch as f64 / fh as f64);
            let (dw, dh) = ((fw as f64 * scale).round() as i32, (fh as f64 * scale).round() as i32);
            let (dx, dy) = ((cw - dw) / 2, (ch - dh) / 2);
            if dw != cw || dh != ch {
                let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                for r in [
                    RECT { left: 0, top: 0, right: cw, bottom: dy },
                    RECT { left: 0, top: dy + dh, right: cw, bottom: ch },
                    RECT { left: 0, top: dy, right: dx, bottom: dy + dh },
                    RECT { left: dx + dw, top: dy, right: cw, bottom: dy + dh },
                ] {
                    FillRect(dc, &r, black);
                }
            }
            if dw != fw || dh != fh {
                SetStretchBltMode(dc, HALFTONE);
                let _ = SetBrushOrgEx(dc, 0, 0, None);
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: (f.stride / 4) as i32,
                    biHeight: -fh, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            StretchDIBits(dc, dx, dy, dw, dh, 0, 0, fw, fh, Some(bits.as_ptr() as *const _), &info, DIB_RGB_COLORS, SRCCOPY);
        }
        drop(f);
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_FRAME => {
            let both: Vec<isize> = WINDOWS.with(|w| w.borrow().keys().copied().collect());
            if let Some(sh) = WINDOWS.with(|w| w.borrow().get(&(hwnd.0 as isize)).map(|x| x.shared.clone())) {
                sh.scheduled.store(false, Ordering::SeqCst);
            }
            for h in both {
                unsafe {
                    let _ = InvalidateRect(Some(HWND(h as *mut _)), None, false);
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let found = WINDOWS.with(|w| w.borrow().get(&(hwnd.0 as isize)).map(|x| (x.key, x.shared.clone())));
            match found {
                Some((key, sh)) => paint(hwnd, key, &sh),
                None => unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let _ = BeginPaint(hwnd, &mut ps);
                    let _ = EndPaint(hwnd, &ps);
                },
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DISPLAYCHANGE => {
            let screen = WINDOWS.with(|w| w.borrow().get(&(hwnd.0 as isize)).map(|x| x.screen.clone()));
            if let Some(s) = screen {
                place(hwnd, &s);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let empty = WINDOWS.with(|w| {
                let mut w = w.borrow_mut();
                w.remove(&(hwnd.0 as isize));
                w.is_empty()
            });
            if empty {
                unsafe { PostQuitMessage(0) };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
}

fn make_window(screen: &ScreenInfo) -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let r = screen.rect;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("OverlayStudioDisplay"),
            w!("Overlay Studio output"),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Ok(hwnd)
    }
}

/// A feed shown full screen on one display (and its key on another).
pub struct DisplayOutput {
    shared: Arc<Shared>,
    windows: Vec<isize>,
    thread: Option<JoinHandle<()>>,
    width: usize,
    height: usize,
}

impl DisplayOutput {
    pub fn open(screen: &str, key_screen: &str, width: u32, height: u32) -> Result<DisplayOutput, String> {
        let fill = find(screen).ok_or_else(|| {
            if screen.is_empty() {
                "Connect a second display (or an HDMI output) to use as a video output.".to_string()
            } else {
                "That display isn't connected.".to_string()
            }
        })?;
        let key = if key_screen.is_empty() {
            None
        } else {
            let k = find(key_screen).ok_or("The key display isn't connected.")?;
            if k.id == fill.id {
                return Err("Pick a different display for the key.".into());
            }
            Some(k)
        };
        let shared = Arc::new(Shared { frames: Mutex::new(Frames::default()), scheduled: AtomicBool::new(false) });
        let (tx, rx) = mpsc::channel::<Result<Vec<isize>, String>>();
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("display output".into())
            .spawn(move || {
                unsafe {
                    let instance = GetModuleHandleW(None).unwrap_or_default();
                    let class = WNDCLASSW {
                        lpfnWndProc: Some(proc_),
                        hInstance: instance.into(),
                        lpszClassName: w!("OverlayStudioDisplay"),
                        hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                        ..Default::default()
                    };
                    RegisterClassW(&class);
                }
                let mut made = Vec::new();
                for (screen, is_key) in std::iter::once((&fill, false)).chain(key.iter().map(|k| (k, true))) {
                    match make_window(screen) {
                        Ok(h) => {
                            WINDOWS.with(|w| w.borrow_mut().insert(h.0 as isize, Win { shared: sh.clone(), key: is_key, screen: screen.id.clone() }));
                            made.push(h.0 as isize);
                        }
                        Err(e) => {
                            for h in &made {
                                unsafe {
                                    let _ = DestroyWindow(HWND(*h as *mut _));
                                }
                            }
                            let _ = tx.send(Err(format!("Couldn't open the output window: {}", e.message())));
                            return;
                        }
                    }
                }
                let _ = tx.send(Ok(made));
                let mut m = MSG::default();
                while unsafe { GetMessageW(&mut m, None, 0, 0) }.as_bool() {
                    unsafe {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let windows = rx.recv().map_err(|_| "The output window didn't open.".to_string())??;
        log::info!("display output on {} ({}x{})", screen, width, height);
        Ok(DisplayOutput { shared, windows, thread: Some(thread), width: width as usize, height: height as usize })
    }

    /// Show a frame (BGRA, opaque) and its key. Never blocks: if the windows
    /// are behind, only the newest frame is drawn.
    pub fn show(&mut self, fill: &[u8], key: Option<&[u8]>, stride: usize) {
        {
            let mut f = self.shared.frames.lock().unwrap();
            let n = stride * self.height;
            f.fill.clear();
            f.fill.extend_from_slice(&fill[..n.min(fill.len())]);
            f.key.clear();
            if let Some(k) = key {
                f.key.extend_from_slice(&k[..n.min(k.len())]);
            }
            f.stride = stride;
            f.width = self.width;
            f.height = self.height;
        }
        if !self.shared.scheduled.swap(true, Ordering::SeqCst) {
            if let Some(&h) = self.windows.first() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), WM_FRAME, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

impl Drop for DisplayOutput {
    fn drop(&mut self) {
        for &h in &self.windows {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// The windows' handles are only used to post them messages.
unsafe impl Send for DisplayOutput {}
