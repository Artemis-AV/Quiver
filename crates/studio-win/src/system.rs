//! Windows housekeeping: the installed fonts, keeping the PC awake while
//! live video goes out, and opening at sign-in.

use std::sync::Mutex;
use windows::core::{w, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE};
use windows::Win32::Graphics::DirectWrite::{DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED};
use windows::Win32::System::Power::{PowerClearRequest, PowerCreateRequest, PowerSetRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows::Win32::System::Threading::{
    GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation, POWER_REQUEST_CONTEXT_SIMPLE_STRING, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE, REASON_CONTEXT,
};

/// The font families installed on this PC, by their English names.
pub fn font_families() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let Ok(factory) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else { return out };
        let mut fonts = None;
        if factory.GetSystemFontCollection(&mut fonts, false).is_err() {
            return out;
        }
        let Some(fonts) = fonts else { return out };
        for i in 0..fonts.GetFontFamilyCount() {
            let Ok(names) = fonts.GetFontFamily(i).and_then(|f| f.GetFamilyNames()) else { continue };
            let (mut index, mut found) = (0u32, BOOL(0));
            if names.FindLocaleName(w!("en-us"), &mut index, &mut found).is_err() || !found.as_bool() {
                index = 0;
            }
            let Ok(len) = names.GetStringLength(index) else { continue };
            let mut buf = vec![0u16; len as usize + 1];
            if names.GetString(index, &mut buf).is_ok() {
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
        }
    }
    out.sort_by_key(|n| n.to_lowercase());
    out.dedup();
    out
}

struct Awake(HANDLE);

// The request is a kernel handle, usable from any thread.
unsafe impl Send for Awake {}

static AWAKE: Mutex<Option<Awake>> = Mutex::new(None);

/// While live video goes out: keep the PC and its displays awake (a display
/// output into a switcher would go dark, and web overlays stop drawing), and
/// keep Windows from slowing the app down when it's in the background.
pub fn keep_running(on: bool) {
    let mut awake = AWAKE.lock().unwrap();
    if on == awake.is_some() {
        return;
    }
    unsafe {
        if on {
            let mut reason: Vec<u16> = "Sending live video".encode_utf16().chain([0]).collect();
            let mut ctx = REASON_CONTEXT { Version: 0, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, ..Default::default() };
            ctx.Reason.SimpleReasonString = PWSTR(reason.as_mut_ptr());
            if let Ok(h) = PowerCreateRequest(&ctx) {
                let _ = PowerSetRequest(h, PowerRequestSystemRequired);
                let _ = PowerSetRequest(h, PowerRequestDisplayRequired);
                *awake = Some(Awake(h));
            }
        } else if let Some(Awake(h)) = awake.take() {
            let _ = PowerClearRequest(h, PowerRequestDisplayRequired);
            let _ = PowerClearRequest(h, PowerRequestSystemRequired);
            let _ = CloseHandle(h);
        }
        // Throttling off while live; Windows decides again afterwards.
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION } else { 0 },
            StateMask: 0,
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Open the app when the user signs in to Windows (or stop). The entry from
/// before the rename (Overlay Studio's) goes either way.
pub fn set_open_at_login(on: bool) -> Result<(), String> {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &HSTRING::from("Overlay Studio"));
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let command: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            let r = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                w!("Quiver"),
                REG_SZ.0,
                Some(command.as_ptr() as *const _),
                (command.len() * 2) as u32,
            );
            r.ok().map_err(|e| format!("Couldn't set Quiver to open at sign-in: {}", e.message()))
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &HSTRING::from("Quiver"));
            if r.is_ok() || r == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("Couldn't stop Quiver opening at sign-in: {}", r.to_hresult().message()))
            }
        }
    }
}
