#!/usr/bin/env node
'use strict';

// End-to-end checks against the packaged app (the release workflow runs this
// on a Mac runner before publishing):
//   1. RTMP: the engine renders test/fixtures/testpage.html and serves it from
//      its own RTMP server; the bundled ffmpeg pulls a frame and we check that
//      see-through areas were composited over the background correctly; then
//      with a solid background (chroma green), painted behind the page itself.
//   2. SRT: the same page over SRT and RTMP at once (one encode, tee'd), pulled
//      by an SRT receiver and checked the same way; then SRT alone with a
//      passphrase, where encoding only starts once a receiver connects.
//   3. NDI (when NDI_LIB points at a libndi): the engine sends NDI and a Python
//      receiver checks the resolution and straight (non-premultiplied) alpha,
//      then that a solid background makes NDI opaque.
//   4. Scoreboard: the control app's scoreboard server reads a fake ScoreSight
//      feed, and an engine renders the scorebug page from it.
//   5. Rename: a copy left by an update from Overlay Relay moves its settings
//      and (packaged) renames its bundle to Overlay Studio.
//   6. UI: the control app starts with outputs and saves screenshots.
// Artifacts (frames, screenshot, logs) land in ./smoke.

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const http = require('http');
const os = require('os');
const path = require('path');

const root = path.resolve(__dirname, '..');
const pkg = require(path.join(root, 'package.json'));
const arch = process.env.ARCH || process.arch;
const appPath = process.env.APP_PATH || path.join(root, 'dist', `${pkg.productName}-darwin-${arch}`, `${pkg.productName}.app`);
// SMOKE_DEV=1 runs the same checks against the unpackaged app (e.g. on Linux under xvfb).
const dev = !!process.env.SMOKE_DEV;
const exe = dev ? path.join(root, 'node_modules', 'electron', 'dist', 'electron') : path.join(appPath, 'Contents', 'MacOS', pkg.productName);
const exePrefix = dev ? [root, '--no-sandbox'] : [];
const ffmpeg = dev ? 'ffmpeg' : path.join(appPath, 'Contents', 'Resources', 'bin', 'ffmpeg');
const page = `file://${path.join(root, 'test', 'fixtures', 'testpage.html')}`;
const out = path.join(root, 'smoke');
fs.mkdirSync(out, { recursive: true });

let failures = 0;
const check = (label, ok, detail = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${label}${detail ? `  (${detail})` : ''}`);
  if (!ok) failures++;
};
const near = (a, b, tol = 16) => a.every((v, i) => Math.abs(v - b[i]) <= tol);

function startEngine(args, logName) {
  const proc = spawn(exe, [...exePrefix, '--engine', '--json', ...args], { stdio: ['pipe', 'pipe', 'pipe'] });
  const messages = [];
  const logFile = fs.createWriteStream(path.join(out, logName));
  let buf = '';
  proc.stdout.on('data', (d) => {
    logFile.write(d);
    buf += d;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 1);
      if (line.startsWith('{')) { try { messages.push(JSON.parse(line)); } catch { /* ignore */ } }
    }
  });
  proc.stderr.on('data', (d) => logFile.write(d));
  const waitFor = (pred, ms) => new Promise((resolve) => {
    const t0 = Date.now();
    const tick = () => {
      const m = messages.find(pred);
      if (m) return resolve(m);
      if (Date.now() - t0 > ms || proc.exitCode !== null) return resolve(null);
      setTimeout(tick, 200);
    };
    tick();
  });
  const stop = () => new Promise((resolve) => {
    if (proc.exitCode !== null) return resolve();
    proc.once('exit', resolve);
    proc.kill('SIGTERM');
    setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* ignore */ } resolve(); }, 5000);
  });
  return { proc, messages, waitFor, stop };
}

function grabFrame(url) {
  // Frame 20, as raw RGB.
  return execFileSync(ffmpeg, ['-hide_banner', '-loglevel', 'error', '-rw_timeout', '15000000', '-i', url,
    '-vf', 'select=gte(n\\,20)', '-frames:v', '1', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], { maxBuffer: 64 * 1024 * 1024, timeout: 60000 });
}

// An SRT receiver: an ffmpeg built with libsrt, or srt-live-transmit (the
// bundled ffmpeg has no SRT; CI installs the SRT tools with Homebrew).
const has = (cmd, args) => { try { return execFileSync(cmd, args, { stdio: ['ignore', 'pipe', 'ignore'] }).toString(); } catch { return null; } };
// SMOKE_SRT_TOOL=1 uses the SRT tools even where ffmpeg has SRT; SRT_LIVE_TRANSMIT picks the binary.
const SLT = process.env.SRT_LIVE_TRANSMIT || 'srt-live-transmit';
const srtFfmpeg = process.env.SMOKE_SRT_TOOL ? null : [ffmpeg, 'ffmpeg'].find((f) => /^\s*srt\s*$/m.test(has(f, ['-hide_banner', '-protocols']) || '')) || null;
const srtTool = has(SLT, ['-version']) !== null;

function grabFrameSrt(port, { passphrase = '', frame = 20 } = {}) {
  const pass = passphrase ? `&passphrase=${encodeURIComponent(passphrase)}` : '';
  const decode = ['-vf', `select=gte(n\\,${frame})`, '-frames:v', '1', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'];
  if (srtFfmpeg) {
    return execFileSync(srtFfmpeg, ['-hide_banner', '-loglevel', 'error', '-probesize', '65536', '-analyzeduration', '500000',
      '-i', `srt://127.0.0.1:${port}?mode=caller&latency=120000${pass}`, ...decode], { maxBuffer: 64 * 1024 * 1024, timeout: 60000 });
  }
  // Record a few seconds of TS, then decode a frame from the file.
  const ts = path.join(out, `srt-${port}.ts`);
  execFileSync('/bin/sh', ['-c', `"${SLT}" -q -t:6 "srt://127.0.0.1:${port}?mode=caller&latency=120${pass}" file://con > "${ts}"`], { timeout: 30000 });
  return execFileSync(ffmpeg, ['-hide_banner', '-loglevel', 'error', '-i', ts, ...decode], { maxBuffer: 64 * 1024 * 1024, timeout: 60000 });
}

function checkTestPage(label, frame, bg = [0, 0, 0]) {
  const px = (x, y) => [...frame.subarray((y * 1280 + x) * 3, (y * 1280 + x) * 3 + 3)];
  check(`${label}: frame size`, frame.length === 1280 * 720 * 3, `${frame.length} bytes`);
  check(`${label}: transparent area shows the background`, near(px(100, 400), bg), JSON.stringify(px(100, 400)));
  check(`${label}: opaque white stays white`, near(px(140, 90), [255, 255, 255]), JSON.stringify(px(140, 90)));
  check(`${label}: 50% red composites over the background`, near(px(400, 90), [Math.round(255 * 0.5 + bg[0] * 0.5), Math.round(bg[1] * 0.5), Math.round(bg[2] * 0.5)]), JSON.stringify(px(400, 90)));
}

async function rtmpTest() {
  const e = startEngine(['--no-ndi', '--name=Smoke', `--url=${page}`, '--width=1280', '--height=720', '--fps=30', '--rtmp-port=19350', '--bg=#000000'], 'engine-rtmp.log');
  const server = await e.waitFor((m) => m.type === 'rtmp-server', 60000);
  check('RTMP: server started', !!server, server ? server.urls.join(' ') : 'no rtmp-server message');
  const loaded = await e.waitFor((m) => m.type === 'page' && m.state === 'loaded', 30000);
  check('RTMP: page loaded', !!loaded);
  await new Promise((r) => setTimeout(r, 3000));
  const encoder = e.messages.filter((m) => m.type === 'encoder').pop();
  check('RTMP: encoder running', !!encoder, encoder ? `${encoder.encoder} at ${encoder.bitrateKbps} kbps` : '');
  try {
    const frame = grabFrame('rtmp://127.0.0.1:19350/live/smoke');
    const px = (x, y) => [...frame.subarray((y * 1280 + x) * 3, (y * 1280 + x) * 3 + 3)];
    fs.writeFileSync(path.join(out, 'rtmp-frame.rgb'), frame);
    check('RTMP: frame size', frame.length === 1280 * 720 * 3, `${frame.length} bytes`);
    check('RTMP: transparent area shows the background', near(px(100, 400), [0, 0, 0]), JSON.stringify(px(100, 400)));
    check('RTMP: opaque white stays white', near(px(140, 90), [255, 255, 255]), JSON.stringify(px(140, 90)));
    check('RTMP: 50% red composites to half red', near(px(400, 90), [127, 0, 0]), JSON.stringify(px(400, 90)));
    check('RTMP: 25% green composites to quarter green', near(px(660, 90), [0, 64, 0]), JSON.stringify(px(660, 90)));
  } catch (err) {
    check('RTMP: pull a frame with ffmpeg', false, err.message.split('\n')[0]);
  }
  const stats = e.messages.filter((m) => m.type === 'encoder-stats').pop();
  check('RTMP: feeding the encoder at ~30 fps', !!stats && stats.fps > 25, stats ? `${stats.fps} fps` : '');
  await e.stop();
}

// A solid background (like chroma green) is painted behind the page itself, so
// it reaches every feed. The RTMP background is set to red here to tell the two apart.
async function solidBgTest() {
  const e = startEngine(['--no-ndi', '--name=Smoke Solid', `--url=${page}`, '--width=1280', '--height=720', '--fps=30',
    '--rtmp-port=19353', '--rtmp-key=smoke-solid', '--bg=#ff0000', '--solid-bg=#00ff00'], 'engine-solid.log');
  await e.waitFor((m) => m.type === 'rtmp-server', 60000);
  await e.waitFor((m) => m.type === 'page' && m.state === 'loaded', 30000);
  await new Promise((r) => setTimeout(r, 2000));
  try {
    const frame = grabFrame('rtmp://127.0.0.1:19353/live/smoke-solid');
    fs.writeFileSync(path.join(out, 'solid-frame.rgb'), frame);
    checkTestPage('Solid background', frame, [0, 255, 0]);
  } catch (err) {
    check('Solid background: pull a frame', false, err.message.split('\n')[0]);
  }
  await e.stop();
}

async function srtTest() {
  if (!srtFfmpeg && !srtTool) {
    console.log('SKIP  SRT (no SRT receiver: install the SRT tools, e.g. brew install srt)');
    return;
  }
  // SRT and RTMP together, one encode.
  const e = startEngine(['--no-ndi', '--name=Smoke SRT', `--url=${page}`, '--width=1280', '--height=720', '--fps=30',
    '--srt-port=19390', '--rtmp-port=19352', '--rtmp-key=smoke-srt', '--bg=#204060'], 'engine-srt.log');
  const server = await e.waitFor((m) => m.type === 'srt-server', 60000);
  check('SRT: listener started', !!server, server ? server.urls.join(' ') : 'no srt-server message');
  await e.waitFor((m) => m.type === 'page' && m.state === 'loaded', 30000);
  await new Promise((r) => setTimeout(r, 2000));
  try {
    const frame = grabFrameSrt(19390);
    fs.writeFileSync(path.join(out, 'srt-frame.rgb'), frame);
    checkTestPage('SRT', frame, [0x20, 0x40, 0x60]);
  } catch (err) {
    check('SRT: pull a frame', false, err.message.split('\n')[0]);
  }
  await new Promise((r) => setTimeout(r, 1200)); // the grab blocked our event loop: read what the engine said meanwhile
  check('SRT: the receiver was counted', e.messages.some((m) => m.type === 'srt-stats' && m.receivers > 0));
  try {
    checkTestPage('RTMP alongside SRT', grabFrame('rtmp://127.0.0.1:19352/live/smoke-srt'), [0x20, 0x40, 0x60]);
  } catch (err) {
    check('RTMP alongside SRT: pull a frame', false, err.message.split('\n')[0]);
  }
  await e.stop();

  // SRT alone, encrypted: idle until a receiver connects.
  const pass = 'smoke-test-passphrase';
  const e2 = startEngine(['--no-ndi', '--name=Smoke SRT2', `--url=${page}`, '--width=1280', '--height=720', '--fps=30',
    '--srt-port=19391', `--srt-passphrase=${pass}`], 'engine-srt2.log');
  await e2.waitFor((m) => m.type === 'srt-server', 60000);
  await e2.waitFor((m) => m.type === 'page' && m.state === 'loaded', 30000);
  await new Promise((r) => setTimeout(r, 1500));
  check('SRT only: no encoding before a receiver connects', !e2.messages.some((m) => m.type === 'encoder'));
  try {
    checkTestPage('SRT encrypted', grabFrameSrt(19391, { passphrase: pass }));
  } catch (err) {
    check('SRT encrypted: pull a frame', false, err.message.split('\n')[0]);
  }
  await new Promise((r) => setTimeout(r, 1200));
  check('SRT only: encoding started for the receiver', e2.messages.some((m) => m.type === 'encoder'));
  await e2.stop();
}

async function ndiTest() {
  const lib = process.env.NDI_LIB;
  if (!lib || !fs.existsSync(lib)) {
    console.log('SKIP  NDI (set NDI_LIB to a libndi to run it)');
    return;
  }
  const e = startEngine(['--name=Smoke NDI', `--url=${page}`, '--width=1280', '--height=720', '--fps=29.97', `--ndi-lib=${lib}`], 'engine-ndi.log');
  const ready = await e.waitFor((m) => m.type === 'ndi', 60000);
  check('NDI: runtime loaded through koffi', !!ready, ready ? `NDI ${ready.version}` : '');
  await e.waitFor((m) => m.type === 'page' && m.state === 'loaded', 30000);
  let res = {};
  try {
    const py = process.env.PYTHON || 'python3';
    const raw = execFileSync(py, [path.join(root, 'test', 'ndi_receive.py'), 'Smoke NDI', '3', path.join(out, 'ndi-frame.png')], { timeout: 90000 }).toString();
    res = JSON.parse(raw.trim().split('\n').pop());
  } catch (err) {
    check('NDI: receiver ran', false, err.message.split('\n')[0]);
  }
  check('NDI: source discovered', !!res.found, res.source || '');
  if (res.pixels) {
    check('NDI: 1280x720 BGRA at 30000/1001', res.width === 1280 && res.height === 720 && res.fourcc === 0x41524742 && res.rate === '30000/1001', `${res.width}x${res.height} fourcc=${res.fourcc} rate=${res.rate}`);
    check('NDI: transparent area has alpha 0', res.pixels.transparent[3] === 0, JSON.stringify(res.pixels.transparent));
    check('NDI: white is opaque white', near(res.pixels.white, [255, 255, 255, 255], 8), JSON.stringify(res.pixels.white));
    check('NDI: 50% red is straight alpha (R≈255, A≈128)', near(res.pixels.red50, [255, 0, 0, 128], 10), JSON.stringify(res.pixels.red50));
    check('NDI: 25% green is straight alpha (G≈255, A≈64)', near(res.pixels.green25, [0, 255, 0, 64], 12), JSON.stringify(res.pixels.green25));
  }
  await new Promise((r) => setTimeout(r, 1500)); // let the engine's output catch up after the blocking receiver
  // Median of the full one-second windows while a receiver was connected. CI
  // runners are small VMs shared with the receiver, so this checks the
  // ballpark rather than benchmarking.
  const windows = e.messages.filter((m) => m.type === 'stats' && m.connections > 0 && m.fps > 0).map((m) => m.fps);
  const median = windows.length ? [...windows].sort((a, b) => a - b)[Math.floor(windows.length / 2)] : 0;
  check('NDI: sending at about the requested rate', median >= 20, `median ${median} fps over ${windows.length} windows: ${windows.join(', ')}`);
  await e.stop();

  // With a solid background, NDI is opaque: see-through areas carry the color.
  const s = startEngine(['--name=Smoke NDI Solid', `--url=${page}`, '--width=1280', '--height=720', '--fps=29.97', `--ndi-lib=${lib}`, '--solid-bg=#00ff00'], 'engine-ndi-solid.log');
  await s.waitFor((m) => m.type === 'page' && m.state === 'loaded', 60000);
  let solid = {};
  try {
    const py = process.env.PYTHON || 'python3';
    const raw = execFileSync(py, [path.join(root, 'test', 'ndi_receive.py'), 'Smoke NDI Solid', '3', path.join(out, 'ndi-solid-frame.png')], { timeout: 90000 }).toString();
    solid = JSON.parse(raw.trim().split('\n').pop());
  } catch (err) {
    check('NDI solid background: receiver ran', false, err.message.split('\n')[0]);
  }
  if (solid.pixels) {
    check('NDI solid background: see-through area is opaque green', near(solid.pixels.transparent, [0, 255, 0, 255], 8), JSON.stringify(solid.pixels.transparent));
    check('NDI solid background: 50% red is blended over the green', near(solid.pixels.red50, [128, 128, 0, 255], 12), JSON.stringify(solid.pixels.red50));
  } else {
    check('NDI solid background: frame received', false, JSON.stringify(solid).slice(0, 200));
  }
  await s.stop();
}

// The scoreboard end to end: a fake ScoreSight feed -> the control app's
// scoreboard -> an output rendering the scorebug -> RTMP -> pixels.
async function scoreboardTest() {
  const feed = http.createServer((req, res) => {
    res.writeHead(200, { 'Content-Type': 'text/xml; charset=utf-8' });
    res.end('<data><result name="Home Score" result="42" result_state="Success" x="0" y="0" width="1" height="1" />'
      + '<result name="Away Score" result="39" result_state="SameNoChange" x="0" y="0" width="1" height="1" />'
      + '<result name="Time" result="4:12" result_state="Success" x="0" y="0" width="1" height="1" />'
      + '<result name="Period" result="2" result_state="Success" x="0" y="0" width="1" height="1" /></data>');
  });
  await new Promise((r) => feed.listen(18199, '127.0.0.1', r));
  const data = fs.mkdtempSync(path.join(os.tmpdir(), 'or-smoke-sb-'));
  fs.writeFileSync(path.join(data, 'config.json'), JSON.stringify({
    version: 1,
    outputs: [{ id: 'sb', name: 'Smoke Scorebug', url: 'http://127.0.0.1:18198/scorebug', width: 1280, height: 720, fps: '30', ndi: false, rtmp: true, rtmpKey: 'smoke-scorebug', background: '#000000', autostart: true }],
    settings: { rtmpPort: 19354, previews: true, updates: { auto: false } },
    scoreboard: {
      port: 18198,
      source: { enabled: true, url: 'http://127.0.0.1:18199/xml', intervalMs: 200 },
      teams: { home: { name: 'Hornets', color: '#9038a6' }, away: { name: 'Tigers', color: '#498edc' } },
    },
  }));
  const shot = path.join(out, 'ui-scoreboard.png');
  const proc = spawn(exe, exePrefix, {
    env: { ...process.env, OR_USER_DATA: data, OR_UI_HASH: 'scoreboard', OR_SCREENSHOT: shot, OR_SCREENSHOT_DELAY: '8000', OR_KEEP_OPEN: '1' },
    stdio: ['ignore', fs.openSync(path.join(out, 'ui-sb.log'), 'w'), fs.openSync(path.join(out, 'ui-sb-err.log'), 'w')],
  });
  const get = (url, opts = {}) => new Promise((resolve) => {
    const req = http.request(url, { method: opts.method || 'GET', headers: opts.body ? { 'Content-Type': 'application/json' } : {} }, (res) => {
      let body = '';
      res.on('data', (d) => { body += d; });
      res.on('end', () => resolve({ status: res.statusCode, type: res.headers['content-type'] || '', body }));
    });
    req.on('error', (err) => resolve({ status: 0, body: err.message }));
    req.end(opts.body ? JSON.stringify(opts.body) : undefined);
  });
  await new Promise((r) => setTimeout(r, 9000));
  try {
    const page = await get('http://127.0.0.1:18198/scorebug');
    check('Scoreboard: scorebug page served', page.status === 200 && /text\/html/.test(page.type), `${page.status} ${page.type}`);
    const key = JSON.parse(fs.readFileSync(path.join(data, 'config.json'), 'utf8')).scoreboard.key;
    const denied = await get('http://127.0.0.1:18198/api/state');
    check('Scoreboard: control API needs the key', denied.status === 401, String(denied.status));
    const st = await get(`http://127.0.0.1:18198/api/state?key=${key}`);
    const state = st.status === 200 ? JSON.parse(st.body) : null;
    check('Scoreboard: reads the ScoreSight feed', !!state && state.fields.homeScore.value === 42 && state.fields.period.value === '2nd' && state.fields.clock.value === '4:12',
      state ? `home ${state.fields.homeScore.value}, ${state.fields.period.value}, ${state.fields.clock.value}, feed ${state.source.state}` : st.body);

    // Pixels: 720p is the 1080p layout at 2/3. The bar sits at y 920..1016 (1080p),
    // starting at x 272: logo tile, name, score; the clock ends at x 1648.
    const at = (frame, x, y) => {
      const px = Math.round((x * 2) / 3);
      const py = Math.round((y * 2) / 3);
      return [...frame.subarray((py * 1280 + px) * 3, (py * 1280 + px) * 3 + 3)];
    };
    const frame = grabFrame('rtmp://127.0.0.1:19354/live/smoke-scorebug');
    fs.writeFileSync(path.join(out, 'scorebug-frame.rgb'), frame);
    check('Scoreboard: logo tile in the dark home color', near(at(frame, 282, 968), [98, 38, 113], 20), JSON.stringify(at(frame, 282, 968)));
    check('Scoreboard: score box is light', at(frame, 678, 968).every((v) => v > 200), JSON.stringify(at(frame, 678, 968)));
    check('Scoreboard: clock box is black', near(at(frame, 1638, 968), [10, 10, 10], 16), JSON.stringify(at(frame, 1638, 968)));
    check('Scoreboard: transparent above the bar', near(at(frame, 282, 600), [0, 0, 0], 8), JSON.stringify(at(frame, 282, 600)));

    // Take it off air from the API; the output follows.
    const off = await get(`http://127.0.0.1:18198/api/update?key=${key}`, { method: 'POST', body: { show: { bug: false } } });
    check('Scoreboard: off-air request accepted', off.status === 200 && JSON.parse(off.body).ok, off.body);
    await new Promise((r) => setTimeout(r, 2000));
    const after = grabFrame('rtmp://127.0.0.1:19354/live/smoke-scorebug');
    check('Scoreboard: the output shows nothing once off air', near(at(after, 282, 968), [0, 0, 0], 8), JSON.stringify(at(after, 282, 968)));
  } catch (err) {
    check('Scoreboard: end to end', false, err.message.split('\n')[0]);
  }
  check('Scoreboard: control panel screenshot saved', fs.existsSync(shot) && fs.statSync(shot).size > 10000, shot);
  await new Promise((resolve) => {
    if (proc.exitCode !== null) return resolve();
    proc.once('exit', resolve);
    proc.kill('SIGTERM');
    setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* ignore */ } resolve(); }, 8000);
  });
  feed.close();
}

// Publish Release.command runs its script on the Node built into the app.
function publisherTest() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'or-smoke-pub-'));
  const script = path.join(tmp, 'publish.js');
  execFileSync('/bin/sh', ['-c', `sed -n '/^\\/\\/ ---- publisher ----$/,$p' "$1" > "$2"`, 'sh', path.join(root, 'Publish Release.command'), script]);
  let out = '';
  try {
    out = execFileSync(exe, [script, '--self-test'], { env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' }, timeout: 30000 }).toString().trim();
  } catch (err) {
    out = err.message.split('\n')[0];
  }
  check('Publish Release: runs on the app\'s built-in Node', /^ok: Node \d+.* fetch function$/.test(out), out);
  fs.rmSync(tmp, { recursive: true, force: true });
}

// Overlay Relay -> Overlay Studio. An update from Overlay Relay leaves the new
// app named "Overlay Relay.app", with its settings in .../Overlay Relay. On its
// first launch the settings move to the new folder and, packaged on a Mac, the
// app renames its bundle and relaunches from there.
async function renameTest() {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'or-rename-'));
  const oldData = path.join(tmp, 'data', 'Overlay Relay');
  const newData = path.join(tmp, 'data', pkg.productName);
  fs.mkdirSync(path.join(oldData, 'scoreboard', 'logos'), { recursive: true });
  fs.writeFileSync(path.join(oldData, 'scoreboard', 'logos', 'home.png'), 'not really a logo');
  fs.writeFileSync(path.join(oldData, 'config.json'), JSON.stringify({
    version: 1,
    outputs: [{ id: 'm', name: 'Migrated', url: page, width: 1280, height: 720, fps: '30', ndi: false, srt: true, srtPort: 19395, autostart: false }],
    settings: { rtmpPort: 19357, updates: { auto: false, repo: 'Artemis-AV/overlay-relay' } },
  }));
  const shot = path.join(out, 'ui-renamed.png');
  let launch = exe;
  let oldApp = null;
  let newApp = null;
  if (!dev) {
    oldApp = path.join(tmp, 'Overlay Relay.app');
    newApp = path.join(tmp, `${pkg.productName}.app`);
    execFileSync('/usr/bin/ditto', [appPath, oldApp]);
    launch = path.join(oldApp, 'Contents', 'MacOS', pkg.productName);
  }
  const proc = spawn(launch, exePrefix, {
    env: { ...process.env, OR_USER_DATA: newData, OR_SCREENSHOT: shot, OR_SCREENSHOT_DELAY: '5000' },
    stdio: ['ignore', fs.openSync(path.join(out, 'ui-renamed.log'), 'w'), fs.openSync(path.join(out, 'ui-renamed-err.log'), 'w')],
  });
  const exited = new Promise((resolve) => proc.once('exit', resolve));
  // Packaged, the first process renames the bundle and exits; the relaunched
  // copy takes the screenshot.
  const t0 = Date.now();
  while (!fs.existsSync(shot) && Date.now() - t0 < 60000) await sleep(500);
  if (dev) {
    await Promise.race([exited, sleep(15000)]);
  } else {
    const running = () => { try { execFileSync('pgrep', ['-f', `${newApp}/Contents/MacOS/`]); return true; } catch { return false; } };
    const t1 = Date.now();
    while (running() && Date.now() - t1 < 20000) await sleep(500);
  }
  try { proc.kill('SIGKILL'); } catch { /* already gone */ }

  if (!dev) check('Rename: the app renamed its bundle and reopened from it', fs.existsSync(newApp) && !fs.existsSync(oldApp), fs.readdirSync(tmp).join(', '));
  check('Rename: the app opened after the rename', fs.existsSync(shot) && fs.statSync(shot).size > 10000, shot);
  let cfg = null;
  try { cfg = JSON.parse(fs.readFileSync(path.join(newData, 'config.json'), 'utf8')); } catch { /* checked below */ }
  check('Rename: settings moved to the new folder', !!cfg && !fs.existsSync(oldData), fs.readdirSync(path.join(tmp, 'data')).join(', '));
  check('Rename: outputs and logos came along', !!cfg && cfg.outputs.some((o) => o.name === 'Migrated') && fs.existsSync(path.join(newData, 'scoreboard', 'logos', 'home.png')));
  check('Rename: updates come from the renamed repository', !!cfg && cfg.settings.updates.repo === 'Artemis-AV/overlay-studio', cfg ? cfg.settings.updates.repo : '');
  fs.rmSync(tmp, { recursive: true, force: true });
}

async function uiTest() {
  const data = fs.mkdtempSync(path.join(os.tmpdir(), 'or-smoke-'));
  const ndi = !!process.env.NDI_LIB;
  fs.writeFileSync(path.join(data, 'config.json'), JSON.stringify({
    version: 1,
    outputs: [
      { id: 'a', name: 'Scorebug', url: page, width: 1920, height: 1080, fps: '29.97', ndi, rtmp: true, rtmpKey: 'scorebug', autostart: true },
      { id: 'b', name: 'Lower thirds', url: 'https://example.com/', width: 1920, height: 1080, fps: '59.94', ndi: true, rtmp: false, autostart: false },
    ],
    settings: { ndiLibPath: process.env.NDI_LIB || '', rtmpPort: 19351, previews: true, updates: { auto: false } },
  }));
  const shot = path.join(out, 'ui.png');
  const proc = spawn(exe, exePrefix, {
    env: { ...process.env, OR_USER_DATA: data, OR_SCREENSHOT: shot, OR_SCREENSHOT_DELAY: '9000' },
    stdio: ['ignore', fs.openSync(path.join(out, 'ui.log'), 'w'), fs.openSync(path.join(out, 'ui-err.log'), 'w')],
  });
  const code = await new Promise((resolve) => {
    proc.once('exit', resolve);
    setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* ignore */ } resolve('timeout'); }, 60000);
  });
  check('UI: control app opened and quit cleanly', code === 0, `exit ${code}`);
  check('UI: screenshot saved', fs.existsSync(shot) && fs.statSync(shot).size > 10000, shot);
}

(async () => {
  console.log(`Testing ${dev ? 'the unpackaged app' : appPath}`);
  check('app bundle exists', fs.existsSync(exe));
  check('bundled ffmpeg runs', (() => { try { execFileSync(ffmpeg, ['-hide_banner', '-version']); return true; } catch { return false; } })());
  await rtmpTest();
  await solidBgTest();
  await srtTest();
  await ndiTest();
  await scoreboardTest();
  publisherTest();
  await renameTest();
  await uiTest();
  console.log(failures ? `\n${failures} check(s) failed` : '\nAll checks passed');
  process.exit(failures ? 1 : 0);
})();
