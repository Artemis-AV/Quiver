'use strict';

// Self-updater backed by GitHub Releases.
//
// A release is installable when it has an asset named like
//   Overlay-Studio-<version>-mac-arm64.zip   (or -mac-universal.zip)
// and, ideally, "<that name>.sha256" next to it. The release workflow in
// .github/workflows/release.yml publishes exactly that.
//
// Installing: download, verify the checksum, unzip with ditto, check the
// bundle id, version and code signature, then hand off to a tiny shell script
// that waits for us to quit, swaps the app bundle in place and reopens it.

const { app, net, shell } = require('electron');
const { EventEmitter } = require('events');
const { spawn } = require('child_process');
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

function parseVersion(text) {
  const m = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/.exec(String(text || '').trim());
  if (!m) return null;
  return { major: +m[1], minor: +m[2], patch: +m[3], pre: m[4] || '', text: `${m[1]}.${m[2]}.${m[3]}${m[4] ? `-${m[4]}` : ''}` };
}

function compareVersions(a, b) {
  for (const k of ['major', 'minor', 'patch']) if (a[k] !== b[k]) return a[k] - b[k];
  if (a.pre === b.pre) return 0;
  if (!a.pre) return 1; // 1.2.0 is newer than 1.2.0-beta
  if (!b.pre) return -1;
  return a.pre.localeCompare(b.pre, undefined, { numeric: true });
}

function run(cmd, args) {
  return new Promise((resolve, reject) => {
    const p = spawn(cmd, args, { stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    p.stdout.on('data', (d) => { out += d; });
    p.stderr.on('data', (d) => { out += d; });
    p.on('error', reject);
    p.on('exit', (code) => (code === 0 ? resolve(out) : reject(new Error(out.trim() || `${cmd} exited with ${code}`))));
  });
}

function readPlistString(plist, key) {
  const m = new RegExp(`<key>${key}</key>\\s*<string>([^<]*)</string>`).exec(plist);
  return m ? m[1] : null;
}

// /Applications/Overlay Studio.app when running from a packaged build.
function currentBundle() {
  if (!app.isPackaged || process.platform !== 'darwin') return null;
  const bundle = path.resolve(process.execPath, '..', '..', '..');
  return bundle.endsWith('.app') ? bundle : null;
}

class Updater extends EventEmitter {
  constructor({ getSettings, beforeRelaunch }) {
    super();
    this.getSettings = getSettings;
    this.beforeRelaunch = beforeRelaunch;
    this.state = { status: 'idle', current: app.getVersion(), latest: null, progress: 0, error: null, checkedAt: null };
    this.timer = null;
    this.busy = false;
  }

  set(patch) {
    Object.assign(this.state, patch);
    this.emit('state', this.state);
  }

  headers(extra) {
    const { token } = this.getSettings().updates;
    const h = {
      Accept: 'application/vnd.github+json',
      'User-Agent': `OverlayStudio/${app.getVersion()}`,
      'X-GitHub-Api-Version': '2022-11-28',
      ...extra,
    };
    if (token) h.Authorization = `Bearer ${token}`;
    return h;
  }

  schedule() {
    clearInterval(this.timer);
    this.timer = null;
    if (!this.getSettings().updates.auto) return;
    setTimeout(() => this.check().catch(() => {}), 8000);
    this.timer = setInterval(() => this.check().catch(() => {}), 6 * 60 * 60 * 1000);
  }

  async check() {
    if (this.busy) return this.state;
    const { repo, prerelease } = this.getSettings().updates;
    if (!/^[\w.-]+\/[\w.-]+$/.test(repo || '')) {
      this.set({ status: 'error', error: 'Set the GitHub repository as owner/name in Settings.' });
      return this.state;
    }
    this.set({ status: 'checking', error: null });
    try {
      const res = await net.fetch(`https://api.github.com/repos/${repo}/releases?per_page=20`, { headers: this.headers(), cache: 'no-store' });
      if (res.status === 404) throw new Error(`Couldn't find ${repo}. If the repository is private, add a read-only token in Settings.`);
      if (res.status === 401) throw new Error('GitHub rejected the token. Check it in Settings.');
      if (res.status === 403 || res.status === 429) throw new Error('GitHub is rate-limiting update checks. Try again in a few minutes.');
      if (!res.ok) throw new Error(`GitHub returned HTTP ${res.status}.`);
      const releases = await res.json();
      const current = parseVersion(app.getVersion());
      const candidates = releases
        .filter((r) => !r.draft && (prerelease || !r.prerelease))
        .map((r) => ({ r, v: parseVersion(r.tag_name) }))
        .filter((x) => x.v)
        .sort((a, b) => compareVersions(b.v, a.v));
      const best = candidates[0];
      const checkedAt = Date.now();
      if (!best || compareVersions(best.v, current) <= 0) {
        this.set({ status: 'up-to-date', latest: null, checkedAt });
        return this.state;
      }
      const arch = process.arch === 'arm64' ? 'arm64' : 'x64';
      const asset = best.r.assets.find((a) => new RegExp(`-mac-(${arch}|universal)\\.zip$`, 'i').test(a.name));
      const sum = asset && best.r.assets.find((a) => a.name === `${asset.name}.sha256`);
      const latest = {
        version: best.v.text,
        name: best.r.name || best.r.tag_name,
        notes: best.r.body || '',
        url: best.r.html_url,
        publishedAt: best.r.published_at,
        asset: asset ? { name: asset.name, size: asset.size, url: asset.browser_download_url, apiUrl: asset.url } : null,
        checksum: sum ? { url: sum.browser_download_url, apiUrl: sum.url } : null,
      };
      this.set({ status: asset ? 'available' : 'available-manual', latest, checkedAt });
    } catch (err) {
      this.set({ status: 'error', error: err.message || String(err) });
    }
    return this.state;
  }

  async download(asset, dest, onProgress) {
    const { token } = this.getSettings().updates;
    const url = token ? asset.apiUrl : asset.url;
    const res = await net.fetch(url, { headers: this.headers({ Accept: 'application/octet-stream' }) });
    if (!res.ok || !res.body) throw new Error(`Download failed (HTTP ${res.status}).`);
    const total = Number(res.headers.get('content-length')) || asset.size || 0;
    const file = fs.createWriteStream(dest);
    const hash = crypto.createHash('sha256');
    let received = 0;
    const reader = res.body.getReader();
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        const chunk = Buffer.from(value);
        hash.update(chunk);
        received += chunk.length;
        if (!file.write(chunk)) await new Promise((r) => file.once('drain', r));
        if (total) onProgress(received / total);
      }
    } finally {
      await new Promise((r) => file.end(r));
    }
    return hash.digest('hex');
  }

  async install() {
    const latest = this.state.latest;
    if (this.busy || !latest || !latest.asset) return;
    const target = currentBundle();
    if (!target) {
      this.set({ status: 'error', error: 'Updates install only into the packaged Mac app.' });
      return;
    }
    if (/AppTranslocation/.test(target)) {
      this.set({ status: 'error', error: 'Move Overlay Studio into your Applications folder, open it from there, then update.' });
      return;
    }
    try {
      fs.accessSync(path.dirname(target), fs.constants.W_OK);
    } catch {
      this.set({ status: 'error', error: `This account can't write to ${path.dirname(target)}. Download the update from GitHub instead.` });
      return;
    }

    this.busy = true;
    try {
      const dir = path.join(app.getPath('userData'), 'updates', latest.version);
      fs.rmSync(dir, { recursive: true, force: true });
      fs.mkdirSync(dir, { recursive: true });

      this.set({ status: 'downloading', progress: 0, error: null });
      const zip = path.join(dir, latest.asset.name);
      const digest = await this.download(latest.asset, zip, (p) => this.set({ progress: p }));

      if (latest.checksum) {
        const { token } = this.getSettings().updates;
        const res = await net.fetch(token ? latest.checksum.apiUrl : latest.checksum.url, { headers: this.headers({ Accept: 'application/octet-stream' }) });
        const expected = (await res.text()).trim().split(/\s+/)[0].toLowerCase();
        if (!/^[0-9a-f]{64}$/.test(expected) || expected !== digest) throw new Error('The download failed its checksum. Nothing was changed.');
      }

      this.set({ status: 'installing' });
      const unpacked = path.join(dir, 'unpacked');
      fs.mkdirSync(unpacked);
      await run('/usr/bin/ditto', ['-x', '-k', zip, unpacked]);
      const appName = fs.readdirSync(unpacked).find((n) => n.endsWith('.app'));
      if (!appName) throw new Error('The download doesn\'t contain an app.');
      const newApp = path.join(unpacked, appName);

      const plist = fs.readFileSync(path.join(newApp, 'Contents', 'Info.plist'), 'utf8');
      const ourPlist = fs.readFileSync(path.join(target, 'Contents', 'Info.plist'), 'utf8');
      if (readPlistString(plist, 'CFBundleIdentifier') !== readPlistString(ourPlist, 'CFBundleIdentifier')) {
        throw new Error('The download is a different app. Nothing was changed.');
      }
      if (readPlistString(plist, 'CFBundleShortVersionString') !== latest.version) {
        throw new Error(`The download is version ${readPlistString(plist, 'CFBundleShortVersionString')}, not ${latest.version}.`);
      }
      await run('/usr/bin/codesign', ['--verify', '--deep', '--strict', newApp]).catch((err) => {
        throw new Error(`The downloaded app failed its signature check: ${err.message}`);
      });
      await run('/usr/bin/xattr', ['-dr', 'com.apple.quarantine', newApp]).catch(() => {});

      const script = path.join(dir, 'install.sh');
      fs.writeFileSync(script, INSTALL_SCRIPT, { mode: 0o755 });
      const log = path.join(app.getPath('userData'), 'update.log');
      await this.beforeRelaunch();
      const child = spawn('/bin/bash', [script, String(process.pid), target, newApp, log], { detached: true, stdio: 'ignore' });
      child.unref();
      this.set({ status: 'relaunching' });
      setTimeout(() => app.quit(), 200);
    } catch (err) {
      this.busy = false;
      this.set({ status: 'error', error: err.message || String(err) });
    }
  }

  openReleasePage() {
    if (this.state.latest && this.state.latest.url) shell.openExternal(this.state.latest.url);
  }
}

const INSTALL_SCRIPT = `#!/bin/bash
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
`;

module.exports = { Updater, parseVersion, compareVersions };
