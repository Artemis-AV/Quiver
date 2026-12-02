//! Web overlays: a page rendered by the Mac's own web view in a transparent
//! window kept behind the desktop, captured with transparency at the feed's
//! frame rate.
//!
//! Snapshots are painted in software, which doesn't see animations the GPU
//! runs (CSS animations and transitions), so a small script steps those
//! animations from the page instead. It also notes when the page changed, so
//! a page that isn't moving costs nothing.

use dispatch2::{run_on_main, MainThreadBound};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSImage, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace, CGImage, CGWindowLevelForKey, CGWindowLevelKey};
use objc2_foundation::{
    ns_string, NSError, NSHTTPURLResponse, NSNumber, NSObjectNSKeyValueCoding, NSObjectProtocol, NSString, NSURLRequest, NSURL,
};
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKNavigation, WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKSnapshotConfiguration,
    WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use studio_render::WebFrame;

/// Steps CSS animations and transitions from script (so snapshots see them)
/// and marks the page dirty whenever anything changes.
pub const PAGE_SCRIPT: &str = r#"(() => {
  if (window.__overlayStudio) return;
  const os = window.__overlayStudio = { dirty: true };
  new MutationObserver(() => { os.dirty = true; }).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  let last = performance.now();
  const step = (now) => {
    const dt = now - last; last = now;
    for (const a of document.getAnimations()) {
      if (a.playState === 'running') { a.pause(); a.__os = true; }
      if (a.__os && a.playState === 'paused') {
        const t = (a.currentTime || 0) + dt * (a.playbackRate || 1);
        const end = a.effect ? a.effect.getComputedTiming().endTime : Infinity;
        if (end !== Infinity && t >= end) { a.__os = false; a.finish(); } else { a.currentTime = t; }
        os.dirty = true;
      }
    }
    if (document.querySelector('canvas, video')) os.dirty = true;
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
})();"#;

const TAKE_DIRTY: &str = "(() => { const o = window.__overlayStudio; const d = !o || o.dirty; if (o) o.dirty = false; return d ? 1 : 0; })()";

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bpc: usize, bpr: usize, space: *const c_void, info: u32) -> *mut c_void;
    fn CGContextDrawImage(c: *mut c_void, rect: CGRect, image: *const c_void);
    fn CGContextRelease(c: *mut c_void);
}

/// How the page is loading, shared by the web view's delegate (main thread)
/// and the capture thread.
#[derive(Default)]
struct Loading {
    status: Mutex<String>,
    /// When to load the page again after it failed.
    retry_at: Mutex<Option<Instant>>,
    failures: std::sync::atomic::AtomicU32,
}

impl Loading {
    fn failed(&self, why: String) {
        let n = self.failures.fetch_add(1, Ordering::SeqCst);
        let wait = Duration::from_secs((2u64 << n.min(4)).min(30));
        *self.status.lock().unwrap() = format!("{why} Trying again in {} s.", wait.as_secs());
        *self.retry_at.lock().unwrap() = Some(Instant::now() + wait);
    }
}

struct Ivars {
    loading: Arc<Loading>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OverlayStudioWebNavigation"]
    #[ivars = Ivars]
    struct Navigation;

    unsafe impl NSObjectProtocol for Navigation {}

    unsafe impl WKNavigationDelegate for Navigation {
        /// An error page (404, 500…) never goes on air: keep what was showing
        /// (nothing, the first time) and try again.
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(&self, _web: &WKWebView, response: &WKNavigationResponse, handler: &block2::DynBlock<dyn Fn(WKNavigationResponsePolicy)>) {
            let code = unsafe {
                if response.isForMainFrame() {
                    response.response().downcast::<NSHTTPURLResponse>().map(|r| r.statusCode()).unwrap_or(0)
                } else {
                    0
                }
            };
            if code >= 400 {
                self.ivars().loading.failed(format!("The page answered {code}."));
                handler.call((WKNavigationResponsePolicy::Cancel,));
            } else {
                handler.call((WKNavigationResponsePolicy::Allow,));
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, _web: &WKWebView, _nav: Option<&WKNavigation>) {
            let l = &self.ivars().loading;
            l.failures.store(0, Ordering::SeqCst);
            *l.status.lock().unwrap() = "Showing".into();
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, _web: &WKWebView, _nav: Option<&WKNavigation>, error: &NSError) {
            if !cancelled(error) {
                self.ivars().loading.failed(format!("Couldn't load the page: {}.", error.localizedDescription()));
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(&self, _web: &WKWebView, _nav: Option<&WKNavigation>, error: &NSError) {
            if !cancelled(error) {
                self.ivars().loading.failed(format!("Couldn't load the page: {}.", error.localizedDescription()));
            }
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, web: &WKWebView) {
            *self.ivars().loading.status.lock().unwrap() = "The page stopped; reloading.".into();
            unsafe { web.reload() };
        }
    }
);

/// Our own cancel (of an error page), or a load replaced by the next one.
fn cancelled(error: &NSError) -> bool {
    let domain = error.domain().to_string();
    (domain == "NSURLErrorDomain" && error.code() == -999) || (domain == "WebKitErrorDomain" && error.code() == 102)
}

struct Objects {
    window: Retained<NSWindow>,
    web: Retained<WKWebView>,
    _nav: Retained<Navigation>,
    scale: f64,
    url: String,
}

impl Objects {
    fn load(&self) -> Result<(), String> {
        unsafe {
            let u = NSURL::URLWithString(&NSString::from_str(&self.url)).ok_or("That address isn't valid.")?;
            if self.url.starts_with("file://") {
                let dir = u.URLByDeletingLastPathComponent().unwrap_or_else(|| u.clone());
                self.web.loadFileURL_allowingReadAccessToURL(&u, &dir);
            } else {
                self.web.loadRequest(&NSURLRequest::requestWithURL(&u));
            }
        }
        Ok(())
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        unsafe { self.web.setNavigationDelegate(None) };
        self.window.orderOut(None);
        self.window.close();
    }
}

struct Shared {
    objects: MainThreadBound<RefCell<Option<Objects>>>,
    stop: AtomicBool,
    latest: Mutex<Option<(u64, Arc<WebFrame>)>>,
    loading: Arc<Loading>,
}

pub struct WebLayer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

struct SendImage(CFRetained<CGImage>);
unsafe impl Send for SendImage {}

fn create(mtm: MainThreadMarker, url: &str, width: u32, height: u32, loading: Arc<Loading>) -> Result<Objects, String> {
    let (w, h) = (width as f64, height as f64);
    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::All);
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(PAGE_SCRIPT),
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
        );
        config.userContentController().addUserScript(&script);
        let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w, h));
        let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config);
        web.setValue_forKey(Some(&NSNumber::new_bool(false)), ns_string!("drawsBackground"));
        // Keep animating while hidden (WebKit pauses pages it thinks nobody sees).
        let spi = sel!(_setWindowOcclusionDetectionEnabled:);
        let responds: bool = msg_send![&web, respondsToSelector: spi];
        if responds {
            let _: () = msg_send![&web, _setWindowOcclusionDetectionEnabled: false];
        }
        let nav = Navigation::alloc(mtm).set_ivars(Ivars { loading });
        let nav: Retained<Navigation> = msg_send![super(nav), init];
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*nav)));

        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window.setOpaque(false);
        window.setHasShadow(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setIgnoresMouseEvents(true);
        window.setExcludedFromWindowsMenu(true);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle,
        );
        // Behind the desktop picture: drawn, but never in the way.
        window.setLevel((CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) - 1) as isize);
        window.setContentView(Some(&web));
        window.setFrameOrigin(CGPoint::new(0.0, 0.0));
        window.orderFrontRegardless();

        let scale = NSScreen::mainScreen(mtm).map(|s| s.backingScaleFactor()).unwrap_or(1.0);
        let objects = Objects { window, web, _nav: nav, scale, url: url.to_string() };
        objects.load()?;
        Ok(objects)
    }
}

impl WebLayer {
    pub fn open(url: &str, width: u32, height: u32, fps: f64) -> Result<WebLayer, String> {
        let loading = Arc::new(Loading { status: Mutex::new("Loading".to_string()), ..Default::default() });
        let (u, l) = (url.to_string(), loading.clone());
        let objects = run_on_main(move |mtm| -> Result<MainThreadBound<RefCell<Option<Objects>>>, String> {
            let o = create(mtm, &u, width, height, l)?;
            Ok(MainThreadBound::new(RefCell::new(Some(o)), mtm))
        })?;
        let shared = Arc::new(Shared { objects, stop: AtomicBool::new(false), latest: Mutex::new(None), loading });
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("web layer".into())
            .spawn(move || capture(sh, width, height, fps))
            .map_err(|e| e.to_string())?;
        Ok(WebLayer { shared, thread: Some(thread) })
    }

    pub fn latest(&self) -> Option<(u64, Arc<WebFrame>)> {
        self.shared.latest.lock().unwrap().clone()
    }

    pub fn status(&self) -> String {
        self.shared.loading.status.lock().unwrap().clone()
    }
}

impl Drop for WebLayer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let sh = self.shared.clone();
        run_on_main(move |mtm| {
            sh.objects.get(mtm).borrow_mut().take();
        });
    }
}

/// Ask the page whether it changed since last time.
fn take_dirty(sh: &Arc<Shared>) -> bool {
    let (tx, rx) = mpsc::channel::<bool>();
    let s = sh.clone();
    run_on_main(move |mtm| {
        let cell = s.objects.get(mtm).borrow();
        let Some(o) = cell.as_ref() else { return };
        let block = block2::RcBlock::new(move |v: *mut AnyObject, _e: *mut NSError| {
            let d = if v.is_null() {
                true
            } else {
                let n: i32 = unsafe { msg_send![v, intValue] };
                n != 0
            };
            let _ = tx.send(d);
        });
        unsafe { o.web.evaluateJavaScript_completionHandler(&NSString::from_str(TAKE_DIRTY), Some(&block)) };
    });
    rx.recv_timeout(Duration::from_millis(500)).unwrap_or(true)
}

fn snapshot(sh: &Arc<Shared>, width: u32) -> Option<SendImage> {
    let (tx, rx) = mpsc::channel::<Option<SendImage>>();
    let s = sh.clone();
    run_on_main(move |mtm| {
        let cell = s.objects.get(mtm).borrow();
        let Some(o) = cell.as_ref() else { return };
        unsafe {
            let config = WKSnapshotConfiguration::new(mtm);
            config.setAfterScreenUpdates(false);
            // Points: on a Retina screen, half the width gives the full pixels.
            config.setSnapshotWidth(Some(&NSNumber::new_f64(width as f64 / o.scale)));
            let block = block2::RcBlock::new(move |img: *mut NSImage, _e: *mut NSError| {
                let image = (!img.is_null())
                    .then(|| (*img).CGImageForProposedRect_context_hints(std::ptr::null_mut(), None, None))
                    .flatten()
                    .map(|cg| SendImage(CFRetained::from(&*cg)));
                let _ = tx.send(image);
            });
            o.web.takeSnapshotWithConfiguration_completionHandler(Some(&config), &block);
        }
    });
    rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
}

/// Draw a captured image into premultiplied RGBA at the feed's size.
fn to_rgba(image: &SendImage, width: u32, height: u32, space: &CGColorSpace) -> Option<WebFrame> {
    let (w, h) = (width as usize, height as usize);
    let mut rgba = vec![0u8; w * h * 4];
    unsafe {
        // Premultiplied last, big-endian: bytes R G B A.
        let ctx = CGBitmapContextCreate(rgba.as_mut_ptr() as *mut c_void, w, h, 8, w * 4, space as *const CGColorSpace as *const c_void, 1 | (4 << 12));
        if ctx.is_null() {
            return None;
        }
        let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
        CGContextDrawImage(ctx, rect, &*image.0 as *const CGImage as *const c_void);
        CGContextRelease(ctx);
    }
    Some(WebFrame { width, height, rgba })
}

fn capture(sh: Arc<Shared>, width: u32, height: u32, fps: f64) {
    // Fast cores for the capture thread (it paces a live video layer).
    extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    unsafe { pthread_set_qos_class_self_np(0x21, 0) };
    let period = Duration::from_secs_f64(1.0 / fps.clamp(1.0, 60.0));
    let Some(space) = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })) else { return };
    let mut serial = 0u64;
    let mut settle = 0u32;
    let mut last = Instant::now() - Duration::from_secs(10);
    while !sh.stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        // Load a page that failed again, when it's time.
        let due = sh.loading.retry_at.lock().unwrap().is_some_and(|t| Instant::now() >= t);
        if due {
            *sh.loading.retry_at.lock().unwrap() = None;
            *sh.loading.status.lock().unwrap() = "Loading".into();
            let s = sh.clone();
            run_on_main(move |mtm| {
                if let Some(o) = s.objects.get(mtm).borrow().as_ref() {
                    let _ = o.load();
                }
            });
        }
        // A change shows up in the snapshot a frame or two later, so keep
        // capturing for a few frames after the page last changed.
        if take_dirty(&sh) {
            settle = 3;
        }
        if settle > 0 || last.elapsed() >= Duration::from_secs(1) {
            settle = settle.saturating_sub(1);
            if let Some(img) = snapshot(&sh, width) {
                if let Some(frame) = to_rgba(&img, width, height, &space) {
                    serial += 1;
                    *sh.latest.lock().unwrap() = Some((serial, Arc::new(frame)));
                    last = Instant::now();
                }
            }
        }
        let next = started + period;
        while !sh.stop.load(Ordering::SeqCst) && Instant::now() < next {
            std::thread::sleep((next - Instant::now()).min(Duration::from_millis(20)));
        }
    }
}
