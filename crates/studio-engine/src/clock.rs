//! One monotonic clock for the whole app: milliseconds for the scoreboard,
//! seconds for the renderer's animations.

use std::sync::OnceLock;
use std::time::Instant;

fn start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// Milliseconds since the app started.
pub fn now_ms() -> u64 {
    start().elapsed().as_millis() as u64
}

/// Seconds since the app started.
pub fn now_s() -> f64 {
    start().elapsed().as_secs_f64()
}

/// Ask for the fast cores and prompt wake-ups for this thread (it times live
/// video). On the Mac, threads otherwise drift onto efficiency cores while the
/// app is in the background.
pub fn realtime_thread() {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
        unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) };
    }
}
