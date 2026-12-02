//! Measures ways of capturing a web page with transparency on this Mac:
//! WKWebView snapshots with the window visible, behind the desktop, and off
//! screen, and whether the page keeps animating in each case. Prints JSON and
//! writes sample PNGs to the folder given as the first argument.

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
    use dispatch2::run_on_main;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Sel};
    use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSBitmapImageFileType, NSBitmapImageRep, NSColor,
        NSImage, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
    use objc2_foundation::{ns_string, NSDictionary, NSError, NSNumber, NSObjectNSKeyValueCoding, NSString};
    use objc2_web_kit::{WKSnapshotConfiguration, WKWebView, WKWebViewConfiguration};
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const W: f64 = 1920.0;
    const H: f64 = 1080.0;

    const PAGE: &str = r#"<!doctype html><html><head><style>
html,body{margin:0;background:transparent;width:1920px;height:1080px;overflow:hidden}
#css{position:absolute;top:100px;left:0;width:100px;height:100px;background:#ff0000;animation:move 2s linear infinite}
@keyframes move{from{transform:translateX(0)}to{transform:translateX(1700px)}}
#js{position:absolute;top:300px;left:0;width:100px;height:100px;background:#00ff00}
#half{position:absolute;top:500px;left:100px;width:200px;height:100px;background:rgba(0,0,255,.5)}
#txt{position:absolute;top:700px;left:50px;font:bold 80px sans-serif;color:#fff}
</style></head><body><div id=css></div><div id=js></div><div id=half></div><div id=txt></div>
<script>
window.__raf=0;const t0=performance.now();
function f(t){window.__raf++;const x=((t-t0)%2000)/2000*1700;
document.getElementById('js').style.transform='translateX('+x+'px)';
document.getElementById('txt').textContent=window.__raf;requestAnimationFrame(f);}
requestAnimationFrame(f);
</script></body></html>"#;

    thread_local! {
        static STATE: RefCell<Option<(Retained<NSWindow>, Retained<WKWebView>)>> = const { RefCell::new(None) };
    }

    #[derive(Clone, Copy, Debug)]
    enum Placement {
        Visible,
        BelowDesktop,
        Offscreen,
        OffscreenNoOcclusion,
    }

    fn setup(mtm: MainThreadMarker, placement: Placement) {
        unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(W, H));
            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config);
            web.setValue_forKey(Some(&NSNumber::new_bool(false)), ns_string!("drawsBackground"));
            if let Placement::OffscreenNoOcclusion = placement {
                let s: Sel = sel!(_setWindowOcclusionDetectionEnabled:);
                let responds: bool = msg_send![&web, respondsToSelector: s];
                println!("\"occlusion_spi\": {responds},");
                if responds {
                    let _: () = msg_send![&web, _setWindowOcclusionDetectionEnabled: false];
                }
            }
            let origin = match placement {
                Placement::Offscreen | Placement::OffscreenNoOcclusion => CGPoint::new(-6000.0, -6000.0),
                _ => CGPoint::new(0.0, 0.0),
            };
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                CGRect::new(origin, CGSize::new(W, H)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setIgnoresMouseEvents(true);
            window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary);
            if let Placement::BelowDesktop = placement {
                window.setLevel((CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) - 1) as isize);
            }
            window.setContentView(Some(&web));
            window.setFrameOrigin(origin);
            window.orderFrontRegardless();
            web.loadHTMLString_baseURL(&NSString::from_str(PAGE), None);
            STATE.with(|s| *s.borrow_mut() = Some((window, web)));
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

    fn eval_number(js: &'static str) -> f64 {
        let (tx, rx) = mpsc::channel();
        run_on_main(move |_| {
            STATE.with(|s| {
                let s = s.borrow();
                let (_, web) = s.as_ref().unwrap();
                let block = RcBlock::new(move |v: *mut AnyObject, _e: *mut NSError| {
                    let n = if v.is_null() { -1.0 } else { unsafe { msg_send![v, doubleValue] } };
                    let _ = tx.send(n);
                });
                unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(js), Some(&block)) };
            })
        });
        rx.recv_timeout(Duration::from_secs(5)).unwrap_or(-2.0)
    }

    struct Shot {
        ms: f64,
        width: usize,
        height: usize,
        css_x: Option<usize>,
        js_x: Option<usize>,
        alpha_clear: u8,
        half: [u8; 4],
        png: Option<Vec<u8>>,
    }

    fn find_x(px: &[u8], w: usize, row: usize, want: [bool; 3]) -> Option<usize> {
        (0..w).find(|&x| {
            let i = (row * w + x) * 4;
            let p = &px[i..i + 4];
            p[3] > 200 && (p[0] > 200) == want[0] && (p[1] > 200) == want[1] && (p[2] > 200) == want[2]
        })
    }

    fn snapshot(after_updates: bool, keep_png: bool) -> Option<Shot> {
        let (tx, rx) = mpsc::channel();
        let t0 = Instant::now();
        run_on_main(move |mtm| {
            STATE.with(|s| {
                let s = s.borrow();
                let (_, web) = s.as_ref().unwrap();
                unsafe {
                    let config = WKSnapshotConfiguration::new(mtm);
                    config.setAfterScreenUpdates(after_updates);
                    let block = RcBlock::new(move |img: *mut NSImage, err: *mut NSError| {
                        if img.is_null() {
                            let msg = if err.is_null() { "no image".to_string() } else { (*err).localizedDescription().to_string() };
                            eprintln!("snapshot failed: {msg}");
                            let _ = tx.send(None);
                            return;
                        }
                        let img = &*img;
                        // Read the pixels back as RGBA.
                        let Some(tiff) = img.TIFFRepresentation() else {
                            let _ = tx.send(None);
                            return;
                        };
                        let Some(rep) = NSBitmapImageRep::imageRepWithData(&tiff) else {
                            let _ = tx.send(None);
                            return;
                        };
                        let (w, h) = (rep.pixelsWide() as usize, rep.pixelsHigh() as usize);
                        let spp = rep.samplesPerPixel() as usize;
                        let bpr = rep.bytesPerRow() as usize;
                        let data = rep.bitmapData();
                        let mut px = vec![0u8; w * h * 4];
                        for y in 0..h {
                            for x in 0..w {
                                let src = data.add(y * bpr + x * spp);
                                for c in 0..spp.min(4) {
                                    px[(y * w + x) * 4 + c] = *src.add(c);
                                }
                                if spp == 3 {
                                    px[(y * w + x) * 4 + 3] = 255;
                                }
                            }
                        }
                        let png = if keep_png {
                            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()).map(|d| d.to_vec())
                        } else {
                            None
                        };
                        let _ = tx.send(Some((w, h, px, png)));
                    });
                    web.takeSnapshotWithConfiguration_completionHandler(Some(&config), &block);
                }
            })
        });
        let (w, h, px, png) = rx.recv_timeout(Duration::from_secs(10)).ok()??;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let sy = h as f64 / H;
        let row = |y: f64| ((y * sy) as usize).min(h - 1);
        let sx = w as f64 / W;
        let half_i = (row(550.0) * w + (200.0 * sx) as usize) * 4;
        Some(Shot {
            ms,
            width: w,
            height: h,
            css_x: find_x(&px, w, row(150.0), [true, false, false]).map(|x| (x as f64 / sx) as usize),
            js_x: find_x(&px, w, row(350.0), [false, true, false]).map(|x| (x as f64 / sx) as usize),
            alpha_clear: px[(row(1000.0) * w + (1800.0 * sx) as usize) * 4 + 3],
            half: [px[half_i], px[half_i + 1], px[half_i + 2], px[half_i + 3]],
            png,
        })
    }

    fn probe(placement: Placement, out: &str) {
        run_on_main(move |mtm| setup(mtm, placement));
        std::thread::sleep(Duration::from_secs(3));
        let r0 = eval_number("window.__raf");
        std::thread::sleep(Duration::from_secs(2));
        let r1 = eval_number("window.__raf");
        println!("\"{placement:?}\": {{\"raf_per_sec\": {:.1},", (r1 - r0) / 2.0);
        for after in [true, false] {
            let mut times = Vec::new();
            let mut xs = Vec::new();
            let mut last = None;
            for i in 0..30 {
                match snapshot(after, i == 0 || i == 15) {
                    Some(s) => {
                        times.push(s.ms);
                        xs.push((s.css_x, s.js_x));
                        if let Some(png) = &s.png {
                            let _ = std::fs::write(format!("{out}/{placement:?}-after{after}-{i}.png"), png);
                        }
                        last = Some(s);
                    }
                    None => break,
                }
            }
            times.sort_by(|a, b| a.total_cmp(b));
            let med = times.get(times.len() / 2).copied().unwrap_or(-1.0);
            let max = times.last().copied().unwrap_or(-1.0);
            let moved_css = xs.windows(2).filter(|w| w[0].0 != w[1].0).count();
            let moved_js = xs.windows(2).filter(|w| w[0].1 != w[1].1).count();
            let (size, clear, half) = last.map(|s| (format!("{}x{}", s.width, s.height), s.alpha_clear, s.half)).unwrap_or_default();
            println!(
                "  \"after_updates_{after}\": {{\"shots\": {}, \"median_ms\": {med:.1}, \"max_ms\": {max:.1}, \"size\": \"{size}\", \"css_box_moved\": {moved_css}, \"js_box_moved\": {moved_js}, \"clear_alpha\": {clear}, \"half_blue\": {half:?}, \"xs\": \"{:?}\"}},",
                times.len(),
                &xs[..xs.len().min(8)]
            );
        }
        println!("  \"done\": true}},");
        teardown();
    }

    pub fn main() {
        let out = std::env::args().nth(1).unwrap_or_else(|| "/tmp/web-probe".into());
        let _ = std::fs::create_dir_all(&out);
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        if let Some(screen) = NSScreen::mainScreen(mtm) {
            let f = screen.frame();
            println!("{{\"screen\": \"{}x{} @{}\",", f.size.width, f.size.height, screen.backingScaleFactor());
        }
        std::thread::spawn(move || {
            for p in [Placement::Visible, Placement::BelowDesktop, Placement::Offscreen, Placement::OffscreenNoOcclusion] {
                probe(p, &out);
            }
            // ScreenCaptureKit: does this process have permission?
            let (tx, rx) = mpsc::channel();
            run_on_main(move |_| unsafe {
                let block = RcBlock::new(move |c: *mut objc2_screen_capture_kit::SCShareableContent, e: *mut NSError| {
                    let msg = if c.is_null() {
                        if e.is_null() { "no content".to_string() } else { (*e).localizedDescription().to_string() }
                    } else {
                        "ok".to_string()
                    };
                    let _ = tx.send(msg);
                });
                objc2_screen_capture_kit::SCShareableContent::getShareableContentWithCompletionHandler(&block);
            });
            let sck = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| "timed out".into());
            println!("\"screencapturekit\": {sck:?}}}");
            std::process::exit(0);
        });
        app.run();
    }
}
