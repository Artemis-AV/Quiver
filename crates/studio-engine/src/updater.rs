//! Updates from GitHub releases. On the Mac a release is installable when
//! it has `Quiver-<version>-mac-arm64.zip` (and its `.sha256`), which the
//! release workflow publishes: installing downloads and checks it, then a
//! small script swaps the app bundle once the app has quit, and reopens it.
//! On Windows it's `Quiver-<version>-windows-x64-setup.exe` (and its
//! `.sha256`): installing downloads and checks it, and as the app quits it
//! runs the installer, which installs over this copy with a progress bar and
//! no questions, then opens the new version.
//!
//! Any file ending in `-mac-arm64.zip` (or `-windows-x64-setup.exe`) will do,
//! as it did for every earlier version: releases from before the rename call
//! theirs `Overlay-Studio-…`. When a release has more than one, Quiver's own
//! is taken.
//!
//! For testing updates without publishing, the repository setting can
//! instead be a folder holding a `releases.json` in GitHub's format, whose
//! download links may be names of files in that folder.

use crate::paths::Paths;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub name: String,
    pub notes: String,
    pub url: String,
    pub asset: Option<String>,
    pub asset_url: Option<String>,
    pub checksum_url: Option<String>,
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    /// idle, checking, up-to-date, available, downloading, installing, relaunching, error
    pub status: String,
    pub current: String,
    pub latest: Option<Release>,
    pub progress: f32,
    pub error: Option<String>,
}

pub struct Updater {
    state: Mutex<UpdateState>,
    dir: PathBuf,
    /// A checked installer to run as the app quits (Windows).
    pending: Mutex<Option<PathBuf>>,
}

pub fn agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .user_agent(format!("Quiver/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn parse_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.trim().trim_start_matches('v')).ok()
}

/// Which download a release needs for this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
}

impl Os {
    pub const THIS: Os = if cfg!(windows) { Os::Windows } else { Os::Mac };

    /// Whether a release file is this system's download.
    fn installs(self, name: &str) -> bool {
        let n = name.to_ascii_lowercase();
        match self {
            Os::Mac => n.ends_with("-mac-arm64.zip") || n.ends_with("-mac-universal.zip"),
            Os::Windows => n.ends_with("-windows-x64-setup.exe"),
        }
    }
}

/// The newest release newer than `current`, from GitHub's release list.
pub fn pick_release(releases: &Value, current: &str) -> Result<Option<Release>, String> {
    pick_release_for(releases, current, Os::THIS)
}

/// The newest release newer than `current` for `os`. On the Mac that's the
/// newest release (one without a Mac download shows up but can't be
/// installed). On Windows it's the newest with a Windows installer: the
/// releases before Windows builds carry only the Mac app.
pub fn pick_release_for(releases: &Value, current: &str, os: Os) -> Result<Option<Release>, String> {
    let current = parse_version(current).ok_or("this build has no version")?;
    let list = releases.as_array().ok_or("GitHub sent something unexpected")?;
    let has_download =
        |r: &Value| r["assets"].as_array().is_some_and(|a| a.iter().any(|x| os.installs(x["name"].as_str().unwrap_or(""))));
    let best = list
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false) && !r["prerelease"].as_bool().unwrap_or(false))
        .filter(|r| os == Os::Mac || has_download(r))
        .filter_map(|r| Some((parse_version(r["tag_name"].as_str()?)?, r)))
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((v, r)) = best else { return Ok(None) };
    if v <= current {
        return Ok(None);
    }
    let assets = r["assets"].as_array().cloned().unwrap_or_default();
    let name_of = |a: &&Value| a["name"].as_str().unwrap_or("").to_string();
    let downloads: Vec<&Value> = assets.iter().filter(|a| os.installs(&name_of(a))).collect();
    let download = downloads.iter().find(|a| name_of(a).starts_with("Quiver-")).or(downloads.first()).copied();
    let name = download.and_then(|a| a["name"].as_str()).map(str::to_string);
    let checksum = name.as_ref().and_then(|n| assets.iter().find(|a| a["name"].as_str() == Some(&format!("{n}.sha256"))));
    Ok(Some(Release {
        version: v.to_string(),
        name: r["name"].as_str().or(r["tag_name"].as_str()).unwrap_or("").to_string(),
        notes: r["body"].as_str().unwrap_or("").to_string(),
        url: r["html_url"].as_str().unwrap_or("").to_string(),
        asset_url: download.and_then(|a| a["browser_download_url"].as_str()).map(str::to_string),
        size: download.and_then(|a| a["size"].as_u64()).unwrap_or(0),
        asset: name,
        checksum_url: checksum.and_then(|a| a["browser_download_url"].as_str()).map(str::to_string),
    }))
}

/// A folder standing in for GitHub's releases (for testing updates): the
/// repository setting is a full path to a folder with a `releases.json`.
fn local_releases(repo: &str) -> Option<PathBuf> {
    let folder = Path::new(repo.trim());
    (folder.is_absolute() && folder.join("releases.json").is_file()).then(|| folder.to_path_buf())
}

/// A local release list, with download links that are file names made into
/// paths in its folder.
fn read_local_releases(folder: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(folder.join("releases.json")).map_err(|e| format!("Couldn't read releases.json ({e})."))?;
    let mut list: Value = serde_json::from_str(&text).map_err(|e| format!("releases.json isn't valid JSON ({e})."))?;
    for release in list.as_array_mut().into_iter().flatten() {
        for asset in release["assets"].as_array_mut().into_iter().flatten() {
            if let Some(link) = asset["browser_download_url"].as_str() {
                if !is_web(link) {
                    asset["browser_download_url"] = Value::from(folder.join(link).to_string_lossy().to_string());
                }
            }
        }
    }
    Ok(list)
}

fn is_web(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

/// Something to download, a web link or a file from a local release folder:
/// its reader, and its size if known.
fn open_link(link: &str, timeout: Duration) -> Result<(Box<dyn Read>, Option<u64>), String> {
    if is_web(link) {
        let resp = agent(timeout).get(link).call().map_err(|e| format!("Download failed ({e})."))?;
        let size = resp.body().content_length();
        Ok((Box::new(resp.into_body().into_with_config().limit(2 * 1024 * 1024 * 1024).reader()), size))
    } else {
        let file = std::fs::File::open(link).map_err(|e| format!("Couldn't open {link} ({e})."))?;
        let size = file.metadata().ok().map(|m| m.len());
        Ok((Box::new(file), size))
    }
}

impl Updater {
    pub fn new(version: &str, paths: &Paths) -> Updater {
        Updater {
            state: Mutex::new(UpdateState { status: "idle".into(), current: version.to_string(), ..Default::default() }),
            dir: paths.updates(),
            pending: Mutex::new(None),
        }
    }

    pub fn state(&self) -> UpdateState {
        self.state.lock().unwrap().clone()
    }

    fn set(&self, f: impl FnOnce(&mut UpdateState)) {
        f(&mut self.state.lock().unwrap());
    }

    fn busy(&self) -> bool {
        matches!(self.state.lock().unwrap().status.as_str(), "checking" | "downloading" | "installing" | "relaunching")
    }

    /// Look for a newer release (blocking).
    pub fn check(&self, repo: &str) {
        if self.busy() {
            return;
        }
        let local = local_releases(repo);
        let valid = repo.split('/').count() == 2 && repo.chars().all(|c| c.is_ascii_alphanumeric() || "/_.-".contains(c));
        if local.is_none() && !valid {
            self.set(|s| {
                s.status = "error".into();
                s.error = Some("Set the GitHub repository as owner/name.".into());
            });
            return;
        }
        self.set(|s| {
            s.status = "checking".into();
            s.error = None;
        });
        let list = match &local {
            Some(folder) => read_local_releases(folder),
            None => {
                let url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
                agent(Duration::from_secs(20))
                    .get(&url)
                    .header("Accept", "application/vnd.github+json")
                    .call()
                    .map_err(|e| match e {
                        ureq::Error::StatusCode(404) => format!("Couldn't find {repo} on GitHub."),
                        ureq::Error::StatusCode(403 | 429) => "GitHub is limiting update checks. Try again in a few minutes.".into(),
                        e => format!("Couldn't reach GitHub ({e})."),
                    })
                    .and_then(|mut r| r.body_mut().read_json::<Value>().map_err(|e| e.to_string()))
            }
        };
        let result = list.and_then(|v| pick_release(&v, &self.state().current));
        self.set(|s| match result {
            Ok(Some(r)) => {
                s.status = "available".into();
                s.latest = Some(r);
            }
            Ok(None) => {
                s.status = "up-to-date".into();
                s.latest = None;
            }
            Err(e) => {
                s.status = "error".into();
                s.error = Some(e);
            }
        });
    }

    /// Download and check the update, get it ready, and call `quit`. On the
    /// Mac, a script swaps the new app in once this one has quit; on Windows,
    /// the app runs the installer with `run_pending` as it quits.
    pub fn install(&self, quit: impl FnOnce()) {
        let Some(latest) = self.state().latest else { return };
        if self.busy() {
            return;
        }
        let ready = if cfg!(windows) { self.prepare_windows(&latest) } else { self.prepare_mac(&latest) };
        match ready {
            Ok(()) => {
                self.set(|s| s.status = "relaunching".into());
                quit();
            }
            Err(e) => self.set(|s| {
                s.status = "error".into();
                s.error = Some(e);
            }),
        }
    }

    /// Start the checked installer, if an update is waiting. The app calls
    /// this as it quits, once everything has stopped and been saved: the
    /// installer closes anything still running, installs over this copy with
    /// a progress bar and no questions, then opens the new version.
    pub fn run_pending(&self) {
        let Some(exe) = self.pending.lock().unwrap().take() else { return };
        log::info!("update: running {}", exe.display());
        let started = std::process::Command::new(&exe)
            .args(["/P", "/R", "/UPDATE", "/ARGS", "--updated"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Err(e) = started {
            log::error!("update: couldn't start the installer: {e}");
        }
    }

    /// A fresh folder for this version's download.
    fn fresh_dir(&self, version: &str) -> Result<PathBuf, String> {
        let dir = self.dir.join(version);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    /// Compare a download's SHA-256 with the release's checksum file.
    fn verify(&self, checksum_link: &str, digest: &str) -> Result<(), String> {
        let (mut reader, _) = open_link(checksum_link, Duration::from_secs(30)).map_err(|e| format!("Couldn't get the checksum ({e})."))?;
        let mut text = String::new();
        reader.read_to_string(&mut text).map_err(|e| format!("Couldn't get the checksum ({e})."))?;
        let expected = text.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        if expected.len() != 64 || expected != digest {
            return Err("The download failed its checksum. Nothing was changed.".into());
        }
        Ok(())
    }

    fn prepare_windows(&self, latest: &Release) -> Result<(), String> {
        let (Some(asset), Some(url)) = (&latest.asset, &latest.asset_url) else {
            return Err("This release has no Windows download yet.".into());
        };
        let Some(checksum) = &latest.checksum_url else {
            return Err("This release's Windows installer has no checksum to check it against. Nothing was changed.".into());
        };
        if !asset.contains(&format!("-{}-", latest.version)) {
            return Err(format!("The download ({asset}) isn't version {}. Nothing was changed.", latest.version));
        }
        let dir = self.fresh_dir(&latest.version)?;
        self.set(|s| {
            s.status = "downloading".into();
            s.progress = 0.0;
            s.error = None;
        });
        let exe = dir.join(asset);
        let digest = self.download(url, &exe, latest.size)?;
        self.verify(checksum, &digest)?;
        self.set(|s| s.status = "installing".into());
        *self.pending.lock().unwrap() = Some(exe);
        Ok(())
    }

    fn prepare_mac(&self, latest: &Release) -> Result<(), String> {
        let target = current_bundle().ok_or("Updates install into the Mac app only.")?;
        if target.to_string_lossy().contains("AppTranslocation") {
            return Err("Move Quiver into your Applications folder, open it from there, then update.".into());
        }
        let parent = target.parent().ok_or("no folder")?;
        if !writable(parent) {
            return Err(format!("This account can't change {}. Download the update from GitHub instead.", parent.display()));
        }
        let (Some(asset), Some(url)) = (&latest.asset, &latest.asset_url) else {
            return Err("This release has no Mac download yet.".into());
        };
        let dir = self.fresh_dir(&latest.version)?;

        self.set(|s| {
            s.status = "downloading".into();
            s.progress = 0.0;
            s.error = None;
        });
        let zip = dir.join(asset);
        let digest = self.download(url, &zip, latest.size)?;
        if let Some(sum_url) = &latest.checksum_url {
            self.verify(sum_url, &digest)?;
        }

        self.set(|s| s.status = "installing".into());
        let unpacked = dir.join("unpacked");
        std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
        run("/usr/bin/ditto", &["-x", "-k", &zip.to_string_lossy(), &unpacked.to_string_lossy()])?;
        let new_app = std::fs::read_dir(&unpacked)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("The download doesn't contain an app.")?;
        let ours = target.join("Contents/Info.plist");
        let theirs = new_app.join("Contents/Info.plist");
        if plist(&theirs, "CFBundleIdentifier")? != plist(&ours, "CFBundleIdentifier")? {
            return Err("The download is a different app. Nothing was changed.".into());
        }
        let v = plist(&theirs, "CFBundleShortVersionString")?;
        if v != latest.version {
            return Err(format!("The download is version {v}, not {}.", latest.version));
        }
        run("/usr/bin/codesign", &["--verify", "--deep", "--strict", &new_app.to_string_lossy()])
            .map_err(|e| format!("The downloaded app failed its signature check: {e}"))?;
        let _ = run("/usr/bin/xattr", &["-dr", "com.apple.quarantine", &new_app.to_string_lossy()]);

        let script = dir.join("install.sh");
        std::fs::write(&script, INSTALL_SCRIPT).map_err(|e| e.to_string())?;
        let log = self.dir.parent().unwrap_or(&self.dir).join("update.log");
        let mut cmd = std::process::Command::new("/bin/bash");
        cmd.arg(&script).arg(std::process::id().to_string()).arg(&target).arg(&new_app).arg(&log);
        cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.spawn().map_err(|e| format!("Couldn't start the installer: {e}"))?;
        Ok(())
    }

    fn download(&self, url: &str, dest: &Path, size: u64) -> Result<String, String> {
        let (mut reader, length) = open_link(url, Duration::from_secs(600))?;
        let total = length.unwrap_or(size).max(1);
        let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut got = 0u64;
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("Download failed ({e})."))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| e.to_string())?;
            got += n as u64;
            self.set(|s| s.progress = (got as f32 / total as f32).min(1.0));
        }
        Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// The running app's bundle (…/Quiver.app), if running from one.
pub fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?.to_path_buf();
    bundle.extension().is_some_and(|e| e == "app").then_some(bundle)
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".quiver-write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        Ok(text)
    } else {
        Err(text.trim().to_string())
    }
}

fn plist(path: &Path, key: &str) -> Result<String, String> {
    run("/usr/bin/plutil", &["-extract", key, "raw", "-o", "-", &path.to_string_lossy()]).map(|s| s.trim().to_string())
}

const INSTALL_SCRIPT: &str = r#"#!/bin/bash
# Quiver updater: wait for the app to quit, swap the bundle, reopen it.
APP_PID="$1"; TARGET="$2"; NEW_APP="$3"; LOG="$4"
exec >>"$LOG" 2>&1
echo "[$(date)] waiting for $APP_PID to quit"
for _ in $(seq 1 300); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.1; done
pkill -f "$TARGET/Contents/MacOS/" 2>/dev/null
sleep 0.5
BACKUP="$(dirname "$TARGET")/.$(basename "$TARGET").previous"
rm -rf "$BACKUP"
RESULT=failed
if mv "$TARGET" "$BACKUP"; then
  if mv "$NEW_APP" "$TARGET"; then
    rm -rf "$BACKUP"
    RESULT=ok
    echo "[$(date)] installed $TARGET"
  else
    echo "[$(date)] could not move the new app into place; restoring"
    mv "$BACKUP" "$TARGET"
  fi
else
  echo "[$(date)] could not move the current app aside (App Management permission?)"
fi
xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null
if [ "$RESULT" = ok ]; then
  open "$TARGET" --args --updated
else
  open "$TARGET" --args "--update-failed=$NEW_APP"
fi
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_the_newest_installable_release() {
        let list = json!([
            { "tag_name": "v2.1.0-beta.1", "prerelease": true, "assets": [] },
            { "tag_name": "v2.0.1", "name": "Overlay Studio 2.0.1", "html_url": "https://x/2.0.1", "assets": [
                { "name": "Overlay-Studio-2.0.1-mac-arm64.zip", "browser_download_url": "https://x/a.zip", "size": 1000 },
                { "name": "Overlay-Studio-2.0.1-mac-arm64.zip.sha256", "browser_download_url": "https://x/a.zip.sha256" }
            ]},
            { "tag_name": "v1.2.0", "assets": [] },
            { "tag_name": "v9.0.0", "draft": true, "assets": [] }
        ]);
        let r = pick_release(&list, "2.0.0").unwrap().unwrap();
        assert_eq!(r.version, "2.0.1");
        assert_eq!(r.asset.as_deref(), Some("Overlay-Studio-2.0.1-mac-arm64.zip"));
        assert_eq!(r.checksum_url.as_deref(), Some("https://x/a.zip.sha256"));
        assert_eq!(pick_release(&list, "2.0.1").unwrap(), None);
        assert_eq!(pick_release(&list, "3.0.0").unwrap(), None);
    }

    #[test]
    fn takes_quivers_download_when_a_release_has_two() {
        let list = json!([
            { "tag_name": "v3.0.0", "assets": [
                { "name": "Overlay-Studio-3.0.0-mac-arm64.zip", "browser_download_url": "https://x/legacy.zip" },
                { "name": "Overlay-Studio-3.0.0-mac-arm64.zip.sha256", "browser_download_url": "https://x/legacy.zip.sha256" },
                { "name": "Quiver-3.0.0-mac-arm64.zip", "browser_download_url": "https://x/q.zip" },
                { "name": "Quiver-3.0.0-mac-arm64.zip.sha256", "browser_download_url": "https://x/q.zip.sha256" }
            ]}
        ]);
        let r = pick_release_for(&list, "2.1.0", Os::Mac).unwrap().unwrap();
        assert_eq!(r.asset.as_deref(), Some("Quiver-3.0.0-mac-arm64.zip"));
        assert_eq!(r.asset_url.as_deref(), Some("https://x/q.zip"));
        assert_eq!(r.checksum_url.as_deref(), Some("https://x/q.zip.sha256"));
    }

    fn releases() -> Value {
        json!([
            { "tag_name": "v2.4.0", "assets": [
                { "name": "Quiver-2.4.0-mac-arm64.zip", "browser_download_url": "https://x/m.zip" }
            ]},
            { "tag_name": "v2.3.0", "name": "Quiver 2.3.0", "assets": [
                { "name": "Quiver-2.3.0-mac-arm64.zip", "browser_download_url": "https://x/a.zip" },
                { "name": "Quiver-2.3.0-windows-x64-setup.exe", "browser_download_url": "https://x/w.exe", "size": 6000000 },
                { "name": "Quiver-2.3.0-windows-x64-setup.exe.sha256", "browser_download_url": "https://x/w.exe.sha256" }
            ]},
            { "tag_name": "v2.2.0", "assets": [
                { "name": "Overlay-Studio-2.2.0-mac-arm64.zip", "browser_download_url": "https://x/old.zip" }
            ]}
        ])
    }

    #[test]
    fn windows_takes_the_newest_release_with_an_installer() {
        // 2.4.0 has only the Mac app, so Windows skips it; the Mac doesn't.
        let r = pick_release_for(&releases(), "2.2.0", Os::Windows).unwrap().unwrap();
        assert_eq!(r.version, "2.3.0");
        assert_eq!(r.asset.as_deref(), Some("Quiver-2.3.0-windows-x64-setup.exe"));
        assert_eq!(r.asset_url.as_deref(), Some("https://x/w.exe"));
        assert_eq!(r.checksum_url.as_deref(), Some("https://x/w.exe.sha256"));
        assert_eq!(r.size, 6000000);
        assert_eq!(pick_release_for(&releases(), "2.3.0", Os::Windows).unwrap(), None);
        let mac = pick_release_for(&releases(), "2.2.0", Os::Mac).unwrap().unwrap();
        assert_eq!(mac.version, "2.4.0");
        assert_eq!(mac.asset.as_deref(), Some("Quiver-2.4.0-mac-arm64.zip"));
    }

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A number for each temporary folder, so tests running at once don't share one.
    fn unique() -> usize {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }

    /// A release folder standing in for GitHub, with a Windows installer.
    fn local_folder(tag: &str, installer: &[u8], checksum: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quiver-updates-{tag}-{}-{}", std::process::id(), unique()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = format!("Quiver-{tag}-windows-x64-setup.exe");
        std::fs::write(dir.join(&name), installer).unwrap();
        std::fs::write(dir.join(format!("{name}.sha256")), format!("{checksum}  {name}\n")).unwrap();
        let list = json!([{ "tag_name": format!("v{tag}"), "assets": [
            { "name": name, "browser_download_url": name },
            { "name": format!("{name}.sha256"), "browser_download_url": format!("{name}.sha256") },
            { "name": format!("Quiver-{tag}-mac-arm64.zip"), "browser_download_url": "https://x/m.zip" }
        ]}]);
        std::fs::write(dir.join("releases.json"), list.to_string()).unwrap();
        dir
    }

    fn updater(version: &str) -> (Updater, PathBuf) {
        let home = std::env::temp_dir().join(format!("quiver-updater-home-{version}-{}-{}", std::process::id(), unique()));
        let _ = std::fs::remove_dir_all(&home);
        (Updater::new(version, &Paths::at(&home)), home)
    }

    #[test]
    fn a_local_folder_stands_in_for_github() {
        let installer = b"MZ pretend installer";
        let folder = local_folder("2.0.1", installer, &sha256(installer));
        let (u, home) = updater("2.0.0");
        u.check(&folder.to_string_lossy());
        let st = u.state();
        assert_eq!(st.status, "available", "{:?}", st.error);
        assert_eq!(st.latest.unwrap().version, "2.0.1");

        // Names in releases.json become files in the folder; web links stay.
        let list = read_local_releases(&folder).unwrap();
        let mut latest_win = pick_release_for(&list, "2.0.0", Os::Windows).unwrap().unwrap();
        let exe = folder.join("Quiver-2.0.1-windows-x64-setup.exe");
        assert_eq!(latest_win.asset_url.as_deref(), Some(&*exe.to_string_lossy()));
        let mac = pick_release_for(&list, "2.0.0", Os::Mac).unwrap().unwrap();
        assert_eq!(mac.asset_url.as_deref(), Some("https://x/m.zip"));

        // What Windows does before quitting: download, check, and hold it.
        u.prepare_windows(&latest_win).unwrap();
        let pending = u.pending.lock().unwrap().clone().unwrap();
        assert_eq!(std::fs::read(&pending).unwrap(), installer);
        assert!(pending.starts_with(home.join("updates").join("2.0.1")));
        assert_eq!(u.state().status, "installing");

        // A download named for another version is refused.
        latest_win.version = "2.0.2".into();
        assert!(u.prepare_windows(&latest_win).unwrap_err().contains("isn't version 2.0.2"));
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_bad_checksum_installs_nothing() {
        let folder = local_folder("2.0.1", b"MZ tampered", &sha256(b"MZ the real one"));
        let (u, home) = updater("2.0.0");
        let latest = pick_release_for(&read_local_releases(&folder).unwrap(), "2.0.0", Os::Windows).unwrap().unwrap();
        let e = u.prepare_windows(&latest).unwrap_err();
        assert!(e.contains("checksum"), "{e}");
        assert!(u.pending.lock().unwrap().is_none());
        // No checksum at all is refused too.
        let mut unchecked = latest.clone();
        unchecked.checksum_url = None;
        assert!(u.prepare_windows(&unchecked).unwrap_err().contains("no checksum"));
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_repository_must_be_owner_and_name_or_a_release_folder() {
        let (u, home) = updater("2.0.0");
        u.check("not a repo");
        assert_eq!(u.state().status, "error");
        u.check(&std::env::temp_dir().join("no-such-release-folder").to_string_lossy());
        assert_eq!(u.state().status, "error");
        let _ = std::fs::remove_dir_all(&home);
    }
}
