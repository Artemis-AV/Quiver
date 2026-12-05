fn main() {
    // The app runs on the Mac; elsewhere the crate only needs to compile.
    if matches!(std::env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("macos") | Ok("windows")) {
        tauri_build::build();
    }
}
