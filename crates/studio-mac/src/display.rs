//! Displays as video outputs: a borderless full-screen window showing the
//! feed (HDMI into a switcher), and optionally a second one showing its key.

use dispatch2::{run_on_main, DispatchQueue, MainThreadBound};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_core_foundation::{CFData, CFRetained, CGRect};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGDisplayModelNumber,
    CGDisplaySerialNumber, CGDisplayVendorNumber, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_foundation::{ns_string, NSNumber};
use objc2_quartz_core::kCAGravityResizeAspect;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub main: bool,
}

fn display_id(screen: &NSScreen) -> u32 {
    let desc = screen.deviceDescription();
    desc.objectForKey(ns_string!("NSScreenNumber"))
        .and_then(|n| n.downcast::<NSNumber>().ok())
        .map(|n| n.unsignedIntValue())
        .unwrap_or(0)
}

fn screen_info(screen: &NSScreen, main: bool) -> ScreenInfo {
    let id = display_id(screen);
    let (vendor, model, serial) = (CGDisplayVendorNumber(id), CGDisplayModelNumber(id), CGDisplaySerialNumber(id));
    let stable = if serial != 0 { format!("{vendor:x}-{model:x}-{serial:x}") } else { format!("{vendor:x}-{model:x}-d{id}") };
    let f = screen.frame();
    let scale = screen.backingScaleFactor();
    ScreenInfo {
        id: stable,
        name: screen.localizedName().to_string(),
        width: (f.size.width * scale).round() as u32,
        height: (f.size.height * scale).round() as u32,
        main,
    }
}

fn all_screens(mtm: MainThreadMarker) -> Vec<(Retained<NSScreen>, ScreenInfo)> {
    NSScreen::screens(mtm).iter().enumerate().map(|(i, s)| { let info = screen_info(&s, i == 0); (s, info) }).collect()
}

/// The displays connected now; the first is the one with the menu bar.
pub fn screens() -> Vec<ScreenInfo> {
    run_on_main(|mtm| all_screens(mtm).into_iter().map(|(_, i)| i).collect())
}

/// Pick a display by id: empty picks the first that isn't the main one, and
/// "main" the main one.
fn find(mtm: MainThreadMarker, id: &str) -> Option<(Retained<NSScreen>, ScreenInfo)> {
    let all = all_screens(mtm);
    match id {
        "" => all.into_iter().find(|(_, i)| !i.main),
        "main" => all.into_iter().find(|(_, i)| i.main),
        _ => all.into_iter().find(|(_, i)| i.id == id),
    }
}

struct Out {
    screen_id: String,
    window: Retained<NSWindow>,
    view: Retained<NSView>,
    shown: bool,
}

impl Out {
    fn new(mtm: MainThreadMarker, screen: &NSScreen, screen_id: String) -> Out {
        let frame = screen.frame();
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setBackgroundColor(Some(&NSColor::blackColor()));
        window.setOpaque(true);
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(true);
        window.setHidesOnDeactivate(false);
        // Above the menu bar and the Dock, on every Space.
        window.setLevel(objc2_app_kit::NSMainMenuWindowLevel + 2);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        let view = NSView::initWithFrame(NSView::alloc(mtm), CGRect::new(Default::default(), frame.size));
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setContentsGravity(unsafe { kCAGravityResizeAspect });
            let black = objc2_core_graphics::CGColor::new_generic_rgb(0.0, 0.0, 0.0, 1.0);
            layer.setBackgroundColor(Some(&black));
        }
        window.setContentView(Some(&view));
        window.setFrame_display(frame, true);
        window.orderFrontRegardless();
        Out { screen_id, window, view, shown: true }
    }

    /// Keep the window on its display, and hidden while that display is gone
    /// (macOS would otherwise move it onto the main screen).
    fn follow(&mut self, mtm: MainThreadMarker) {
        match all_screens(mtm).into_iter().find(|(_, i)| i.id == self.screen_id) {
            Some((s, _)) => {
                let f = s.frame();
                if self.window.frame() != f {
                    self.window.setFrame_display(f, true);
                }
                if !self.shown {
                    self.window.orderFrontRegardless();
                    self.shown = true;
                }
            }
            None => {
                if self.shown {
                    self.window.orderOut(None);
                    self.shown = false;
                }
            }
        }
    }

    fn set(&self, image: &CGImage) {
        if let Some(layer) = self.view.layer() {
            let obj: &objc2::runtime::AnyObject = unsafe { &*(image as *const CGImage as *const objc2::runtime::AnyObject) };
            unsafe { layer.setContents(Some(obj)) };
        }
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        self.window.orderOut(None);
        self.window.close();
    }
}

struct Images {
    fill: CFRetained<CGImage>,
    key: Option<CFRetained<CGImage>>,
}

// CGImages are immutable and safe to hand between threads.
unsafe impl Send for Images {}

struct Shared {
    windows: MainThreadBound<RefCell<(Out, Option<Out>)>>,
    pending: Mutex<Option<Images>>,
    scheduled: AtomicBool,
}

/// A feed shown full screen on one display (and its key on another).
pub struct DisplayOutput {
    shared: Option<Arc<Shared>>,
    space: CFRetained<CGColorSpace>,
    width: usize,
    height: usize,
}

unsafe impl Send for DisplayOutput {}

impl DisplayOutput {
    pub fn open(screen: &str, key_screen: &str, width: u32, height: u32) -> Result<DisplayOutput, String> {
        let (screen, key_screen) = (screen.to_string(), key_screen.to_string());
        let windows = run_on_main(move |mtm| -> Result<MainThreadBound<RefCell<(Out, Option<Out>)>>, String> {
            let (s, info) = find(mtm, &screen).ok_or_else(|| {
                if screen.is_empty() {
                    "Connect a second display (or an HDMI output) to use as a video output.".to_string()
                } else {
                    "That display isn't connected.".to_string()
                }
            })?;
            let fill = Out::new(mtm, &s, info.id.clone());
            let key = if key_screen.is_empty() {
                None
            } else {
                let (k, kinfo) = find(mtm, &key_screen).ok_or("The key display isn't connected.")?;
                if kinfo.id == info.id {
                    return Err("Pick a different display for the key.".into());
                }
                Some(Out::new(mtm, &k, kinfo.id))
            };
            Ok(MainThreadBound::new(RefCell::new((fill, key)), mtm))
        })?;
        let space = CGColorSpace::new_device_rgb().ok_or("no color space")?;
        Ok(DisplayOutput {
            shared: Some(Arc::new(Shared { windows, pending: Mutex::new(None), scheduled: AtomicBool::new(false) })),
            space,
            width: width as usize,
            height: height as usize,
        })
    }

    fn image(&self, bgra: &[u8], stride: usize) -> Option<CFRetained<CGImage>> {
        let data = CFData::from_bytes(&bgra[..stride * self.height]);
        let provider = CGDataProvider::with_cf_data(Some(&data))?;
        let info = CGBitmapInfo(CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0);
        unsafe {
            CGImage::new(
                self.width,
                self.height,
                8,
                32,
                stride,
                Some(&self.space),
                info,
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
    }

    /// Show a frame (BGRA, opaque) and its key. Never blocks: if the main
    /// thread is behind, only the newest frame is shown.
    pub fn show(&mut self, fill: &[u8], key: Option<&[u8]>, stride: usize) {
        let Some(shared) = self.shared.clone() else { return };
        let Some(fill) = self.image(fill, stride) else { return };
        let key = key.and_then(|k| self.image(k, stride));
        *shared.pending.lock().unwrap() = Some(Images { fill, key });
        if shared.scheduled.swap(true, Ordering::SeqCst) {
            return;
        }
        DispatchQueue::main().exec_async(move || {
            shared.scheduled.store(false, Ordering::SeqCst);
            let Some(images) = shared.pending.lock().unwrap().take() else { return };
            let mtm = MainThreadMarker::new().expect("main thread");
            let cell = shared.windows.get(mtm);
            let mut w = cell.borrow_mut();
            w.0.follow(mtm);
            w.0.set(&images.fill);
            if let (Some(k), Some(img)) = (w.1.as_mut(), images.key.as_ref()) {
                k.follow(mtm);
                k.set(img);
            }
        });
    }
}

impl Drop for DisplayOutput {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.take() {
            // Close the windows on the main thread.
            run_on_main(move |_| drop(shared));
        }
    }
}
