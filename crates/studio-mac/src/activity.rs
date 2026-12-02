//! Telling macOS that live video is going out, so it doesn't nap the app
//! (which slows its timers and threads when it's in the background), let the
//! Mac fall asleep mid-game, or turn the displays off (a display output into
//! a switcher would go dark, and web overlays stop rendering).

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};

pub struct Activity(Retained<ProtocolObject<dyn NSObjectProtocol>>);

// NSProcessInfo's activities can be ended from any thread.
unsafe impl Send for Activity {}
unsafe impl Sync for Activity {}

/// Hold the returned value for as long as the work goes on.
pub fn begin(reason: &str) -> Activity {
    let options = NSActivityOptions::UserInitiated | NSActivityOptions::LatencyCritical | NSActivityOptions::IdleDisplaySleepDisabled;
    Activity(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &NSString::from_str(reason)))
}

impl Drop for Activity {
    fn drop(&mut self) {
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}
