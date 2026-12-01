'use strict';

// Encoder thread for RTMP and SRT.
//
// At a steady frame rate, takes the newest frame from shared memory and pipes
// it into ffmpeg, which composites it over the background color and encodes
// H.264 (VideoToolbox on macOS) plus silent AAC, once, for both protocols:
//
//   RTMP: ffmpeg's FLV output is split back into tags here and forwarded either
//         to the control app (through a pipe on fd 3, framed so encoder
//         restarts are clean) or to the engine's own RTMP server when it runs
//         standalone.
//   SRT:  ffmpeg's MPEG-TS output is cut into 1316-byte payloads and sent by
//         an SRT listener that runs in this thread, so receivers' ACKs and
//         loss reports are answered without waiting on the page renderer.
//
// With SRT alone, nothing is encoded until a receiver connects, the way NDI
// idles without receivers; the first receiver then starts on a fresh keyframe.

const { parentPort, workerData } = require('worker_threads');
const { spawn } = require('child_process');
const fs = require('fs');
const { performance } = require('perf_hooks');
const FB = require('./framebuffer');
const { FlvDemuxer } = require('./rtmp/flv');
const { encodeMessage } = require('./rtmp/framing');
const { buildArgs } = require('./ffmpeg');
const { SrtServer } = require('./srt/server');
const { TsChunker } = require('./srt/ts-chunker');

const { C, READERS } = FB;
const { ffmpegPath, width, height, fpsN, fpsD, background, bitrateKbps, outFd, encoders } = workerData;
const wantFlv = workerData.flv !== false;
const srtConfig = workerData.srt || null;
const fb = FB.attach(workerData);
const frameMs = (1000 * fpsD) / fpsN;
const IDLE_STOP_MS = 10000; // SRT only: keep encoding this long after the last receiver leaves

const out = wantFlv && Number.isInteger(outFd) ? fs.createWriteStream(null, { fd: outFd, autoClose: false }) : null;
if (out) out.on('error', () => shutdown());

function emitTag(kind, timestamp, data) {
  if (out) {
    if (out.writableLength < 16 * 1024 * 1024) out.write(encodeMessage(kind, timestamp, data));
    return;
  }
  const copy = new Uint8Array(data.length);
  copy.set(data);
  parentPort.postMessage({ type: 'flv', kind, timestamp, data: copy }, [copy.buffer]);
}

// ---- SRT ----------------------------------------------------------------------

let srt = null;
const chunker = new TsChunker((payload) => { if (srt) srt.send(payload); });

function startSrt() {
  if (!srtConfig) return Promise.resolve();
  const server = new SrtServer({
    port: srtConfig.port,
    latencyMs: srtConfig.latencyMs,
    passphrase: srtConfig.passphrase,
    log: (m) => parentPort.postMessage({ type: 'srt-log', message: m }),
  });
  return server.listen().then(() => {
    srt = server;
    parentPort.postMessage({ type: 'srt-listening', port: server.port });
    server.on('stats', (s) => parentPort.postMessage({ type: 'srt-stats', ...s }));
    server.on('change', syncEncoder);
    server.on('rejected', (e) => parentPort.postMessage({ type: 'srt-rejected', address: e.address, why: e.why }));
    server.on('error', (err) => parentPort.postMessage({ type: 'warn', message: `SRT: ${err.message}` }));
  }).catch((err) => {
    parentPort.postMessage({
      type: 'srt-error',
      code: err.code,
      message: err.code === 'EADDRINUSE'
        ? `SRT port ${srtConfig.port} is already in use by another app.`
        : `Couldn't open SRT port ${srtConfig.port}: ${err.message}`,
    });
  });
}

// ---- the encoder --------------------------------------------------------------

let encoderIdx = 0;
let ff = null;
let stopping = false;
let startedAt = 0;
let restartTimer = null;
let idleTimer = null;
let recentErrors = [];

const wantEncoder = () => wantFlv || (srt && srt.receivers > 0);

function startEncoder() {
  if (stopping || ff) return;
  if (!wantEncoder()) { // e.g. a restart came due after the last SRT receiver left
    Atomics.store(fb.ctrl, C.ENCODER_ON, 0);
    return;
  }
  clearTimeout(restartTimer);
  restartTimer = null;
  const encoder = encoders[encoderIdx];
  const ts = !!srt;
  const args = buildArgs({ encoder, width, height, fpsN, fpsD, background, bitrateKbps, flv: wantFlv, ts });
  const demux = new FlvDemuxer();
  let proc;
  try {
    proc = spawn(ffmpegPath, args, { stdio: ['pipe', wantFlv ? 'pipe' : 'ignore', 'pipe', ts ? 'pipe' : 'ignore'] });
  } catch (err) {
    parentPort.postMessage({ type: 'error', message: `Could not start ffmpeg: ${err.message}` });
    return;
  }
  ff = proc;
  startedAt = Date.now();
  recentErrors = [];
  Atomics.store(fb.ctrl, C.ENCODER_ON, 1);
  parentPort.postMessage({ type: 'wake' }); // the page may be static: get its current frame published
  if (wantFlv) {
    emitTag(0, 0, Buffer.alloc(0)); // a new encoder session begins
    proc.stdout.on('data', (d) => demux.push(d));
    demux.on('tag', (t) => emitTag(t.type, t.timestamp, t.data));
  }
  if (ts) {
    chunker.reset();
    proc.stdio[3].on('data', (d) => chunker.push(d));
    proc.stdio[3].on('error', () => {});
  }

  proc.stdin.on('error', () => {});
  proc.stderr.on('data', (d) => {
    for (const line of d.toString().split(/\r?\n/)) {
      if (!line.trim()) continue;
      recentErrors.push(line.trim());
      if (recentErrors.length > 20) recentErrors.shift();
    }
  });
  proc.on('error', (err) => {
    parentPort.postMessage({ type: 'error', message: `Could not start ffmpeg (${ffmpegPath}): ${err.message}` });
  });
  proc.on('exit', (code, signal) => {
    if (ff === proc) ff = null;
    if (stopping || proc.idleStop) return;
    const quick = Date.now() - startedAt < 4000;
    const why = recentErrors[recentErrors.length - 1] || (signal ? `signal ${signal}` : `exit code ${code}`);
    if (quick && encoderIdx < encoders.length - 1) {
      encoderIdx++;
      parentPort.postMessage({ type: 'warn', message: `${encoder} failed (${why}); switching to ${encoders[encoderIdx]}.` });
      startEncoder();
      return;
    }
    parentPort.postMessage({ type: 'warn', message: `Encoder stopped (${why}); restarting.` });
    restartTimer = setTimeout(startEncoder, quick ? 5000 : 1000);
  });
  parentPort.postMessage({ type: 'encoder', encoder, bitrateKbps, flv: wantFlv, ts });
}

function stopEncoderForIdle() {
  idleTimer = null;
  if (wantEncoder() || !ff) return;
  const proc = ff;
  proc.idleStop = true;
  ff = null;
  Atomics.store(fb.ctrl, C.ENCODER_ON, 0);
  try { proc.stdin.end(); } catch { /* ignore */ }
  setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* ignore */ } }, 1500);
  parentPort.postMessage({ type: 'encoder-idle' });
}

// SRT receivers came or went: start encoding, or stop a while after the last one leaves.
function syncEncoder() {
  if (stopping) return;
  if (wantEncoder()) {
    clearTimeout(idleTimer);
    idleTimer = null;
    if (!ff && !restartTimer) startEncoder();
  } else if (ff && !idleTimer) {
    idleTimer = setTimeout(stopEncoderForIdle, IDLE_STOP_MS);
  }
}

// ---- frame pump -------------------------------------------------------------

const POOL = 4;
const pool = Array.from({ length: POOL }, () => Buffer.allocUnsafe(fb.frameBytes));
let poolIdx = 0;
let next = 0;
let written = 0;
let skipped = 0;
let windowStart = Date.now();
let timer = null;

function pump() {
  timer = null;
  if (stopping) return;
  const now = performance.now();
  const proc = ff;
  // Never queue more than one frame: if ffmpeg falls behind we skip, and the
  // wall-clock timestamps keep the output in real time.
  if (proc && proc.stdin.writable && proc.stdin.writableLength <= fb.frameBytes) {
    const slot = FB.acquire(fb, READERS.ENCODER);
    FB.ensureStraight(fb, slot);
    const buf = pool[poolIdx];
    poolIdx = (poolIdx + 1) % POOL;
    buf.set(fb.views8[slot]);
    FB.release(fb, READERS.ENCODER);
    proc.stdin.write(buf);
    written++;
  } else if (proc) {
    skipped++;
  }

  const t = Date.now();
  if (t - windowStart >= 1000) {
    parentPort.postMessage({ type: 'stats', fps: Math.round((written * 100000) / (t - windowStart)) / 100, skipped });
    written = 0;
    skipped = 0;
    windowStart = t;
  }

  next = next ? next + frameMs : now + frameMs;
  if (next < now - 250) next = now + frameMs; // stalled (e.g. system sleep): resync
  timer = setTimeout(pump, Math.max(0, next - performance.now()));
}

function shutdown() {
  if (stopping) return;
  stopping = true;
  Atomics.store(fb.ctrl, C.ENCODER_ON, 0);
  clearTimeout(timer);
  clearTimeout(restartTimer);
  clearTimeout(idleTimer);
  FB.release(fb, READERS.ENCODER);
  if (srt) srt.close();
  chunker.reset();
  const proc = ff;
  const finish = () => {
    parentPort.postMessage({ type: 'stopped' });
    setTimeout(() => process.exit(0), 50);
  };
  if (!proc) return finish();
  proc.once('exit', finish);
  try { proc.stdin.end(); } catch { /* ignore */ }
  setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* ignore */ } }, 1500);
  setTimeout(finish, 2000);
}

parentPort.on('message', (msg) => {
  if (msg && msg.cmd === 'stop') shutdown();
});

startSrt().then(() => {
  if (stopping) return;
  if (!wantFlv && !srt) return; // SRT was the only job and its port couldn't be opened
  startEncoder();
  pump();
});
