//! Where Overlay Studio keeps its settings, logos, pictures, templates and logs.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    /// ~/Library/Application Support/Overlay Studio (on Windows, %APPDATA%\Overlay Studio)
    pub data: PathBuf,
    /// Overlay Relay's folder, for importing its settings once.
    pub old_data: PathBuf,
}

impl Paths {
    /// The usual places; OVERLAY_STUDIO_HOME moves the data folder (tests).
    pub fn standard() -> Paths {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let support = if cfg!(target_os = "macos") {
            home.join("Library/Application Support")
        } else if cfg!(windows) {
            // %APPDATA%: C:\Users\<you>\AppData\Roaming
            std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData").join("Roaming"))
        } else {
            home.join(".local/share")
        };
        let data = std::env::var_os("OVERLAY_STUDIO_HOME").map(PathBuf::from).unwrap_or_else(|| support.join("Overlay Studio"));
        Paths { data, old_data: support.join("Overlay Relay") }
    }

    pub fn at(data: &Path) -> Paths {
        Paths { data: data.to_path_buf(), old_data: data.join("no-old-data") }
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    pub fn logos(&self) -> PathBuf {
        self.data.join("logos")
    }

    /// Pictures graphics use (sponsor logos, player photos).
    pub fn media(&self) -> PathBuf {
        self.data.join("media")
    }

    /// Templates made or changed in the app.
    pub fn templates(&self) -> PathBuf {
        self.data.join("templates")
    }

    pub fn log_file(&self) -> PathBuf {
        self.data.join("overlay-studio.log")
    }

    pub fn updates(&self) -> PathBuf {
        self.data.join("updates")
    }
}
