//! Where Quiver keeps its settings, logos, pictures, templates and logs.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Paths {
    /// ~/Library/Application Support/Quiver (on Windows, %APPDATA%\Quiver)
    pub data: PathBuf,
    /// Overlay Relay's folder, for importing its settings once.
    pub old_data: PathBuf,
}

/// The data folder's name, and the names it had before (newest first): the
/// first launch under a new name copies the folder of the old one.
pub const FOLDER: &str = "Quiver";
pub const EARLIER_FOLDERS: [&str; 1] = ["Overlay Studio"];

static ADOPTED_FROM: OnceLock<&'static str> = OnceLock::new();

/// The earlier name whose data folder this launch copied to Quiver's, if it did.
pub fn adopted_from() -> Option<&'static str> {
    ADOPTED_FROM.get().copied()
}

impl Paths {
    /// The usual places, with the folder of an earlier name copied to the
    /// current one the first time. QUIVER_HOME (or OVERLAY_STUDIO_HOME, its
    /// name before) moves the data folder, for tests.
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
        let old_data = support.join("Overlay Relay");
        if let Some(dir) = std::env::var_os("QUIVER_HOME").or_else(|| std::env::var_os("OVERLAY_STUDIO_HOME")) {
            return Paths { data: PathBuf::from(dir), old_data };
        }
        Paths { data: adopt_earlier(&support), old_data }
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
        self.data.join("quiver.log")
    }

    pub fn updates(&self) -> PathBuf {
        self.data.join("updates")
    }

    /// The Artemis AV account this computer is signed in to, if any.
    pub fn account(&self) -> PathBuf {
        self.data.join("account.json")
    }

    /// What this computer and its account's library last agreed on.
    pub fn sync_state(&self) -> PathBuf {
        self.data.join("sync.json")
    }
}

/// The data folder in `support`: Quiver's, after copying the folder of an
/// earlier name there if Quiver has none yet. The earlier folder stays as it
/// was, so the earlier app still works and nothing is lost if the copy
/// fails; then the earlier folder is used where it is, and the copy is tried
/// again next time.
pub fn adopt_earlier(support: &Path) -> PathBuf {
    let current = support.join(FOLDER);
    if current.exists() {
        return current;
    }
    for name in EARLIER_FOLDERS {
        let earlier = support.join(name);
        if !earlier.join("settings.json").is_file() {
            continue;
        }
        // Copy beside it first, so a half-made copy is never taken for Quiver's.
        let partial = support.join(format!("{FOLDER} (copying)"));
        let _ = std::fs::remove_dir_all(&partial);
        return match copy_folder(&earlier, &partial).and_then(|()| std::fs::rename(&partial, &current)) {
            Ok(()) => {
                let _ = ADOPTED_FROM.set(name);
                current
            }
            Err(_) => {
                let _ = std::fs::remove_dir_all(&partial);
                earlier
            }
        };
    }
    current
}

/// Copy a data folder, leaving out logs and downloaded updates.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (name, kind) = (entry.file_name(), entry.file_type()?);
        let text = name.to_string_lossy();
        if kind.is_dir() && text != "updates" {
            copy_folder(&entry.path(), &to.join(&name))?;
        } else if kind.is_file() && !text.ends_with(".log") {
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn support(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quiver-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn overlay_studios_folder_is_copied_to_quivers() {
        let s = support("copy");
        let old = s.join("Overlay Studio");
        std::fs::create_dir_all(old.join("media")).unwrap();
        std::fs::create_dir_all(old.join("updates").join("2.1.0")).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        std::fs::write(old.join("media").join("sponsor.png"), "png").unwrap();
        std::fs::write(old.join("updates").join("2.1.0").join("Overlay-Studio-2.1.0-mac-arm64.zip"), "zip").unwrap();
        std::fs::write(old.join("overlay-studio.log"), "last run").unwrap();
        let data = adopt_earlier(&s);
        assert_eq!(data, s.join("Quiver"));
        assert_eq!(std::fs::read_to_string(data.join("settings.json")).unwrap(), "{}");
        assert_eq!(std::fs::read_to_string(data.join("media").join("sponsor.png")).unwrap(), "png");
        assert!(!data.join("updates").exists(), "downloaded updates stay behind");
        assert!(!data.join("overlay-studio.log").exists(), "so do logs");
        assert!(old.join("settings.json").exists() && old.join("media").join("sponsor.png").exists(), "the earlier folder is left as it was");
        assert!(!s.join("Quiver (copying)").exists());
        // Next time, Quiver's folder is simply used.
        std::fs::write(old.join("settings.json"), "changed by the old app").unwrap();
        assert_eq!(adopt_earlier(&s), s.join("Quiver"));
        assert_eq!(std::fs::read_to_string(data.join("settings.json")).unwrap(), "{}");
        let _ = std::fs::remove_dir_all(&s);
    }

    #[test]
    fn quivers_own_folder_wins() {
        let s = support("both");
        for name in ["Quiver", "Overlay Studio"] {
            std::fs::create_dir_all(s.join(name)).unwrap();
            std::fs::write(s.join(name).join("settings.json"), name).unwrap();
        }
        assert_eq!(adopt_earlier(&s), s.join("Quiver"));
        assert!(s.join("Overlay Studio").exists(), "an earlier folder is left alone once Quiver has one");
        let _ = std::fs::remove_dir_all(&s);
    }

    #[test]
    fn a_fresh_start_gets_quivers_folder() {
        let s = support("fresh");
        // An earlier folder without settings (a log, say) isn't taken on.
        std::fs::create_dir_all(s.join("Overlay Studio")).unwrap();
        assert_eq!(adopt_earlier(&s), s.join("Quiver"));
        assert!(s.join("Overlay Studio").exists());
        let _ = std::fs::remove_dir_all(&s);
    }
}
