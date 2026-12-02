'use strict';

// Engine mode: render one URL offscreen and publish it as an NDI source, an
// RTMP stream and/or an SRT stream.
//
// The control app starts one engine process per output, so a crashing page or
// a per-output GPU setting only ever affects that output. It can also be run
// by hand, like Recast's cef-ndi runtime:
//
//   "Overlay Studio.app/Contents/MacOS/Overlay Studio" --engine \
//       --name "Scorebug" --url "https://..." --width 1920 --height 1080 --fps 29.97

const { app, BrowserWindow, session, nativeImage } = require('electron');
const fs = require('fs');
const path = require('path');
const readline = require('readline');
const { Worker } = require('worker_threads');
const { parseFps, clampInt } = require('./args');
const ndi = require('./ndi');
const FB = require('./framebuffer');
const ffmpeg = require('./ffmpeg');
const { lanAddresses } = require('./rtmp/server');

const { C } = FB;
const PREVIEW_INTERVAL_MS = 500;
const PREVIEW_WIDTH = 384;

const USAGE = `Overlay Studio engine: render a web page and send it out over NDI, RTMP and/or SRT.

Usage:
  "Overlay Studio" --engine --name <name> --url <url> [options]

Options:
  --name <text>        Output name; also the NDI source name (required)
  --url <url>          Page to render, e.g. a Singular output URL (required)
  --width <px>         Output width  (default 1920)
  --height <px>        Output height (default 1080)
  --fps <rate>         23.976, 24, 25, 29.97, 30, 50, 59.94, 60... (default 30)
  --group <groups>     NDI group(s), comma separated
  --disable-gpu        Render on the CPU instead of the GPU
  --cache-path <dir>   Browser profile folder (use a unique one per running engine)
  --ndi-lib <file>     Path to libndi.dylib if it isn't found automatically
  --no-ndi             Don't publish over NDI
  --rtmp-port <port>   Also serve the output over RTMP from a built-in server,
                       at rtmp://<this machine>:<port>/live/<key>
  --rtmp-key <key>     RTMP stream key (default: the name, simplified)
  --srt-port <port>    Also serve the output over SRT; receivers connect as
                       callers to srt://<this machine>:<port>
  --srt-latency <ms>   SRT latency (default 120; a receiver may ask for more)
  --srt-passphrase <p> Encrypt SRT (10 to 79 characters). The OR_SRT_PASSPHRASE
                       environment variable works too and stays out of ps.
  --bg <#rrggbb>       Background behind transparent areas on RTMP and SRT (default #000000)
  --solid-bg <#rrggbb> Paint this color behind the page on every feed, NDI included, so
                       nothing is transparent (like chroma green, #00ff00, for a keyer)
  --bitrate <kbps>     RTMP/SRT video bitrate (default: automatic)
  --ffmpeg <file>      ffmpeg to use for RTMP/SRT encoding
`;

function slugify(s) {
  return String(s || '').toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 48) || 'output';
}

function runEngine(opts) {
  if (opts.help || opts.h) {
    process.stdout.write(USAGE);
    app.exit(0);
    return;
  }

  const json = !!opts.json;
  const name = String(opts.name || '').trim();
  const url = String(opts.url || '').trim();
  const width = clampInt(opts.width, 16, 7680, 1920) & ~1; // even sizes compress best
  const height = clampInt(opts.height, 16, 4320, 1080) & ~1;
  const fps = parseFps(opts.fps);
  const groups = typeof opts.group === 'string' ? opts.group.trim() : '';
  const useGpu = !opts['disable-gpu'];
  const wantNdi = !opts['no-ndi'];
  const rtmpFd = opts['rtmp-fd'] != null ? parseInt(opts['rtmp-fd'], 10) : null;
  const rtmpPort = opts['rtmp-port'] != null ? clampInt(opts['rtmp-port'], 1, 65535, 1935) : null;
  const wantRtmp = !!opts.rtmp || Number.isInteger(rtmpFd) || rtmpPort != null;
  const rtmpKey = slugify(opts['rtmp-key'] || name);
  const srtPort = opts['srt-port'] != null ? clampInt(opts['srt-port'], 1, 65535, 9000) : null;
  const wantSrt = srtPort != null;
  const srtLatency = clampInt(opts['srt-latency'], 20, 8000, 120);
  const srtPassphrase = typeof opts['srt-passphrase'] === 'string' ? opts['srt-passphrase'] : (process.env.OR_SRT_PASSPHRASE || '');
  delete process.env.OR_SRT_PASSPHRASE; // keep it out of the page's processes
  const background = typeof opts.bg === 'string' ? opts.bg : '#000000';
  const solidBg = /^#[0-9a-f]{6}$/i.test(String(opts['solid-bg'] || '')) ? String(opts['solid-bg']).toLowerCase() : null;
  const bitrateKbps = clampInt(opts.bitrate, 300, 100000, 0) || ffmpeg.autoBitrateKbps(width, height, fps.n, fps.d);
  let previewOn = !!opts.preview;

  const emit = (msg) => {
    if (json) {
      try { process.stdout.write(JSON.stringify(msg) + '\n'); } catch { /* parent went away */ }
      return;
    }
    const t = new Date().toTimeString().slice(0, 8);
    switch (msg.type) {
      case 'ndi': console.log(`[${t}] NDI ${msg.version} (${msg.libPath})`); break;
      case 'live': console.log(`[${t}] "${name}" ${width}x${height} @ ${fps.label} fps${msg.ndi ? ' -> NDI' : ''}${msg.rtmp ? ' -> RTMP' : ''}${msg.srt ? ' -> SRT' : ''}`); break;
      case 'page': console.log(`[${t}] Page ${msg.state}${msg.detail ? `: ${msg.detail}` : ''}`); break;
      case 'stats': if (msg.changed) console.log(`[${t}] NDI: ${msg.connections} receiver(s)${msg.program ? ', on program' : ''}${msg.preview ? ', on preview' : ''}`); break;
      case 'encoder': console.log(`[${t}] Encoder: ${msg.encoder} at ${msg.bitrateKbps} kbps`); break;
      case 'encoder-idle': console.log(`[${t}] Encoder idle: no SRT receivers`); break;
      case 'rtmp-server': console.log(`[${t}] RTMP server: ${msg.urls.join('  ')}`); break;
      case 'srt-server': console.log(`[${t}] SRT server: ${msg.urls.join('  ')}${msg.encrypted ? ' (passphrase required)' : ''}`); break;
      case 'srt-log': console.log(`[${t}] ${msg.message.replace(/^srt: /, 'SRT: ')}`); break;
      case 'srt-rejected': console.log(`[${t}] SRT: refused ${msg.address}: ${msg.why}`); break;
      case 'fatal': console.error(`[${t}] Error: ${msg.message}`); break;
      case 'warn': console.error(`[${t}] Warning: ${msg.message}`); break;
      default: break;
    }
  };

  const bail = (message, code) => {
    if (!json) process.stdout.write(USAGE + '\n');
    emit({ type: 'fatal', message });
    app.exit(code);
  };
  if (!name) return bail('Missing --name.', 4);
  if (!/^(https?|file|data):/i.test(url)) return bail('Missing or invalid --url (must start with http://, https:// or file://).', 4);
  if (!wantNdi && !wantRtmp && !wantSrt) return bail('Nothing to do: NDI is off and neither RTMP nor SRT is enabled.', 4);
  if (wantSrt && srtPassphrase && (srtPassphrase.length < 10 || srtPassphrase.length > 79)) return bail('The SRT passphrase must be 10 to 79 characters long.', 4);

  // ---- Chromium settings (must happen before "ready") ----------------------
  if (!useGpu) app.disableHardwareAcceleration();
  app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');
  app.commandLine.appendSwitch('disable-renderer-backgrounding');
  app.commandLine.appendSwitch('disable-background-timer-throttling');
  app.commandLine.appendSwitch('disable-backgrounding-occluded-windows');
  // Reusing the renderer's widget across same-site navigations keeps transparency.
  app.commandLine.appendSwitch('disable-features', 'RenderDocument,ProactivelySwapBrowsingInstance,BackForwardCache');

  // Each engine gets its own browser profile, like Recast's --cache-path.
  const cacheDir = typeof opts['cache-path'] === 'string' && opts['cache-path']
    ? path.resolve(opts['cache-path'])
    : path.join(app.getPath('userData'), 'engines', slugify(name));
  try { fs.mkdirSync(cacheDir, { recursive: true }); } catch { /* Chromium reports it */ }
  app.setPath('userData', cacheDir);
  app.setPath('sessionData', cacheDir);

  // Present a plain Chrome user agent (some sites dislike "Electron/x.y").
  app.userAgentFallback = app.userAgentFallback
    .replace(/\sElectron\/\S+/, '')
    .replace(/\s(?:overlay-studio|Overlay Studio)\/\S+/i, '');

  app.on('window-all-closed', () => { /* stay alive; the window is offscreen */ });

  let shuttingDown = false;
  let win = null;
  let reloadPage = () => {};
  let fb = null;
  let ndiWorker = null;
  let encoderWorker = null;
  let rtmpServer = null;

  const shutdown = (code = 0) => {
    if (shuttingDown) return;
    shuttingDown = true;
    if (fb) {
      Atomics.store(fb.ctrl, C.STOP, 1);
      Atomics.notify(fb.ctrl, C.STOP);
    }
    if (encoderWorker) encoderWorker.postMessage({ cmd: 'stop' });
    if (rtmpServer) rtmpServer.close();
    const pending = [ndiWorker, encoderWorker].filter(Boolean).map((w) => new Promise((r) => w.once('exit', r)));
    Promise.race([Promise.all(pending), new Promise((r) => setTimeout(r, 2500))]).then(() => app.exit(code));
  };
  process.on('SIGTERM', () => shutdown(0));
  process.on('SIGINT', () => shutdown(0));
  process.on('SIGHUP', () => shutdown(0));
  process.stdout.on('error', () => shutdown(0));

  // Commands from the control app arrive as JSON lines on stdin.
  if (json || opts['parent-watch']) {
    const rl = readline.createInterface({ input: process.stdin });
    rl.on('line', (line) => {
      let cmd;
      try { cmd = JSON.parse(line); } catch { return; }
      if (cmd.cmd === 'stop') shutdown(0);
      else if (cmd.cmd === 'reload') reloadPage();
      else if (cmd.cmd === 'preview') { previewOn = !!cmd.on; if (previewOn) schedulePreview(); }
    });
    if (opts['parent-watch']) rl.on('close', () => shutdown(0)); // parent quit or crashed
  }

  // ---- frame hand-off ---------------------------------------------------------
  let latestImage = null;
  let flushTimer = null;
  let lastFlush = 0;
  let sizeWarned = false;
  const minFlushMs = Math.max(4, (1000 * fps.d) / fps.n - 2);

  // A fully transparent frame of the given width (default: the output size).
  const blankCache = new Map();
  const blankImage = (w = width) => {
    const h = Math.max(1, Math.round((w * height) / width));
    if (!blankCache.has(w)) blankCache.set(w, nativeImage.createFromBitmap(Buffer.alloc(w * h * 4), { width: w, height: h }));
    return blankCache.get(w);
  };

  const someoneWatching = () => fb && (Atomics.load(fb.ctrl, C.NDI_CONNS) > 0 || Atomics.load(fb.ctrl, C.ENCODER_ON) === 1);

  // An output thread just started wanting frames: publish the current one now,
  // since a static page may not paint again for a while.
  const wake = () => {
    if (flushTimer) { clearTimeout(flushTimer); flushTimer = null; }
    flush();
  };

  const flush = () => {
    flushTimer = null;
    if (!latestImage || shuttingDown || !someoneWatching()) return;
    let img = latestImage;
    const size = img.getSize();
    if (size.width !== width || size.height !== height) {
      if (!sizeWarned) {
        sizeWarned = true;
        emit({ type: 'warn', message: `Page rendered at ${size.width}x${size.height}; scaling to ${width}x${height}.` });
      }
      img = img.resize({ width, height, quality: 'best' });
    }
    const bitmap = img.toBitmap();
    if (bitmap.length !== fb.frameBytes) return;
    FB.publish(fb, bitmap);
    lastFlush = Date.now();
  };

  // Paints can arrive faster than the output rate; coalesce them, but always
  // deliver the last one so the final state of an animation is never lost.
  const scheduleFlush = () => {
    if (flushTimer) return;
    flushTimer = setTimeout(flush, Math.max(0, lastFlush + minFlushMs - Date.now()));
  };

  let previewTimer = null;
  let lastPreview = 0;
  const sendPreview = () => {
    previewTimer = null;
    if (!previewOn || !latestImage || shuttingDown) return;
    lastPreview = Date.now();
    try {
      emit({ type: 'preview', data: latestImage.resize({ width: PREVIEW_WIDTH, quality: 'good' }).toDataURL() });
    } catch { /* ignore */ }
  };
  function schedulePreview() {
    if (!previewOn || previewTimer) return;
    previewTimer = setTimeout(sendPreview, Math.max(0, lastPreview + PREVIEW_INTERVAL_MS - Date.now()));
  }

  // ---- outputs -----------------------------------------------------------------
  function startNdi() {
    const libPath = ndi.findLibrary(typeof opts['ndi-lib'] === 'string' ? opts['ndi-lib'] : null);
    if (!libPath) {
      return Promise.resolve({ ok: false, code: 'ndi-missing', message: 'The NDI runtime was not found. Install NDI Tools (ndi.video/tools) or set its location in Settings.' });
    }
    return new Promise((resolve) => {
      let lastStats = null;
      const w = new Worker(path.join(__dirname, 'ndi-worker.js'), {
        workerData: { ...fbShare(), libPath, name, groups, fpsN: fps.n, fpsD: fps.d },
      });
      w.on('message', (msg) => {
        if (msg.type === 'ready') {
          ndiWorker = w;
          emit({ type: 'ndi', version: msg.version, libPath: msg.libPath });
          resolve({ ok: true });
        } else if (msg.type === 'error') {
          resolve({ ok: false, code: 'ndi-error', message: msg.message });
        } else if (msg.type === 'wake') {
          wake();
        } else if (msg.type === 'stats') {
          const changed = !lastStats || lastStats.connections !== msg.connections
            || lastStats.program !== msg.program || lastStats.preview !== msg.preview;
          lastStats = msg;
          emit({ ...msg, changed });
        }
      });
      w.on('error', (err) => {
        resolve({ ok: false, code: 'ndi-error', message: `NDI thread crashed: ${err.message}` });
        if (ndiWorker === w && !shuttingDown) {
          emit({ type: 'fatal', code: 'ndi-error', message: `NDI thread crashed: ${err.message}` });
          shutdown(2);
        }
      });
    });
  }

  // One encoder thread serves RTMP and SRT. Resolves once we know whether the
  // SRT port could be opened: { rtmp, srt, message }.
  function startEncoder() {
    const ffmpegPath = ffmpeg.findFfmpeg(typeof opts.ffmpeg === 'string' ? opts.ffmpeg : null);
    if (!ffmpegPath) {
      const what = wantRtmp && wantSrt ? 'RTMP and SRT are' : wantRtmp ? 'RTMP is' : 'SRT is';
      return Promise.resolve({ rtmp: false, srt: false, code: 'ffmpeg-missing', message: `ffmpeg was not found, so ${what} unavailable.` });
    }
    let sink = null;
    if (wantRtmp && !Number.isInteger(rtmpFd)) {
      // Standalone: host our own RTMP server.
      const { RtmpServer } = require('./rtmp/server');
      rtmpServer = new RtmpServer({ port: rtmpPort || 1935 });
      sink = rtmpServer.register(rtmpKey, name);
      rtmpServer.listen().then(() => {
        const hosts = [...lanAddresses(), '127.0.0.1'];
        emit({ type: 'rtmp-server', port: rtmpServer.port, key: rtmpKey, urls: hosts.map((h) => `rtmp://${h}:${rtmpServer.port}/live/${rtmpKey}`) });
      }).catch((err) => {
        emit({ type: 'fatal', code: 'rtmp-port', message: `Could not open RTMP port ${rtmpPort || 1935}: ${err.message}` });
        shutdown(5);
      });
    }
    const proto = wantRtmp && wantSrt ? 'RTMP/SRT' : wantRtmp ? 'RTMP' : 'SRT';
    return new Promise((resolve) => {
      let settled = false;
      const settle = (res) => { if (!settled) { settled = true; resolve(res); } };
      const w = new Worker(path.join(__dirname, 'encoder-worker.js'), {
        workerData: {
          ...fbShare(), ffmpegPath, fpsN: fps.n, fpsD: fps.d, background, bitrateKbps,
          outFd: Number.isInteger(rtmpFd) ? rtmpFd : null, encoders: ffmpeg.encoderOrder(),
          flv: wantRtmp,
          srt: wantSrt ? { port: srtPort, latencyMs: srtLatency, passphrase: srtPassphrase } : null,
        },
      });
      encoderWorker = w;
      if (!wantSrt) settle({ rtmp: true, srt: false });
      w.on('message', (msg) => {
        switch (msg.type) {
          case 'flv':
            if (!sink) break;
            if (msg.kind === 0) sink.begin();
            else sink.push({ type: msg.kind, timestamp: msg.timestamp, data: Buffer.from(msg.data.buffer, msg.data.byteOffset, msg.data.length) });
            break;
          case 'wake': wake(); break;
          case 'encoder': emit({ type: 'encoder', encoder: msg.encoder, bitrateKbps: msg.bitrateKbps }); break;
          case 'encoder-idle': emit({ type: 'encoder-idle' }); break;
          case 'stats': emit({ type: 'encoder-stats', fps: msg.fps, skipped: msg.skipped }); break;
          case 'srt-listening': {
            const hosts = [...lanAddresses(), '127.0.0.1'];
            emit({ type: 'srt-server', port: msg.port, encrypted: !!srtPassphrase, urls: hosts.map((h) => `srt://${h}:${msg.port}`) });
            settle({ rtmp: wantRtmp, srt: true });
            break;
          }
          case 'srt-error':
            settle({ rtmp: wantRtmp, srt: false, code: 'srt-port', message: msg.message });
            break;
          case 'srt-stats': emit({ type: 'srt-stats', receivers: msg.receivers, kbps: msg.kbps, peers: msg.peers }); break;
          case 'srt-log': if (!json) emit({ type: 'srt-log', message: msg.message }); break;
          case 'srt-rejected': emit({ type: 'srt-rejected', address: msg.address, why: msg.why }); break;
          case 'warn':
          case 'error':
            emit({ type: 'warn', message: `${proto}: ${msg.message}` });
            break;
          default: break;
        }
      });
      w.on('error', (err) => {
        emit({ type: 'warn', message: `${proto} encoder thread crashed: ${err.message}` });
        settle({ rtmp: false, srt: false, code: 'encoder-crash', message: `${proto} encoder thread crashed: ${err.message}` });
      });
    });
  }

  const fbShare = () => ({ ctrlSab: fb.ctrlSab, dataSab: fb.dataSab, width, height });

  // ---- start up ---------------------------------------------------------------
  app.whenReady().then(async () => {
    fb = FB.create(width, height);

    let ndiOk = false;
    if (wantNdi) {
      const res = await startNdi();
      ndiOk = res.ok;
      if (!res.ok) {
        if (!wantRtmp && !wantSrt) {
          emit({ type: 'fatal', code: res.code, message: res.message });
          app.exit(res.code === 'ndi-missing' ? 3 : 2);
          return;
        }
        const rest = wantRtmp && wantSrt ? 'RTMP and SRT' : wantRtmp ? 'RTMP' : 'SRT';
        emit({ type: 'warn', code: res.code, message: `${res.message} Continuing with ${rest} only.` });
      }
    }
    let rtmpOk = false;
    let srtOk = false;
    if (wantRtmp || wantSrt) {
      const res = await startEncoder();
      rtmpOk = res.rtmp;
      srtOk = res.srt;
      if (res.message) {
        if (!ndiOk && !rtmpOk && !srtOk) {
          emit({ type: 'fatal', code: res.code, message: res.message });
          if (encoderWorker) encoderWorker.terminate();
          app.exit(res.code === 'srt-port' ? 5 : 2); // 5: port busy, as for RTMP; 2: as before
          return;
        }
        emit({ type: 'warn', code: res.code, message: res.message });
      }
    }

    const ses = session.defaultSession;
    ses.setSpellCheckerEnabled(false);
    ses.setPermissionRequestHandler((_wc, _perm, cb) => cb(false));
    ses.setPermissionCheckHandler(() => false);

    openPage(url);
    emit({
      type: 'live', width, height, fps: fps.label, fpsN: fps.n, fpsD: fps.d, gpu: useGpu, groups,
      ndi: ndiOk, rtmp: rtmpOk, rtmpKey, srt: srtOk, srtPort, bitrateKbps,
    });
  });

  // ---- the page -----------------------------------------------------------------
  // Each load gets a fresh offscreen window: navigating an offscreen window in
  // place can drop its transparency (Chromium swaps in a new, opaque widget),
  // so reloads, retries and page-initiated navigations all reopen instead. The
  // previous window stays on air until the new page paints its first frame.
  let pageGen = 0;
  let retryTimer = null;
  let retryDelay = 3000;
  let currentUrl = url;
  const frameRate = Math.min(240, Math.ceil(fps.n / fps.d));

  function openPage(target, { resetBackoff = false } = {}) {
    if (shuttingDown) return;
    clearTimeout(retryTimer);
    retryTimer = null;
    if (resetBackoff) retryDelay = 3000;
    currentUrl = target;
    const gen = ++pageGen;
    const previous = win;
    let committed = false;
    let failed = false;

    const w = new BrowserWindow({
      width,
      height,
      useContentSize: true,
      show: false,
      frame: false,
      // See-through by default (NDI carries the alpha); with --solid-bg the
      // page renders over that color instead.
      transparent: !solidBg,
      backgroundColor: solidBg || '#00000000',
      enableLargerThanScreen: true,
      skipTaskbar: true,
      webPreferences: {
        offscreen: { deviceScaleFactor: 1 },
        backgroundThrottling: false,
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: true,
        spellcheck: false,
      },
    });
    win = w;
    // Window managers may clamp the initial size to the screen; an explicit
    // resize after creation is honored for offscreen windows.
    w.setContentSize(width, height);
    const wc = w.webContents;
    wc.setAudioMuted(true);
    wc.setFrameRate(frameRate);
    wc.setWindowOpenHandler(() => ({ action: 'deny' }));

    const current = () => gen === pageGen && !w.isDestroyed();
    const retire = (bw) => { if (bw && !bw.isDestroyed()) bw.destroy(); };
    let navigating = false;

    wc.on('paint', (_event, _dirty, image) => {
      // Skip the blank document a new window paints before the page commits.
      if (!current() || failed || navigating || !committed) return;
      retire(previous);
      latestImage = image;
      scheduleFlush();
      schedulePreview();
    });

    // Never put Chromium's error page (or a server's 404 page) on air: go
    // transparent, report why, and try again with a growing delay.
    const fail = (detail) => {
      if (!current() || failed) return;
      failed = true;
      emit({ type: 'page', state: 'error', detail });
      latestImage = blankImage();
      if (flushTimer) { clearTimeout(flushTimer); flushTimer = null; }
      flush();
      if (previewOn) emit({ type: 'preview', data: blankImage(PREVIEW_WIDTH).toDataURL() });
      retire(previous);
      setImmediate(() => retire(w));
      retryTimer = setTimeout(() => openPage(currentUrl), retryDelay);
      retryDelay = Math.min(retryDelay * 2, 30000);
    };

    // Once the page starts navigating away, its next frames are a blank
    // transition: keep the last good frame on air instead.
    wc.on('did-start-navigation', (e) => {
      if (current() && committed && e.isMainFrame && !e.isSameDocument) navigating = true;
    });
    wc.on('did-stop-loading', () => { if (current()) navigating = false; });
    wc.on('did-start-loading', () => { if (current() && !failed && !committed) emit({ type: 'page', state: 'loading' }); });
    wc.on('did-navigate', (_e, navUrl, httpCode, httpText) => {
      if (!current()) return;
      if (httpCode >= 400) {
        fail(`HTTP ${httpCode}${httpText ? ` ${httpText}` : ''}`);
      } else if (committed) {
        openPage(navUrl); // a navigation we couldn't intercept (e.g. history.back): reopen cleanly
      } else {
        committed = true;
      }
    });
    wc.on('did-fail-load', (_e, code, description, _url, isMainFrame) => {
      if (!isMainFrame || code === -3) return; // -3: superseded by a newer navigation
      fail(`${description || 'load failed'} (${code})`);
    });
    wc.on('did-finish-load', () => {
      if (!current() || failed) return;
      retryDelay = 3000;
      wc.setFrameRate(frameRate);
      emit({ type: 'page', state: 'loaded', detail: wc.getTitle() });
    });
    // Page-initiated navigation (location.reload(), redirects, links): load it
    // in a fresh window instead of navigating this one.
    wc.on('will-navigate', (e) => {
      if (!current()) return;
      e.preventDefault();
      openPage(e.url);
    });
    wc.on('render-process-gone', (_e, details) => {
      if (!current()) return;
      emit({ type: 'page', state: 'crashed', detail: details.reason });
      setTimeout(() => { if (current()) openPage(currentUrl); }, 1000);
    });

    wc.loadURL(target).catch(() => { /* reported through did-fail-load */ });
  }

  reloadPage = () => openPage(url, { resetBackoff: true });
}

module.exports = { runEngine, USAGE, slugify };
