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
