//! Quiver: the window around the engine, on the Mac and on Windows.

// No console window behind the app on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(any(target_os = "macos", windows)))]
fn main() {
    eprintln!("Quiver runs on macOS and Windows.");
}

#[cfg(target_os = "macos")]
mod platform;

#[cfg(windows)]
#[path = "platform_windows.rs"]
mod platform;

#[cfg(any(target_os = "macos", windows))]
fn main() {
    app::run();
}

#[cfg(any(target_os = "macos", windows))]
mod app {
    use crate::platform::new_platform;
    use serde_json::{json, Value};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use studio_core::playout::PlayoutAction;
    use studio_core::roster::{RosterLink, EXTENSIONS};
    use studio_core::settings::{Feed, ReaderSettings, Settings};
    use studio_core::{Action, Side};
    use studio_engine::{Paths, Studio};
    use studio_mac::ndi;
    use tauri::{Manager, RunEvent, WindowEvent};
    use tauri_plugin_dialog::DialogExt;

    type S<'a> = tauri::State<'a, Arc<Studio>>;

    static QUITTING: AtomicBool = AtomicBool::new(false);
    static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());

    #[cfg(windows)]
    fn rename_from_earlier_name() -> bool {
        false
    }

    /// An earlier version (Overlay Studio, or Overlay Relay before it)
    /// updated itself to this app under its old name: take the new name and
    /// reopen from there. Returns true when the app should quit.
    #[cfg(target_os = "macos")]
    fn rename_from_earlier_name() -> bool {
        let Some(bundle) = studio_engine::updater::current_bundle() else { return false };
        let name = bundle.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let Some(earlier) = ["Overlay Studio.app", "Overlay Relay.app"].into_iter().find(|n| *n == name) else { return false };
        let renamed = bundle.with_file_name("Quiver.app");
        if renamed.exists() || std::fs::rename(&bundle, &renamed).is_err() {
            NOTICES.lock().unwrap().push(format!("Quiver couldn't rename itself. It's still at {}.", bundle.display()));
            return false;
        }
        let mut args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("--renamed")).collect();
        args.push(format!("--renamed={}", earlier.trim_end_matches(".app")));
        // Reopen from the new path (relaunching in place would look for the
        // old one), with the environment this copy was opened with.
        let mut cmd = std::process::Command::new("/usr/bin/open");
        cmd.arg("-n");
        for (k, v) in std::env::vars() {
            if k == "HOME" || k.starts_with("QUIVER_") || k.starts_with("OVERLAY_STUDIO_") {
                cmd.arg("--env").arg(format!("{k}={v}"));
            }
        }
        cmd.arg(&renamed).arg("--args").args(&args).spawn().is_ok()
    }

    fn side(s: &str) -> Side {
        if s == "away" {
            Side::Away
        } else {
            Side::Home
        }
    }

    fn qr_svg(link: &str) -> String {
        qrcode::QrCode::new(link.as_bytes())
            .map(|c| c.render::<qrcode::render::svg::Color>().min_dimensions(180, 180).quiet_zone(true).build())
            .unwrap_or_default()
    }

    fn ndi_info(path: &str) -> Value {
        let lib = (!path.is_empty()).then(|| PathBuf::from(path));
        match ndi::load(lib.as_deref()) {
            Ok(n) => json!({ "ok": true, "version": n.version, "path": n.path }),
            Err(e) => json!({ "ok": false, "error": e }),
        }
    }

    static FINDER: OnceLock<Mutex<Option<ndi::Finder>>> = OnceLock::new();

    fn ndi_sources(path: &str) -> Vec<String> {
        let cell = FINDER.get_or_init(|| Mutex::new(None));
        let mut f = cell.lock().unwrap();
        if f.is_none() {
            let lib = (!path.is_empty()).then(|| PathBuf::from(path));
            if let Ok(n) = ndi::load(lib.as_deref()) {
                *f = ndi::Finder::new(n).ok();
            }
        }
        f.as_ref().map(|f| f.sources()).unwrap_or_default()
    }

    #[cfg(windows)]
    fn set_open_at_login(on: bool) -> Result<(), String> {
        studio_win::system::set_open_at_login(on)
    }

    #[cfg(target_os = "macos")]
    fn set_open_at_login(on: bool) -> Result<(), String> {
        use objc2_service_management::{SMAppService, SMAppServiceStatus};
        unsafe {
            let svc = SMAppService::mainAppService();
            let enabled = svc.status() == SMAppServiceStatus::Enabled;
            if on && !enabled {
                svc.registerAndReturnError().map_err(|e| e.localizedDescription().to_string())?;
            } else if !on && enabled {
                svc.unregisterAndReturnError().map_err(|e| e.localizedDescription().to_string())?;
            }
        }
        Ok(())
    }

    /// After a rename, point opening at login at the renamed app.
    fn refresh_open_at_login() {
        #[cfg(target_os = "macos")]
        unsafe {
            let _ = objc2_service_management::SMAppService::mainAppService().unregisterAndReturnError();
        }
        if let Err(e) = set_open_at_login(true) {
            log::warn!("opening at login after the rename: {e}");
        }
    }

    // ---- commands (async, so the main thread stays free for the app's windows) ----

    #[tauri::command]
    async fn state(studio: S<'_>) -> Result<Value, String> {
        let mut v = studio.state();
        v["settings"] = serde_json::to_value(studio.settings()).unwrap_or_default();
        v["phoneLink"] = json!(studio.phone_link());
        v["webLink"] = json!(studio.web_link());
        v["webClients"] = json!(studio.web_clients());
        let mut notes: Vec<String> = std::mem::take(&mut *NOTICES.lock().unwrap());
        notes.extend(studio.take_notices());
        v["notices"] = json!(notes);
        Ok(v)
    }

    /// Slower things the setup screens list: displays, cameras, NDI sources.
    #[tauri::command]
    async fn sources(studio: S<'_>) -> Result<Value, String> {
        let s = studio.settings();
        Ok(json!({
            "screens": studio.platform.screens(),
            "cameras": studio.platform.cameras(),
            "ndiSources": ndi_sources(&s.ndi_lib_path),
            "ndi": ndi_info(&s.ndi_lib_path),
            "lanAddress": studio_engine::studio::lan_address(),
            "phoneQr": studio.phone_link().map(|l| qr_svg(&l)),
            "webQr": studio.web_link().map(|l| qr_svg(&l)),
            "dataDir": studio.data_dir(),
        }))
    }

    #[tauri::command]
    async fn save_feed(studio: S<'_>, feed: Feed) -> Result<Feed, Value> {
        studio.set_feed(feed).map_err(|e| json!(e))
    }

    #[tauri::command]
    async fn remove_feed(studio: S<'_>, id: String) -> Result<(), String> {
        studio.remove_feed(&id)
    }

    #[tauri::command]
    async fn set_layer_visible(studio: S<'_>, feed: String, layer: String, visible: bool) -> Result<(), String> {
        studio.set_layer_visible(&feed, &layer, visible)
    }

    #[tauri::command]
    async fn act(studio: S<'_>, action: Action) -> Result<(), String> {
        studio.act(&action)
    }

    #[tauri::command]
    async fn update_scoreboard(studio: S<'_>, patch: Value) -> Result<(), String> {
        studio.update_scoreboard(&patch)
    }

    #[tauri::command]
    async fn pick_logo(app: tauri::AppHandle, studio: S<'_>, team: String) -> Result<bool, String> {
        let picked = app.dialog().file().set_title("Choose a logo").add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"]).blocking_pick_file();
        let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(false) };
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        studio.set_logo(side(&team), &bytes)?;
        Ok(true)
    }

    /// Link a team's roster to a spreadsheet the operator picks.
    #[tauri::command]
    async fn pick_roster(app: tauri::AppHandle, studio: S<'_>, team: String) -> Result<bool, String> {
        let picked = app.dialog().file().set_title("Choose the roster spreadsheet").add_filter("Spreadsheets", &EXTENSIONS).blocking_pick_file();
        let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(false) };
        studio.set_roster(side(&team), RosterLink { path: path.to_string_lossy().to_string(), sheet: String::new() })?;
        Ok(true)
    }

    /// Read a team's roster from another sheet of the same workbook.
    #[tauri::command]
    async fn set_roster_sheet(studio: S<'_>, team: String, sheet: String) -> Result<(), String> {
        let side = side(&team);
        let Some(path) = studio.roster_path(side) else { return Err("Link a roster spreadsheet first.".into()) };
        studio.set_roster(side, RosterLink { path: path.to_string_lossy().to_string(), sheet })
    }

    #[tauri::command]
    async fn clear_roster(studio: S<'_>, team: String) -> Result<(), String> {
        studio.set_roster(side(&team), RosterLink::default())
    }

    /// Open a team's roster spreadsheet in the app that edits it.
    #[tauri::command]
    async fn open_roster(studio: S<'_>, team: String) -> Result<(), String> {
        match studio.roster_path(side(&team)) {
            Some(path) => open_with_system(&path),
            None => Ok(()),
        }
    }

    /// Run the show: take, clear, change the rundown and buttons.
    #[tauri::command]
    async fn show(studio: S<'_>, action: PlayoutAction) -> Result<(), String> {
        studio.show(&action)
    }

    /// Every template, for the editor and the monitors.
    #[tauri::command]
    async fn graphics(studio: S<'_>) -> Result<Value, String> {
        Ok(Value::Object(studio.templates()))
    }

    /// Where each template comes from (built-in, changed or custom), for the designer.
    #[tauri::command]
    async fn template_origins(studio: S<'_>) -> Result<Value, String> {
        Ok(Value::Object(studio.template_origins()))
    }

    #[tauri::command]
    async fn save_template(studio: S<'_>, template: Value) -> Result<Value, String> {
        studio.save_template(&template)
    }

    #[tauri::command]
    async fn delete_template(studio: S<'_>, id: String) -> Result<(), String> {
        studio.delete_template(&id)
    }

    /// Save a scene, with its pictures, to a file to share.
    #[tauri::command]
    async fn export_template(app: tauri::AppHandle, studio: S<'_>, id: String) -> Result<bool, String> {
        let bundle = studio.export_scene(&id)?;
        let name: String = bundle["template"]["name"].as_str().unwrap_or("Scene").chars().filter(|c| !"/\\:".contains(*c)).collect();
        let Some(path) = app.dialog().file().set_title("Export the scene").set_file_name(format!("{name}.scene.json")).add_filter("Quiver scene", &["json"]).blocking_save_file() else {
            return Ok(false);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        let text = serde_json::to_vec_pretty(&bundle).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
        Ok(true)
    }

    /// Bring in a scene someone shared. Returns it as saved here.
    #[tauri::command]
    async fn import_template(app: tauri::AppHandle, studio: S<'_>) -> Result<Option<Value>, String> {
        let Some(path) = app.dialog().file().set_title("Import a scene").add_filter("Quiver scene", &["json"]).blocking_pick_file() else {
            return Ok(None);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 200 * 1024 * 1024 {
            return Err("That file is too big to be a scene.".into());
        }
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let bundle: Value = serde_json::from_slice(&bytes).map_err(|_| "That file isn't a Quiver scene.".to_string())?;
        studio.import_scene(&bundle).map(Some)
    }

    /// The fonts installed on this Mac. Not async: AppKit's font list is read on the main thread.
    #[cfg(target_os = "macos")]
    fn installed_fonts() -> Vec<String> {
        studio_mac::fonts::families()
    }

    /// The fonts installed on this PC.
    #[cfg(windows)]
    fn installed_fonts() -> Vec<String> {
        crate::platform::font_families()
    }

    /// The installed fonts, for the designer. The engine keeps the list for
    /// web control, whose designer is in a browser on another computer.
    #[tauri::command]
    fn font_families(studio: S<'_>) -> Vec<String> {
        let fonts = installed_fonts();
        studio.set_font_families(fonts.clone());
        fonts
    }

    /// Pictures for a graphic: copied into the app's media folder.
    #[tauri::command]
    async fn pick_media(app: tauri::AppHandle, studio: S<'_>, multiple: bool) -> Result<Vec<String>, String> {
        let dialog = app.dialog().file().set_title(if multiple { "Choose pictures" } else { "Choose a picture" }).add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg"]);
        let paths: Vec<std::path::PathBuf> = if multiple {
            dialog.blocking_pick_files().unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect()
        } else {
            dialog.blocking_pick_file().and_then(|p| p.into_path().ok()).into_iter().collect()
        };
        let mut names = Vec::new();
        for path in paths {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            names.push(studio.add_media(&bytes, &path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())?);
        }
        Ok(names)
    }

    #[tauri::command]
    async fn clear_logo(studio: S<'_>, team: String) -> Result<(), String> {
        studio.clear_logo(side(&team));
        Ok(())
    }

    #[tauri::command]
    async fn save_reader(studio: S<'_>, reader: ReaderSettings) -> Result<(), String> {
        studio.update(|s| s.reader = reader)
    }

    #[tauri::command]
    async fn pick_video_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
        // Windows reads more kinds of file than the Mac does.
        let kinds: &[&str] = if cfg!(windows) { &["mp4", "mov", "m4v", "wmv", "avi", "mkv"] } else { &["mov", "mp4", "m4v"] };
        let picked = app.dialog().file().set_title("Choose a video of the scoreboard").add_filter("Video", kinds).blocking_pick_file();
        Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().to_string()))
    }

    /// How far a box's digits lean, from the reader's newest frame.
    #[tauri::command]
    async fn detect_slant(studio: S<'_>, x: f32, y: f32, w: f32, h: f32) -> Result<f32, String> {
        let f = studio.reader_frame().ok_or("No video yet.")?;
        let frame = studio_reader::Frame { data: &f.data, width: f.width, height: f.height, stride: f.stride, format: studio_reader::PixelFormat::Bgra };
        Ok(studio_reader::region_slant(&frame, x, y, w, h))
    }

    /// Settings outside feeds and the reader: phone and web control, RTMP
    /// port, NDI, updates and opening at login.
    #[tauri::command]
    async fn save_general(studio: S<'_>, patch: Value) -> Result<(), String> {
        let before = studio.settings();
        let mut v = serde_json::to_value(&before).map_err(|e| e.to_string())?;
        for key in ["phone", "web", "updates"] {
            if let (Some(obj), Some(p)) = (v.get_mut(key).and_then(Value::as_object_mut), patch.get(key).and_then(Value::as_object)) {
                for (k, val) in p {
                    obj.insert(k.clone(), val.clone());
                }
            }
        }
        for key in ["rtmpPort", "ndiLibPath", "openAtLogin"] {
            if let Some(val) = patch.get(key) {
                v[key] = val.clone();
            }
        }
        let next: Settings = serde_json::from_value(v).map_err(|e| e.to_string())?;
        if next.open_at_login != before.open_at_login {
            set_open_at_login(next.open_at_login)?;
        }
        studio.update(|s| {
            s.phone = next.phone;
            s.web = next.web;
            s.updates = next.updates;
            s.rtmp_port = next.rtmp_port;
            s.ndi_lib_path = next.ndi_lib_path;
            s.open_at_login = next.open_at_login;
        })
    }

    #[tauri::command]
    async fn new_phone_link(studio: S<'_>) -> Result<(), String> {
        studio.update(|s| s.phone.key = String::new())
    }

    /// A new web control link and access code: every browser using the old
    /// one is signed out.
    #[tauri::command]
    async fn new_web_link(studio: S<'_>) -> Result<(), String> {
        studio.update(|s| s.web.key = String::new())
    }

    #[tauri::command]
    async fn check_updates(studio: S<'_>) -> Result<(), String> {
        let repo = studio.settings().updates.repo;
        let u = studio.updater.clone();
        std::thread::spawn(move || u.check(&repo));
        Ok(())
    }

    /// Download and check the update, then quit: on the Mac a script swaps
    /// in the new app, and on Windows the installer runs as the app quits.
    #[tauri::command]
    async fn install_update(app: tauri::AppHandle, studio: S<'_>) -> Result<(), String> {
        let u = studio.updater.clone();
        std::thread::spawn(move || u.install(move || app.exit(0)));
        Ok(())
    }

    /// Open a link or a folder the way the system does.
    fn open_with_system(what: &std::path::Path) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        let mut cmd = std::process::Command::new("/usr/bin/open");
        #[cfg(windows)]
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.arg(what).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    #[tauri::command]
    async fn open_external(url: String) -> Result<(), String> {
        let ok = url.starts_with("https://") || url.starts_with("x-apple.systempreferences:") || url.starts_with("file://");
        if !ok {
            return Err("Not a link Quiver opens.".into());
        }
        open_with_system(std::path::Path::new(&url))
    }

    #[tauri::command]
    async fn show_data_folder(studio: S<'_>) -> Result<(), String> {
        open_with_system(studio.data_dir())
    }

    // ---- the Artemis AV account, and sync ----------------------------------------------------

    /// Start signing in: the code to show, and the page to open in the browser.
    #[tauri::command]
    async fn account_sign_in(studio: S<'_>) -> Result<Value, String> {
        let account = studio.account.clone();
        tauri::async_runtime::spawn_blocking(move || account.sign_in()).await.map_err(|e| e.to_string())?
    }

    #[tauri::command]
    async fn account_cancel_sign_in(studio: S<'_>) -> Result<(), String> {
        studio.account.cancel_sign_in();
        Ok(())
    }

    #[tauri::command]
    async fn account_sign_out(studio: S<'_>) -> Result<(), String> {
        studio.account.sign_out();
        Ok(())
    }

    #[tauri::command]
    async fn account_set_sync(studio: S<'_>, choice: studio_engine::account::Choice) -> Result<(), String> {
        studio.account.set_sync(choice)
    }

    #[tauri::command]
    async fn account_sync_now(studio: S<'_>) -> Result<(), String> {
        studio.account.poke();
        Ok(())
    }

    pub fn run() {
        // The log first, so even a failed start leaves a trace.
        let paths = Paths::standard();
        studio_engine::logfile::init(&paths.log_file(), env!("CARGO_PKG_VERSION"), crate::platform::PANIC_HOOK);
        #[cfg(windows)]
        studio_win::crash::install(studio_engine::logfile::path());
        if rename_from_earlier_name() {
            return;
        }
        let args: Vec<String> = std::env::args().collect();
        // Renamed: by this copy before it reopened (the Mac), or by taking on
        // the data folder of an earlier name (either system).
        let renamed = args
            .iter()
            .find_map(|a| a.strip_prefix("--renamed").map(|from| from.strip_prefix('=').unwrap_or("Overlay Relay").to_string()))
            .or_else(|| studio_engine::paths::adopted_from().map(str::to_string));
        let was_renamed = renamed.is_some();
        if let Some(from) = renamed {
            NOTICES.lock().unwrap().push(format!("{from} is now Quiver. Everything you set up came along."));
        } else if args.iter().any(|a| a == "--updated") {
            NOTICES.lock().unwrap().push(format!("Updated to Quiver {}.", env!("CARGO_PKG_VERSION")));
        }
        if let Some(failed) = args.iter().find_map(|a| a.strip_prefix("--update-failed=")) {
            NOTICES.lock().unwrap().push(format!("The update couldn't be installed. The new version is at {failed}."));
        }

        let app = tauri::Builder::default()
            .plugin(tauri_plugin_dialog::init())
            .setup(move |app| {
                let version = app.package_info().version.to_string();
                // The output pages' WebView2 data goes with the window's, in
                // the folder the uninstaller clears when asked to.
                #[cfg(windows)]
                if let Ok(local) = app.path().app_local_data_dir() {
                    studio_win::web::set_data_folder(local.join("Output Pages"));
                }
                let studio = Studio::start(new_platform(), paths, &version);
                if was_renamed && studio.settings().open_at_login {
                    refresh_open_at_login();
                }
                // For web control's designer (setup runs on the main thread).
                studio.set_font_families(installed_fonts());
                app.manage(studio);
                Ok(())
            })
            .on_window_event(|window, event| {
                // On the Mac, closing the window keeps the outputs running; quit with ⌘Q.
                // (On Windows, closing the window quits.)
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if cfg!(target_os = "macos") && !QUITTING.load(Ordering::SeqCst) {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            })
            .invoke_handler(tauri::generate_handler![
                state,
                sources,
                save_feed,
                remove_feed,
                set_layer_visible,
                act,
                update_scoreboard,
                pick_logo,
                clear_logo,
                pick_roster,
                set_roster_sheet,
                clear_roster,
                open_roster,
                show,
                graphics,
                template_origins,
                save_template,
                delete_template,
                export_template,
                import_template,
                font_families,
                pick_media,
                save_reader,
                pick_video_file,
                detect_slant,
                save_general,
                new_phone_link,
                new_web_link,
                check_updates,
                install_update,
                open_external,
                show_data_folder,
                account_sign_in,
                account_cancel_sign_in,
                account_sign_out,
                account_set_sync,
                account_sync_now
            ])
            .build(tauri::generate_context!())
            .expect("Quiver couldn't start");

        app.run(|handle, event| match event {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => {
                if let Some(w) = handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            RunEvent::ExitRequested { api, .. } => {
                if QUITTING.swap(true, Ordering::SeqCst) {
                    return;
                }
                // Stop the outputs off the main thread (they close windows on it), then quit.
                api.prevent_exit();
                let studio = handle.state::<Arc<Studio>>().inner().clone();
                std::thread::spawn(move || {
                    studio.shutdown();
                    // An update waiting to install (Windows) starts now, with
                    // everything stopped and saved.
                    studio.updater.run_pending();
                    std::process::exit(0);
                });
            }
            _ => {}
        });
    }
}
