//! Native crashes (an access violation in a driver or a runtime, say) never
//! reach the panic hook: log what crashed, in which module and where, so a
//! crash in a stripped build can still be traced, and tell the person.

use std::sync::OnceLock;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};

static LOG_PATH: OnceLock<String> = OnceLock::new();

fn name(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "access violation",
        0xC000_00FD => "stack overflow",
        0xC000_001D => "illegal instruction",
        0xC000_0094 => "division by zero",
        0xC000_0374 => "heap corruption",
        0x8000_0003 => "breakpoint",
        _ => "crash",
    }
}

/// The module (DLL or the app) holding an address, and that module's base.
fn module_of(addr: usize) -> (String, usize) {
    let mut module = HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    if unsafe { GetModuleHandleExW(flags, PCWSTR(addr as *const u16), &mut module) }.is_err() {
        return ("unknown module".into(), 0);
    }
    let mut buf = [0u16; 520];
    let n = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    let path = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    (file, module.0 as usize)
}

unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    let record = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) };
    if let Some(rec) = record {
        let code = rec.ExceptionCode.0 as u32;
        let addr = rec.ExceptionAddress as usize;
        let (module, base) = module_of(addr);
        let thread = std::thread::current();
        let what = format!(
            "{} (0x{code:08X}) in {module} at +0x{:X}, on thread '{}'",
            name(code),
            addr.wrapping_sub(base),
            thread.name().unwrap_or("unnamed")
        );
        log::error!(target: "crash", "{what}");
        log::logger().flush();
        let log = LOG_PATH.get().map(|p| format!("\n\nThe log is at {p}")).unwrap_or_default();
        let text = HSTRING::from(format!("Overlay Studio stopped: {what}.{log}"));
        unsafe { MessageBoxW(None, &text, &HSTRING::from("Overlay Studio"), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
    }
    0 // EXCEPTION_CONTINUE_SEARCH: let Windows end the app as usual
}

/// Log native crashes from now on; `log_path` is shown with the message.
pub fn install(log_path: Option<&std::path::Path>) {
    if let Some(p) = log_path {
        let _ = LOG_PATH.set(p.display().to_string());
    }
    unsafe { SetUnhandledExceptionFilter(Some(filter)) };
}

/// A panic: on the main thread the app can't go on, so say so in a message
/// box (panics elsewhere are only logged).
pub fn on_panic(message: &str, main_thread: bool) {
    if !main_thread {
        return;
    }
    let log = LOG_PATH.get().map(|p| format!("\n\nThe log is at {p}")).unwrap_or_default();
    let text = HSTRING::from(format!("Overlay Studio stopped: {message}{log}"));
    unsafe { MessageBoxW(None, &text, &HSTRING::from("Overlay Studio"), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
}
