//! The fonts installed on this Mac, for the designer's font menu. Templates
//! name a font by its family; the app and the outputs draw with the Mac's own
//! fonts, so a font installed with Font Book works everywhere.

use objc2::MainThreadMarker;
use objc2_app_kit::NSFontManager;

/// Every font family on this Mac, sorted, without the hidden system ones.
/// AppKit's font manager lives on the main thread: elsewhere this is empty.
pub fn families() -> Vec<String> {
    let Some(mtm) = MainThreadMarker::new() else { return Vec::new() };
    let fm = NSFontManager::sharedFontManager(mtm);
    let mut out: Vec<String> = fm.availableFontFamilies().iter().map(|s| s.to_string()).filter(|f| !f.starts_with('.')).collect();
    out.sort_by_key(|s| s.to_lowercase());
    out.dedup();
    out
}
