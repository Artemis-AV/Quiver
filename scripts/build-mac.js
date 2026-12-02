#!/usr/bin/env node
'use strict';

// Builds dist/Overlay-Studio-<version>-mac-<arch>.zip (+ .sha256).
// Runs on macOS (used by the release workflow) and on Linux (cross-build).
//
//   npm run dist:mac            # arm64 (Apple Silicon)
//   ARCH=x64 npm run dist:mac   # Intel

const { execFileSync } = require('child_process');
const crypto = require('crypto');
const fs = require('fs');
const os = require('os');
const path = require('path');

const root = path.resolve(__dirname, '..');
const pkg = require(path.join(root, 'package.json'));
const arch = process.env.ARCH || 'arm64';
const isMacHost = process.platform === 'darwin';
const dist = path.join(root, 'dist');
const productName = pkg.productName;
const appId = pkg.build.appId;

// FFmpeg for RTMP encoding: a static macOS build (with VideoToolbox) taken from
// the imageio-ffmpeg wheel on PyPI, pinned and checksummed.
const FFMPEG = {
  arm64: { pkg: 'imageio-ffmpeg', version: '0.7.0', wheel: /macosx_11_0_arm64\.whl$/, member: /binaries\/ffmpeg-macos-aarch64-v[\d.]+$/ },
  x64: { pkg: 'imageio-ffmpeg', version: '0.7.0', wheel: /macosx_10_9_intel\.macosx_10_9_x86_64.*\.whl$|macosx_10_9_x86_64\.whl$/, member: /binaries\/ffmpeg-macos-x86_64-v[\d.]+$/ },
}[arch];

const log = (...a) => console.log('[build]', ...a);
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: 'inherit', ...opts });
const sha256 = (file) => crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');

function curl(url, dest) {
  run('curl', ['-fsSL', '--retry', '3', '-o', dest, url]);
}

function ensureFfmpeg() {
  const out = path.join(root, 'vendor', 'ffmpeg', `darwin-${arch}`, 'ffmpeg');
  if (fs.existsSync(out)) return out;
  log(`fetching ffmpeg from ${FFMPEG.pkg} ${FFMPEG.version}`);
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'ffmpeg-'));
  const meta = path.join(tmp, 'meta.json');
  curl(`https://pypi.org/pypi/${FFMPEG.pkg}/${FFMPEG.version}/json`, meta);
  const file = JSON.parse(fs.readFileSync(meta, 'utf8')).urls.find((u) => FFMPEG.wheel.test(u.filename));
  if (!file) throw new Error(`no ${arch} wheel for ${FFMPEG.pkg} ${FFMPEG.version}`);
  const wheel = path.join(tmp, file.filename);
  curl(file.url, wheel);
  if (sha256(wheel) !== file.digests.sha256) throw new Error('ffmpeg wheel checksum mismatch');
  const listing = execFileSync('unzip', ['-Z1', wheel]).toString().split('\n');
  const member = listing.find((m) => FFMPEG.member.test(m.trim()));
  if (!member) throw new Error('ffmpeg binary not found in wheel');
  run('unzip', ['-q', '-o', wheel, member, '-d', tmp]);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.copyFileSync(path.join(tmp, member), out);
  fs.chmodSync(out, 0o755);
  fs.rmSync(tmp, { recursive: true, force: true });
  return out;
}

// koffi loads its native code from @koromix/koffi-<platform>-<arch>. npm only
// installs the host's package, so fetch the Mac one when cross-building.
function ensureKoffiNative() {
  const name = `koffi-darwin-${arch}`;
  const installed = path.join(root, 'node_modules', '@koromix', name);
  if (fs.existsSync(installed)) return installed;
  const version = require(path.join(root, 'node_modules', 'koffi', 'package.json')).version;
  const cache = path.join(root, 'vendor', name);
  if (fs.existsSync(path.join(cache, 'package.json'))) return cache;
  log(`fetching @koromix/${name}@${version}`);
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'koffi-'));
  run('npm', ['pack', `@koromix/${name}@${version}`, '--pack-destination', tmp], { stdio: ['ignore', 'ignore', 'inherit'] });
  const tgz = fs.readdirSync(tmp).find((f) => f.endsWith('.tgz'));
  run('tar', ['xzf', path.join(tmp, tgz), '-C', tmp]);
  fs.mkdirSync(path.dirname(cache), { recursive: true });
  fs.rmSync(cache, { recursive: true, force: true });
  fs.renameSync(path.join(tmp, 'package'), cache);
  fs.rmSync(tmp, { recursive: true, force: true });
  return cache;
}

async function main() {
  const { packager } = require('@electron/packager');
  const electronVersion = require(path.join(root, 'node_modules', 'electron', 'package.json')).version;
  const ffmpeg = ensureFfmpeg();
  const koffiNative = ensureKoffiNative();

  log(`packaging ${productName} ${pkg.version} for darwin-${arch} (Electron ${electronVersion})`);
  const [outDir] = await packager({
    dir: root,
    out: dist,
    name: productName,
    platform: 'darwin',
    arch,
    electronVersion,
    appBundleId: appId,
    appVersion: pkg.version,
    buildVersion: pkg.version,
    appCategoryType: 'public.app-category.video',
    appCopyright: pkg.build.copyright,
    icon: path.join(root, 'build', 'icon.icns'),
    asar: false,
    prune: true,
    overwrite: true,
    darwinDarkModeSupport: true,
    ignore: [/^\/(dist|vendor|scripts|build|test|\.github)(\/|$)/, /^\/(README|CLAUDE)\.md$/, /^\/\.gitignore$/, /^\/Publish Release\.command$/],
    extendInfo: {
      LSUIElement: true, // engines run headless; the control app shows its Dock icon itself
      LSMinimumSystemVersion: '12.0',
      NSLocalNetworkUsageDescription: 'Overlay Studio publishes your outputs on the local network over NDI, RTMP and SRT, and serves the scoreboard to phones and tablets.',
      NSBonjourServices: ['_ndi._tcp'],
    },
  });

  const app = path.join(outDir, `${productName}.app`);
  const resources = path.join(app, 'Contents', 'Resources');
  const modules = path.join(resources, 'app', 'node_modules', '@koromix');

  // The app's only runtime dependency is koffi plus its Mac binary; drop
  // anything else the packager carried over (build tooling, other platforms).
  const nodeModules = path.join(resources, 'app', 'node_modules');
  for (const entry of fs.readdirSync(nodeModules)) {
    if (entry !== 'koffi' && entry !== '@koromix') fs.rmSync(path.join(nodeModules, entry), { recursive: true, force: true });
  }
  fs.mkdirSync(modules, { recursive: true });
  for (const entry of fs.readdirSync(modules)) {
    if (entry !== `koffi-darwin-${arch}`) fs.rmSync(path.join(modules, entry), { recursive: true, force: true });
  }
  const target = path.join(modules, `koffi-darwin-${arch}`);
  if (!fs.existsSync(target)) fs.cpSync(koffiNative, target, { recursive: true });

  // ffmpeg for RTMP
  fs.mkdirSync(path.join(resources, 'bin'), { recursive: true });
  fs.copyFileSync(ffmpeg, path.join(resources, 'bin', 'ffmpeg'));
  fs.chmodSync(path.join(resources, 'bin', 'ffmpeg'), 0o755);
  fs.writeFileSync(path.join(resources, 'THIRD_PARTY_NOTICES.txt'), NOTICES);

  // Ad-hoc signature, so Apple Silicon will run it and Gatekeeper can check it.
  if (isMacHost) {
    run('codesign', ['--force', '--deep', '--sign', '-', app]);
    run('codesign', ['--verify', '--deep', '--strict', '--verbose=2', app]);
  } else {
    run('rcodesign', ['sign', app]);
    // (rcodesign's own verify command doesn't handle ad-hoc signatures; macOS CI verifies with codesign)
  }

  const zipName = `${productName.replace(/\s+/g, '-')}-${pkg.version}-mac-${arch}.zip`;
  const zip = path.join(dist, zipName);
  fs.rmSync(zip, { force: true });
  if (isMacHost) run('ditto', ['-c', '-k', '--sequesterRsrc', '--keepParent', app, zip]);
  else run('zip', ['-qry', '-X', zip, `${productName}.app`], { cwd: outDir });
  fs.writeFileSync(`${zip}.sha256`, `${sha256(zip)}  ${zipName}\n`);
  log(`done: ${zip} (${(fs.statSync(zip).size / 1048576).toFixed(1)} MB)`);
}

const NOTICES = `Overlay Studio includes third-party software:

FFmpeg (https://ffmpeg.org), licensed under the GNU GPL v2 or later. This build
comes from the imageio-ffmpeg project (https://github.com/imageio/imageio-ffmpeg);
its source and build scripts are available there and at https://ffmpeg.org/download.html.

Electron and Chromium (https://www.electronjs.org), MIT and BSD-style licenses;
see LICENSES.chromium.html in this bundle.

koffi (https://koffi.dev), MIT license.

Barlow typeface (https://github.com/jpt/barlow), SIL Open Font License 1.1.

Roboto typeface (https://github.com/googlefonts/roboto-classic), used by the
scorebug, SIL Open Font License 1.1.

NDI® is a registered trademark of Vizrt NDI AB. Overlay Studio does not include
the NDI runtime; it uses the one installed with NDI Tools or the NDI SDK
(https://ndi.video).
`;

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
