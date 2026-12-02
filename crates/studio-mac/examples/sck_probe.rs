//! Second probe: capture a transparent web page's window with ScreenCaptureKit
//! while it sits behind the desktop, and try snapshots with CSS animations
//! driven from script. Prints JSON lines.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(target_os = "macos")]
mod mac {
    use block2::RcBlock;
    use dispatch2::{run_on_main, DispatchQueue, DispatchRetained};
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSBitmapImageRep, NSColor, NSImage, NSScreen, NSWindow,
        NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
    use objc2_core_media::{CMSampleBuffer, CMTime};
    use objc2_core_video::{
        kCVPixelFormatType_32BGRA, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
        CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    };
    use objc2_foundation::{ns_string, NSError, NSNumber, NSObjectNSKeyValueCoding, NSObjectProtocol, NSString};
    use objc2_screen_capture_kit::{
        SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamOutput, SCStreamOutputType, SCWindow,
    };
    use objc2_web_kit::{WKSnapshotConfiguration, WKWebView, WKWebViewConfiguration};
    use std::cell::RefCell;
    use std::sync::{mpsc, Mutex};
    use std::time::{Duration, Instant};

    const W: f64 = 1920.0;
    const H: f64 = 1080.0;

    const PAGE: &str = r#"<!doctype html><html><head><style>
html,body{margin:0;background:transparent;width:1920px;height:1080px;overflow:hidden}
#css{position:absolute;top:100px;left:0;width:100px;height:100px;background:#ff0000;animation:move 2s linear infinite}
@keyframes move{from{transform:translateX(0)}to{transform:translateX(1700px)}}
#tr{position:absolute;top:300px;left:0;width:100px;height:100px;background:#00ff00;transition:transform 3s linear}
#half{position:absolute;top:500px;left:100px;width:200px;height:100px;background:rgba(0,0,255,.5)}
</style></head><body><div id=css></div><div id=tr></div><div id=half></div>
<script>setTimeout(()=>{document.getElementById('tr').style.transform='translateX(1700px)'},1500)</script>
</body></html>"#;

    /// Pauses CSS animations and transitions and steps them from script, so
    /// a software snapshot sees where they are.
    const SHIM: &str = r#"(()=>{let last=performance.now();const step=now=>{const dt=now-last;last=now;
for(const a of document.getAnimations()){if(a.playState==='running'){a.pause();a.__m=true;}
if(a.__m&&a.playState==='paused'){const t=(a.currentTime||0)+dt*(a.playbackRate||1);
const end=a.effect?a.effect.getComputedTiming().endTime:Infinity;
if(end!==Infinity&&t>=end){a.__m=false;a.finish();}else{a.currentTime=t;}}}
requestAnimationFrame(step);};requestAnimationFrame(step);})();"#;

    thread_local! {
        static STATE: RefCell<Option<(Retained<NSWindow>, Retained<WKWebView>)>> = const { RefCell::new(None) };
    }

    struct Frame {
        at: Instant,
        width: usize,
        height: usize,
        css_x: Option<usize>,
        tr_x: Option<usize>,
        clear: [u8; 4],
        half: [u8; 4],
    }

    struct Ivars {
        tx: Mutex<mpsc::Sender<Frame>>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "OverlayStudioProbeOutput"]
        #[ivars = Ivars]
        struct Output;

        unsafe impl NSObjectProtocol for Output {}

        unsafe impl SCStreamOutput for Output {
            #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
            fn did_output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
                if kind != SCStreamOutputType::Screen {
                    return;
                }
                unsafe {
                    let Some(pb) = sample.image_buffer() else { return };
                    CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(1));
                    let base = CVPixelBufferGetBaseAddress(&pb) as *const u8;
                    let (w, h, bpr) = (CVPixelBufferGetWidth(&pb), CVPixelBufferGetHeight(&pb), CVPixelBufferGetBytesPerRow(&pb));
                    if !base.is_null() && w > 0 && h > 0 {
                        let px = std::slice::from_raw_parts(base, bpr * h);
                        let at = |x: f64, y: f64| -> [u8; 4] {
                            let (x, y) = (((x / W) * w as f64) as usize, ((y / H) * h as f64) as usize);
                            let i = y.min(h - 1) * bpr + x.min(w - 1) * 4;
                            [px[i], px[i + 1], px[i + 2], px[i + 3]]
                        };
                        // BGRA: red is index 2, green index 1.
                        let find = |y: f64, c: usize| {
                            (0..w).find(|&x| {
                                let i = ((y / H) * h as f64) as usize * bpr + x * 4;
                                px[i + 3] > 200 && px[i + c] > 200
                            })
                            .map(|x| (x as f64 / w as f64 * W) as usize)
                        };
                        let f = Frame { at: Instant::now(), width: w, height: h, css_x: find(150.0, 2), tr_x: find(350.0, 1), clear: at(1800.0, 1000.0), half: at(200.0, 550.0) };
                        let _ = self.ivars().tx.lock().unwrap().send(f);
                    }
                    CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags(1));
                }
            }
        }
    );

    fn setup(mtm: MainThreadMarker, scale: f64, shim: bool) -> u32 {
        unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            let (pw, ph) = (W / scale, H / scale);
            let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(pw, ph));
            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config);
            web.setValue_forKey(Some(&NSNumber::new_bool(false)), ns_string!("drawsBackground"));
            web.setPageZoom(1.0 / scale);
            let _: () = msg_send![&web, _setWindowOcclusionDetectionEnabled: false];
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
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle,
            );
            window.setLevel((CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) - 1) as isize);
            window.setContentView(Some(&web));
            window.setFrameOrigin(CGPoint::new(0.0, 0.0));
            window.orderFrontRegardless();
            let html = if shim { PAGE.replace("</body>", &format!("<script>{SHIM}</script></body>")) } else { PAGE.to_string() };
            web.loadHTMLString_baseURL(&NSString::from_str(&html), None);
            let id = window.windowNumber() as u32;
            STATE.with(|s| *s.borrow_mut() = Some((window, web)));
            id
        }
    }

    fn teardown() {
        run_on_main(|_| {
            STATE.with(|s| {
                if let Some((window, _)) = s.borrow_mut().take() {
                    window.orderOut(None);
                    window.close();
                }
            })
        });
    }

    fn summarize(name: &str, frames: &[Frame], secs: f64) {
        let moved = |f: &dyn Fn(&Frame) -> Option<usize>| frames.windows(2).filter(|w| f(&w[0]) != f(&w[1])).count();
        let last = frames.last();
        println!(
            "{{\"{name}\": {{\"frames\": {}, \"fps\": {:.1}, \"size\": \"{}\", \"css_moved\": {}, \"transition_moved\": {}, \"clear\": {:?}, \"half_blue\": {:?}, \"css_xs\": \"{:?}\", \"tr_xs\": \"{:?}\"}}}}",
            frames.len(),
            frames.len() as f64 / secs,
            last.map(|f| format!("{}x{}", f.width, f.height)).unwrap_or_default(),
            moved(&|f| f.css_x),
            moved(&|f| f.tr_x),
            last.map(|f| f.clear),
            last.map(|f| f.half),
            frames.iter().step_by(6).take(10).map(|f| f.css_x).collect::<Vec<_>>(),
            frames.iter().step_by(6).take(10).map(|f| f.tr_x).collect::<Vec<_>>(),
        );
    }

    fn sck(scale: f64) {
        let window_id = run_on_main(move |mtm| setup(mtm, scale, false));
        std::thread::sleep(Duration::from_millis(500));
        // Find our window among the shareable ones.
        let (tx, rx) = mpsc::channel::<Result<Retained<SCWindow>, String>>();
        unsafe {
            let block = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
                if content.is_null() {
                    let msg = if err.is_null() { "no content".into() } else { (*err).localizedDescription().to_string() };
                    let _ = tx.send(Err(msg));
                    return;
                }
                let windows = (*content).windows();
                let found = windows.iter().find(|w| w.windowID() == window_id);
                let _ = tx.send(found.ok_or_else(|| format!("window {window_id} not among {} shareable windows", windows.count())));
            });
            SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &block);
        }
        let window = match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(w)) => w,
            Ok(Err(e)) => {
                println!("{{\"sck_scale_{scale}\": {e:?}}}");
                teardown();
                return;
            }
            Err(_) => {
                println!("{{\"sck_scale_{scale}\": \"timed out finding the window\"}}");
                teardown();
                return;
            }
        };
        let (ftx, frx) = mpsc::channel::<Frame>();
        unsafe {
            let filter = SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window);
            let config = SCStreamConfiguration::new();
            config.setWidth(W as usize);
            config.setHeight(H as usize);
            config.setPixelFormat(kCVPixelFormatType_32BGRA);
            config.setMinimumFrameInterval(CMTime::new(1, 60));
            config.setShowsCursor(false);
            config.setQueueDepth(5);
            config.setIgnoreShadowsSingleWindow(true);
            config.setShouldBeOpaque(false);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, None);
            let output = Output::alloc().set_ivars(Ivars { tx: Mutex::new(ftx) });
            let output: Retained<Output> = msg_send![super(output), init];
            let queue: DispatchRetained<DispatchQueue> = DispatchQueue::new("probe.sck", None);
            if let Err(e) = stream.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*output),
                SCStreamOutputType::Screen,
                Some(&queue),
            ) {
                println!("{{\"sck_scale_{scale}\": \"addStreamOutput: {}\"}}", e.localizedDescription());
                teardown();
                return;
            }
            let (stx, srx) = mpsc::channel::<String>();
            let started = RcBlock::new(move |err: *mut NSError| {
                let _ = stx.send(if err.is_null() { "ok".into() } else { (*err).localizedDescription().to_string() });
            });
            stream.startCaptureWithCompletionHandler(Some(&started));
            let st = srx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| "timed out".into());
            println!("{{\"sck_scale_{scale}_start\": {st:?}}}");
            let t0 = Instant::now();
            let mut frames = Vec::new();
            while t0.elapsed() < Duration::from_secs(5) {
                if let Ok(f) = frx.recv_timeout(Duration::from_millis(200)) {
                    frames.push(f);
                }
            }
            let secs = frames.last().map(|l: &Frame| l.at.duration_since(frames[0].at).as_secs_f64()).unwrap_or(1.0).max(0.001);
            summarize(&format!("sck_scale_{scale}"), &frames, secs);
            stream.stopCaptureWithCompletionHandler(None);
            drop(output);
        }
        teardown();
    }

    fn snapshots_with_shim() {
        run_on_main(|mtm| setup(mtm, 1.0, true));
        std::thread::sleep(Duration::from_millis(1200));
        let mut frames = Vec::new();
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(4) {
            let (tx, rx) = mpsc::channel();
            run_on_main(move |mtm| {
                STATE.with(|s| {
                    let s = s.borrow();
                    let (_, web) = s.as_ref().unwrap();
                    unsafe {
                        let config = WKSnapshotConfiguration::new(mtm);
                        config.setAfterScreenUpdates(false);
                        let block = RcBlock::new(move |img: *mut NSImage, _err: *mut NSError| {
                            if img.is_null() {
                                let _ = tx.send(None);
                                return;
                            }
                            let rep = (*img).TIFFRepresentation().and_then(|t| NSBitmapImageRep::imageRepWithData(&t));
                            let Some(rep) = rep else {
                                let _ = tx.send(None);
                                return;
                            };
                            let (w, h, spp, bpr) = (rep.pixelsWide() as usize, rep.pixelsHigh() as usize, rep.samplesPerPixel() as usize, rep.bytesPerRow() as usize);
                            let data = std::slice::from_raw_parts(rep.bitmapData(), bpr * h);
                            // RGBA here.
                            let find = |y: f64, c: usize| {
                                (0..w).find(|&x| {
                                    let i = ((y / H) * h as f64) as usize * bpr + x * spp;
                                    spp == 4 && data[i + 3] > 200 && data[i + c] > 200
                                })
                                .map(|x| (x as f64 / w as f64 * W) as usize)
                            };
                            let _ = tx.send(Some(Frame { at: Instant::now(), width: w, height: h, css_x: find(150.0, 0), tr_x: find(350.0, 1), clear: [0; 4], half: [0; 4] }));
                        });
                        web.takeSnapshotWithConfiguration_completionHandler(Some(&config), &block);
                    }
                })
            });
            if let Ok(Some(f)) = rx.recv_timeout(Duration::from_secs(5)) {
                frames.push(f);
            }
        }
        let secs = t0.elapsed().as_secs_f64();
        summarize("snapshot_with_shim", &frames, secs);
        teardown();
    }

    pub fn main() {
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let scale = NSScreen::mainScreen(mtm).map(|s| s.backingScaleFactor()).unwrap_or(1.0);
        println!("{{\"backing_scale\": {scale}}}");
        std::thread::spawn(move || {
            sck(1.0);
            sck(2.0);
            snapshots_with_shim();
            std::process::exit(0);
        });
        app.run();
    }
}
