//! Updates from GitHub releases. A release is installable when it has
//! `Overlay-Studio-<version>-mac-arm64.zip` (and its `.sha256`), which the
//! release workflow publishes. Installing downloads and checks it, then a
//! small script swaps the app bundle once the app has quit, and reopens it.
//! Releases don't carry a Windows build yet, so on Windows there's never an
//! update to offer.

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
}

pub fn agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .user_agent(format!("OverlayStudio/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn parse_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.trim().trim_start_matches('v')).ok()
}

/// The newest release newer than `current`, from GitHub's release list.
pub fn pick_release(releases: &Value, current: &str) -> Result<Option<Release>, String> {
    let current = parse_version(current).ok_or("this build has no version")?;
    let list = releases.as_array().ok_or("GitHub sent something unexpected")?;
    let best = list
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false) && !r["prerelease"].as_bool().unwrap_or(false))
        .filter_map(|r| Some((parse_version(r["tag_name"].as_str()?)?, r)))
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((v, r)) = best else { return Ok(None) };
    if v <= current {
        return Ok(None);
    }
    let assets = r["assets"].as_array().cloned().unwrap_or_default();
    let zip = assets.iter().find(|a| {
        let n = a["name"].as_str().unwrap_or("").to_ascii_lowercase();
        n.ends_with("-mac-arm64.zip") || n.ends_with("-mac-universal.zip")
    });
    // Releases only carry the Mac app so far: Windows has nothing to update to.
    if cfg!(windows) {
        return Ok(None);
    }
    let name = zip.and_then(|a| a["name"].as_str()).map(str::to_string);
    let checksum = name.as_ref().and_then(|n| assets.iter().find(|a| a["name"].as_str() == Some(&format!("{n}.sha256"))));
    Ok(Some(Release {
        version: v.to_string(),
        name: r["name"].as_str().or(r["tag_name"].as_str()).unwrap_or("").to_string(),
        notes: r["body"].as_str().unwrap_or("").to_string(),
        url: r["html_url"].as_str().unwrap_or("").to_string(),
        asset_url: zip.and_then(|a| a["browser_download_url"].as_str()).map(str::to_string),
        size: zip.and_then(|a| a["size"].as_u64()).unwrap_or(0),
        asset: name,
        checksum_url: checksum.and_then(|a| a["browser_download_url"].as_str()).map(str::to_string),
    }))
}

impl Updater {
    pub fn new(version: &str, paths: &Paths) -> Updater {
        Updater {
            state: Mutex::new(UpdateState { status: "idle".into(), current: version.to_string(), ..Default::default() }),
            dir: paths.updates(),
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
        let valid = repo.split('/').count() == 2 && repo.chars().all(|c| c.is_ascii_alphanumeric() || "/_.-".contains(c));
        if !valid {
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
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
        let result = agent(Duration::from_secs(20))
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(404) => format!("Couldn't find {repo} on GitHub."),
                ureq::Error::StatusCode(403 | 429) => "GitHub is limiting update checks. Try again in a few minutes.".into(),
                e => format!("Couldn't reach GitHub ({e})."),
            })
            .and_then(|mut r| r.body_mut().read_json::<Value>().map_err(|e| e.to_string()))
            .and_then(|v| pick_release(&v, &self.state().current));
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

    /// Download and check the update, start the script that swaps it in, and
    /// call `quit`. Mac only.
    pub fn install(&self, quit: impl FnOnce()) {
        let Some(latest) = self.state().latest else { return };
        if self.busy() {
            return;
        }
        match self.prepare(&latest) {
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

    fn prepare(&self, latest: &Release) -> Result<(), String> {
        let target = current_bundle().ok_or("Updates install into the Mac app only.")?;
        if target.to_string_lossy().contains("AppTranslocation") {
            return Err("Move Overlay Studio into your Applications folder, open it from there, then update.".into());
        }
        let parent = target.parent().ok_or("no folder")?;
        if !writable(parent) {
            return Err(format!("This account can't change {}. Download the update from GitHub instead.", parent.display()));
        }
        let (Some(asset), Some(url)) = (&latest.asset, &latest.asset_url) else {
            return Err("This release has no Mac download yet.".into());
        };
        let dir = self.dir.join(&latest.version);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

        self.set(|s| {
            s.status = "downloading".into();
            s.progress = 0.0;
            s.error = None;
        });
        let zip = dir.join(asset);
        let digest = self.download(url, &zip, latest.size)?;
        if let Some(sum_url) = &latest.checksum_url {
            let text = agent(Duration::from_secs(30))
                .get(sum_url)
                .call()
                .and_then(|mut r| r.body_mut().read_to_string())
                .map_err(|e| format!("Couldn't get the checksum ({e})."))?;
            let expected = text.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            if expected.len() != 64 || expected != digest {
                return Err("The download failed its checksum. Nothing was changed.".into());
            }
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
        let mut resp = agent(Duration::from_secs(600)).get(url).call().map_err(|e| format!("Download failed ({e})."))?;
        let total = resp.body().content_length().unwrap_or(size).max(1);
        let mut reader = resp.body_mut().with_config().limit(2 * 1024 * 1024 * 1024).reader();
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

/// The running app's bundle (…/Overlay Studio.app), if running from one.
pub fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?.to_path_buf();
    bundle.extension().is_some_and(|e| e == "app").then_some(bundle)
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".overlay-studio-write-test-{}", std::process::id()));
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
# Overlay Studio updater: wait for the app to quit, swap the bundle, reopen it.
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
}
