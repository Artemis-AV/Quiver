//! Web overlays and the show's graphics on Windows. Each page is drawn by
//! WebView2 (the Edge engine that comes with Windows 11) into a composition
//! visual with a transparent background, never on screen, and captured with
//! Windows Graphics Capture at the output's frame rate. The capture brings a
//! frame only when the page changed, so a still page costs nothing, and it
//! sees CSS animations as they run (no stepping them from script, as the Mac
//! has to).
//!
//! One thread hosts every page: WebView2 and composition objects belong to
//! the thread that made them and need its message loop. Each page has its
//! own capture thread and Direct3D device.

use crate::com::Moved;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use studio_render::WebFrame;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoreWebView2EnvironmentOptions, CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler, NavigationCompletedEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler,
};
use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, IsIconic, IsWindowVisible, PeekMessageW,
    PostThreadMessageW, RegisterClassW, SetTimer, ShowWindow, TranslateMessage, MSG, PM_NOREMOVE, SM_CXVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOWNOACTIVATE, WM_APP, WM_TIMER, WM_USER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows_numerics::Vector2;

/// Keep pages drawing at full speed though nobody sees them: no occlusion
/// detection, no throttling of hidden pages or their timers.
const BROWSER_ARGS: &str = "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows \
                            --disable-renderer-backgrounding --disable-background-timer-throttling";

/// For the log while pages are new: is the page visible, and is it drawing?
const DIAG_SCRIPT: &str = "(() => { if (window.__osDiag) return; const d = window.__osDiag = { raf: 0, vis: [] }; \
    const tick = () => { d.raf++; requestAnimationFrame(tick); }; requestAnimationFrame(tick); \
    document.addEventListener('visibilitychange', () => d.vis.push(document.visibilityState + '@' + Math.round(performance.now()))); })();";
const DIAG_READ: &str = "JSON.stringify({ v: document.visibilityState, raf: (window.__osDiag || {}).raf, vis: (window.__osDiag || {}).vis, \
    t: Math.round(performance.now()), url: location.pathname })";

fn msg(e: windows::core::Error) -> String {
    let m = e.message().to_string();
    if m.is_empty() {
        format!("{:#010X}", e.code().0)
    } else {
        format!("{m} ({:#010X})", e.code().0)
    }
}

// ---- how a page is loading, shared by the host, its capture thread and the engine ----

#[derive(Default)]
struct Loading {
    status: Mutex<String>,
    /// When to load the page again after it failed.
    retry_at: Mutex<Option<Instant>>,
    failures: AtomicU32,
    /// The page loaded: its frames may go on air. An error page never does.
    showing: AtomicBool,
}

impl Loading {
    fn failed(&self, why: String) {
        self.showing.store(false, Ordering::SeqCst);
        let n = self.failures.fetch_add(1, Ordering::SeqCst);
        let wait = Duration::from_secs((2u64 << n.min(4)).min(30));
        log::info!("web page: {why}");
        *self.status.lock().unwrap() = format!("{why} Trying again in {} s.", wait.as_secs());
        *self.retry_at.lock().unwrap() = Some(Instant::now() + wait);
    }

    fn set(&self, status: impl Into<String>) {
        *self.status.lock().unwrap() = status.into();
    }
}

struct Shared {
    id: u64,
    latest: Mutex<Option<(u64, Arc<WebFrame>)>>,
    loading: Loading,
    stop: AtomicBool,
}

// ---- the host thread ----

type Task = Box<dyn FnOnce() + Send>;

struct Host {
    tasks: Mutex<mpsc::Sender<Task>>,
    thread: u32,
}

impl Host {
    fn post(&self, task: Task) {
        let _ = self.tasks.lock().unwrap().send(task);
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

static HOST: OnceLock<Result<Host, String>> = OnceLock::new();

fn host() -> Result<&'static Host, String> {
    HOST.get_or_init(start_host).as_ref().map_err(|e| e.clone())
}

fn start_host() -> Result<Host, String> {
    let (tx, rx) = mpsc::channel::<Task>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
    std::thread::Builder::new()
        .name("web pages".into())
        .spawn(move || host_thread(rx, ready_tx))
        .map_err(|e| e.to_string())?;
    let thread = ready_rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "The web page host didn't start.".to_string())??;
    Ok(Host { tasks: Mutex::new(tx), thread })
}

enum Env {
    Idle,
    /// Being made; these pages wait for it.
    Starting(Vec<u64>),
    Ready(ICoreWebView2Environment3),
    Failed(String),
}

struct Page {
    hwnd: HWND,
    root: ContainerVisual,
    _target: DesktopWindowTarget,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    session: GraphicsCaptureSession,
    _item: GraphicsCaptureItem,
    shared: Arc<Shared>,
    url: String,
    width: u32,
    height: u32,
}

struct State {
    compositor: Compositor,
    _queue: DispatcherQueueController,
    env: Env,
    pages: HashMap<u64, Page>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

unsafe extern "system" fn page_proc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, m, wp, lp) }
}

fn host_thread(rx: mpsc::Receiver<Task>, ready: mpsc::Sender<Result<u32, String>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    // A message queue for this thread before anyone posts to it.
    let mut m = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    let setup = || -> windows::core::Result<(DispatcherQueueController, Compositor)> {
        let options = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        };
        let queue = unsafe { CreateDispatcherQueueController(options)? };
        Ok((queue, Compositor::new()?))
    };
    let (queue, compositor) = match setup() {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(format!("Windows' compositor didn't start: {}.", msg(e))));
            return;
        }
    };
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(page_proc), hInstance: instance.into(), lpszClassName: w!("OverlayStudioPage"), ..Default::default() };
        RegisterClassW(&class);
    }
    STATE.with(|s| *s.borrow_mut() = Some(State { compositor, _queue: queue, env: Env::Idle, pages: HashMap::new() }));
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    // Every two seconds, make sure no page has been hidden.
    let watchdog = unsafe { SetTimer(None, 0, 2000, None) };
    loop {
        let r = unsafe { GetMessageW(&mut m, None, 0, 0) };
        if r.0 == 0 || r.0 == -1 {
            break;
        }
        if m.message == WM_TIMER && m.hwnd.is_invalid() && m.wParam.0 == watchdog {
            keep_pages_visible();
        }
        unsafe {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // Any message wakes the loop, so a wake-up eaten elsewhere never
        // strands a task.
        while let Ok(task) = rx.try_recv() {
            task();
        }
    }
}

fn user_data_folder() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Overlay Studio").join("Output Pages")
}

/// Make the WebView2 environment the output pages share (its own folder,
/// apart from the app window's).
fn start_env() {
    let folder = user_data_folder();
    let _ = std::fs::create_dir_all(&folder);
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe { options.set_additional_browser_arguments(BROWSER_ARGS.to_string()) };
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|result, env| {
        let outcome = match (result, env) {
            (Ok(()), Some(env)) => env.cast::<ICoreWebView2Environment3>().map_err(msg),
            (Err(e), _) => Err(msg(e)),
            _ => Err("no environment".into()),
        };
        env_ready(outcome);
        Ok(())
    }));
    let started = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(folder.as_os_str()), &options, &handler) };
    if let Err(e) = started {
        env_ready(Err(msg(e)));
    }
}

fn env_ready(outcome: Result<ICoreWebView2Environment3, String>) {
    match &outcome {
        Ok(_) => log::info!("web pages: WebView2 is ready"),
        Err(e) => log::warn!("web pages: WebView2 didn't start: {e}"),
    }
    let waiting = STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let Some(st) = guard.as_mut() else { return Vec::new() };
        let waiting = match std::mem::replace(&mut st.env, Env::Idle) {
            Env::Starting(list) => list,
            _ => Vec::new(),
        };
        st.env = match &outcome {
            Ok(e) => Env::Ready(e.clone()),
            Err(m) => Env::Failed(m.clone()),
        };
        waiting.into_iter().filter_map(|id| st.pages.get(&id).map(|p| (id, p.hwnd, p.shared.clone()))).collect::<Vec<_>>()
    });
    for (id, hwnd, shared) in waiting {
        match &outcome {
            Ok(env) => create_controller(env, hwnd, id, shared),
            Err(m) => shared.loading.set(format!("Web pages need Microsoft Edge WebView2, which didn't start: {m}")),
        }
    }
}

fn create_controller(env: &ICoreWebView2Environment3, hwnd: HWND, id: u64, shared: Arc<Shared>) {
    let sh = shared.clone();
    let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |result, controller| {
        match (result, controller) {
            (Ok(()), Some(c)) => attach(id, c),
            (Err(e), _) => sh.loading.failed(format!("The page couldn't open: {}.", msg(e))),
            _ => sh.loading.failed("The page couldn't open.".into()),
        }
        Ok(())
    }));
    if let Err(e) = unsafe { env.CreateCoreWebView2CompositionController(hwnd, &handler) } {
        shared.loading.failed(format!("The page couldn't open: {}.", msg(e)));
    }
}

/// The page's WebView2 is made: draw it into the page's visual and load it.
fn attach(id: u64, cc: ICoreWebView2CompositionController) {
    let found = STATE.with(|s| {
        s.borrow().as_ref().and_then(|st| st.pages.get(&id).map(|p| (p.root.clone(), p.shared.clone(), p.url.clone(), p.width, p.height)))
    });
    let Some((root, shared, url, w, h)) = found else {
        // Closed meanwhile.
        if let Ok(c) = cc.cast::<ICoreWebView2Controller>() {
            unsafe {
                let _ = c.Close();
            }
        }
        return;
    };
    let setup = || -> windows::core::Result<(ICoreWebView2Controller, ICoreWebView2)> {
        unsafe {
            let controller: ICoreWebView2Controller = cc.cast()?;
            // One CSS pixel per output pixel, whatever the screen's scaling.
            if let Ok(c3) = controller.cast::<ICoreWebView2Controller3>() {
                let _ = c3.SetShouldDetectMonitorScaleChanges(false);
                let _ = c3.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS);
                let _ = c3.SetRasterizationScale(1.0);
            }
            controller.SetBounds(RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 })?;
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
            }
            cc.SetRootVisualTarget(&root.cast::<windows::core::IUnknown>()?)?;
            controller.SetIsVisible(true)?;
            let webview = controller.CoreWebView2()?;
            // Pages never make a sound or pop anything up.
            if let Ok(w8) = webview.cast::<ICoreWebView2_8>() {
                let _ = w8.SetIsMuted(true);
            }
            let settings = webview.Settings()?;
            let _ = settings.SetAreDefaultScriptDialogsEnabled(false);
            let _ = settings.SetAreDefaultContextMenusEnabled(false);
            let _ = settings.SetIsStatusBarEnabled(false);

            let sh = shared.clone();
            let done = NavigationCompletedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut ok = BOOL::default();
                let _ = args.IsSuccess(&mut ok);
                let code = args
                    .cast::<ICoreWebView2NavigationCompletedEventArgs2>()
                    .ok()
                    .and_then(|a| {
                        let mut c = 0i32;
                        a.HttpStatusCode(&mut c).ok().map(|_| c)
                    })
                    .unwrap_or(0);
                log::info!("web page {}: navigation done, success {}, HTTP {code}", sh.id, ok.as_bool());
                if code >= 400 {
                    sh.loading.failed(format!("The page answered {code}."));
                } else if ok.as_bool() {
                    sh.loading.failures.store(0, Ordering::SeqCst);
                    sh.loading.set("Showing");
                    sh.loading.showing.store(true, Ordering::SeqCst);
                } else {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    let _ = args.WebErrorStatus(&mut status);
                    // A load replaced by the next one isn't a failure.
                    if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                        sh.loading.failed(format!("Couldn't load the page (error {}).", status.0));
                    }
                }
                Ok(())
            }));
            let mut token = 0i64;
            webview.add_NavigationCompleted(&done, &mut token)?;

            let sh = shared.clone();
            let crashed = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(a) = &args {
                    let _ = a.ProcessFailedKind(&mut kind);
                }
                log::warn!("web page {}: a WebView2 process stopped (kind {})", sh.id, kind.0);
                sh.loading.showing.store(false, Ordering::SeqCst);
                sh.loading.set("The page stopped; reloading.");
                if let Some(wv) = sender {
                    let _ = wv.Reload();
                }
                Ok(())
            }));
            webview.add_ProcessFailed(&crashed, &mut token)?;

            let popups = NewWindowRequestedEventHandler::create(Box::new(|_sender, args| {
                if let Some(a) = args {
                    let _ = a.SetHandled(true);
                }
                Ok(())
            }));
            webview.add_NewWindowRequested(&popups, &mut token)?;

            let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_r, _id| Ok(())));
            let _ = webview.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(DIAG_SCRIPT), &added);
            webview.Navigate(&HSTRING::from(url.as_str()))?;
            Ok((controller, webview))
        }
    };
    match setup() {
        Ok((controller, webview)) => STATE.with(|s| {
            if let Some(p) = s.borrow_mut().as_mut().and_then(|st| st.pages.get_mut(&id)) {
                p.controller = Some(controller);
                p.webview = Some(webview);
            }
        }),
        Err(e) => shared.loading.failed(format!("The page couldn't open: {}.", msg(e))),
    }
}

/// A Direct3D device for one page's capture (the graphics card, or
/// Windows' software one when there's none).
fn make_device() -> Result<(ID3D11Device, ID3D11DeviceContext, IDirect3DDevice), String> {
    let mut last = String::new();
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let (mut device, mut context) = (None, None);
        let made = unsafe {
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        match (made, device, context) {
            (Ok(()), Some(d), Some(c)) => {
                if let Ok(mt) = d.cast::<ID3D11Multithread>() {
                    unsafe {
                        let _ = mt.SetMultithreadProtected(true);
                    }
                }
                let dxgi: IDXGIDevice = d.cast().map_err(msg)?;
                let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }.map_err(msg)?;
                let winrt: IDirect3DDevice = inspectable.cast().map_err(msg)?;
                return Ok((d, c, winrt));
            }
            (Err(e), _, _) => last = msg(e),
            _ => {}
        }
    }
    Err(format!("No Direct3D for web pages: {last}."))
}

struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
}

/// On the host: a page's window, visual and capture; its WebView2 follows
/// once the environment is ready.
fn create_page(shared: Arc<Shared>, url: String, w: u32, h: u32) -> Result<Moved<Capture>, String> {
    let made = STATE.with(|s| -> Result<(Capture, Option<(ICoreWebView2Environment3, HWND)>, bool), String> {
        let mut guard = s.borrow_mut();
        let st = guard.as_mut().ok_or("The web page host stopped.")?;
        // The page's window sits past the right edge of every screen: shown
        // (so its visual is drawn and can be captured), but never seen.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).map_err(msg)?;
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) + 400;
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("OverlayStudioPage"),
                w!("Overlay Studio page"),
                WS_POPUP,
                x,
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                w as i32,
                h as i32,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .map_err(msg)?
        };
        let root = st.compositor.CreateContainerVisual().map_err(msg)?;
        root.SetSize(Vector2 { X: w as f32, Y: h as f32 }).map_err(msg)?;
        let interop: ICompositorDesktopInterop = st.compositor.cast().map_err(msg)?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false) }.map_err(msg)?;
        target.SetRoot(&root.cast::<Visual>().map_err(msg)?).map_err(msg)?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let (device, context, winrt) = make_device()?;
        let item = GraphicsCaptureItem::CreateFromVisual(&root.cast::<Visual>().map_err(msg)?).map_err(msg)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            SizeInt32 { Width: w as i32, Height: h as i32 },
        )
        .map_err(msg)?;
        let session = pool.CreateCaptureSession(&item).map_err(msg)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture().map_err(msg)?;
        st.pages.insert(shared.id, Page { hwnd, root, _target: target, controller: None, webview: None, session, _item: item, shared: shared.clone(), url, width: w, height: h });
        let (now, start) = match &mut st.env {
            Env::Ready(env) => (Some((env.clone(), hwnd)), false),
            Env::Failed(e) => {
                shared.loading.set(format!("Web pages need Microsoft Edge WebView2, which didn't start: {e}"));
                (None, false)
            }
            Env::Starting(list) => {
                list.push(shared.id);
                (None, false)
            }
            Env::Idle => {
                st.env = Env::Starting(vec![shared.id]);
                (None, true)
            }
        };
        Ok((Capture { device, context, pool }, now, start))
    })?;
    // WebView2 calls happen outside the state's borrow (their callbacks use it).
    let (capture, now, start) = made;
    if let Some((env, hwnd)) = now {
        create_controller(&env, hwnd, shared.id, shared.clone());
    }
    if start {
        start_env();
    }
    Ok(Moved(capture))
}

/// A page whose window gets hidden (by something outside the app) stops
/// drawing, and its output goes blank: ask each page whether it's visible,
/// and show a hidden one again.
fn keep_pages_visible() {
    let pages: Vec<(u64, HWND, ICoreWebView2Controller, ICoreWebView2)> = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|st| {
                st.pages
                    .iter()
                    .filter_map(|(id, p)| Some((*id, p.hwnd, p.controller.clone()?, p.webview.clone()?)))
                    .collect()
            })
            .unwrap_or_default()
    });
    for (id, hwnd, controller, webview) in pages {
        let asked = ExecuteScriptCompletedHandler::create(Box::new(move |_r, state| {
            if state.contains("hidden") {
                log::info!("web page {id} was hidden; showing it again");
                unsafe {
                    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                    let _ = controller.SetIsVisible(false);
                    let _ = controller.SetIsVisible(true);
                    let _ = controller.NotifyParentWindowPositionChanged();
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = webview.ExecuteScript(&HSTRING::from("document.visibilityState"), &asked);
        }
    }
}

/// Log what the page says about itself (while pages are new).
fn diag(id: u64) {
    let wv = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.pages.get(&id).and_then(|p| p.webview.clone())));
    let Some(wv) = wv else {
        log::info!("web page {id}: no WebView2 yet");
        return;
    };
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |r, json| {
        log::info!("web page {id}: says {json} ({r:?})");
        Ok(())
    }));
    unsafe {
        let _ = wv.ExecuteScript(&HSTRING::from(DIAG_READ), &done);
    }
}

fn reload(id: u64) {
    let target = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.pages.get(&id).map(|p| (p.webview.clone(), p.url.clone()))));
    if let Some((Some(wv), url)) = target {
        unsafe {
            let _ = wv.Navigate(&HSTRING::from(url.as_str()));
        }
    }
}

fn close_page(id: u64) {
    let page = STATE.with(|s| s.borrow_mut().as_mut().and_then(|st| st.pages.remove(&id)));
    if let Some(p) = page {
        let _ = p.session.Close();
        unsafe {
            if let Some(c) = &p.controller {
                let _ = c.Close();
            }
            let _ = DestroyWindow(p.hwnd);
        }
    }
}

// ---- the page as the engine sees it ----

pub struct WebLayer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl WebLayer {
    pub fn open(url: &str, width: u32, height: u32, fps: f64) -> Result<WebLayer, String> {
        let host = host()?;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let shared = Arc::new(Shared {
            id: NEXT.fetch_add(1, Ordering::SeqCst),
            latest: Mutex::new(None),
            loading: Loading { status: Mutex::new("Loading".into()), ..Default::default() },
            stop: AtomicBool::new(false),
        });
        let (tx, rx) = mpsc::channel();
        let (u, sh) = (url.to_string(), shared.clone());
        host.post(Box::new(move || {
            let _ = tx.send(create_page(sh, u, width, height));
        }));
        let capture = rx.recv_timeout(Duration::from_secs(15)).map_err(|_| "The page didn't open in time.".to_string())??;
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("web layer".into())
            .spawn(move || capture_loop(sh, capture, width, height, fps))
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
        let id = self.shared.id;
        if let Ok(host) = host() {
            host.post(Box::new(move || close_page(id)));
        }
    }
}

/// Copy a captured frame out as premultiplied RGBA at the layer's size
/// (Windows' frames are premultiplied BGRA).
fn read_frame(
    cap: &Capture,
    frame: &Direct3D11CaptureFrame,
    staging: &mut Option<(ID3D11Texture2D, u32, u32)>,
    w: u32,
    h: u32,
) -> windows::core::Result<WebFrame> {
    let surface = frame.Surface()?;
    let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
    let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    if staging.as_ref().map(|s| (s.1, s.2)) != Some((desc.Width, desc.Height)) {
        let mut sd = desc;
        sd.Usage = D3D11_USAGE_STAGING;
        sd.BindFlags = 0;
        sd.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        sd.MiscFlags = 0;
        sd.MipLevels = 1;
        sd.ArraySize = 1;
        sd.SampleDesc = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
        let mut t = None;
        unsafe { cap.device.CreateTexture2D(&sd, None, Some(&mut t))? };
        *staging = t.map(|t| (t, desc.Width, desc.Height));
    }
    let Some((st, _, _)) = staging.as_ref() else { return Err(windows::core::Error::from_hresult(windows::core::HRESULT(0x8000_4005u32 as i32))) };
    let size = frame.ContentSize().unwrap_or(SizeInt32 { Width: desc.Width as i32, Height: desc.Height as i32 });
    let (fw, fh) = ((size.Width.max(0) as u32).min(desc.Width).min(w) as usize, (size.Height.max(0) as u32).min(desc.Height).min(h) as usize);
    let (wu, hu) = (w as usize, h as usize);
    let mut rgba = vec![0u8; wu * hu * 4];
    unsafe {
        cap.context.CopyResource(st, &texture);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        cap.context.Map(st, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        for y in 0..fh {
            let src = std::slice::from_raw_parts((mapped.pData as *const u8).add(y * mapped.RowPitch as usize), fw * 4);
            let dst = &mut rgba[y * wu * 4..y * wu * 4 + fw * 4];
            for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        }
        cap.context.Unmap(st, 0);
    }
    Ok(WebFrame { width: w, height: h, rgba })
}

fn capture_loop(sh: Arc<Shared>, cap: Moved<Capture>, w: u32, h: u32, fps: f64) {
    crate::com::mta();
    let cap = cap.0;
    let period = Duration::from_secs_f64(1.0 / fps.clamp(1.0, 60.0));
    let mut staging = None;
    let mut serial = 0u64;
    // The newest frame, kept while the page loads: a page that's still once
    // loaded brings no new frame, so this one goes on air then.
    let mut newest: Option<Arc<WebFrame>> = None;
    let mut published = false;
    let mut warned = false;
    // For the log: frames in the first half minute, and how much they held.
    let opened = Instant::now();
    let (mut frames, mut reported) = (0u32, Instant::now());
    while !sh.stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        if opened.elapsed() < Duration::from_secs(90) && reported.elapsed() >= Duration::from_secs(5) {
            let id = sh.id;
            if let Ok(host) = host() {
                host.post(Box::new(move || diag(id)));
            }
            let drawn = newest.as_ref().map(|f| f.rgba.chunks_exact(4).filter(|p| p[3] != 0).count()).unwrap_or(0);
            log::info!(
                "web page {}: {frames} frames in 5 s, newest has {drawn} drawn pixels, {}",
                sh.id,
                if sh.loading.showing.load(Ordering::SeqCst) { "showing" } else { "not showing" }
            );
            frames = 0;
            reported = Instant::now();
        }
        let due = sh.loading.retry_at.lock().unwrap().is_some_and(|t| Instant::now() >= t);
        if due {
            *sh.loading.retry_at.lock().unwrap() = None;
            sh.loading.set("Loading");
            let id = sh.id;
            if let Ok(host) = host() {
                host.post(Box::new(move || reload(id)));
            }
        }
        // Only the newest frame matters; closing the others hands them back.
        let mut last = None;
        while let Ok(f) = cap.pool.TryGetNextFrame() {
            if let Some(old) = last.replace(f) {
                let _ = old.Close();
            }
        }
        if let Some(frame) = last {
            frames += 1;
            match read_frame(&cap, &frame, &mut staging, w, h) {
                Ok(f) => {
                    newest = Some(Arc::new(f));
                    published = false;
                }
                Err(e) => {
                    if !warned {
                        log::warn!("web page: couldn't read a frame: {}", msg(e));
                        warned = true;
                    }
                }
            }
            let _ = frame.Close();
        }
        let showing = sh.loading.showing.load(Ordering::SeqCst);
        if !showing {
            published = false;
        } else if !published {
            if let Some(f) = &newest {
                serial += 1;
                *sh.latest.lock().unwrap() = Some((serial, f.clone()));
                published = true;
            }
        }
        let next = started + period;
        while !sh.stop.load(Ordering::SeqCst) && Instant::now() < next {
            std::thread::sleep((next - Instant::now()).min(Duration::from_millis(20)));
        }
    }
    let _ = cap.pool.Close();
}
