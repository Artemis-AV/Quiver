'use strict';

// RTMP encoder thread.
//
// At a steady frame rate, takes the newest frame from shared memory and pipes
// it into ffmpeg, which composites it over the background color and encodes
// H.264 (VideoToolbox on macOS) plus silent AAC. ffmpeg's FLV output is split
// back into tags here and forwarded either to the control app (through a pipe
// on fd 3, framed so encoder restarts are clean) or to the engine's own RTMP
// server when it runs standalone.

const { parentPort, workerData } = require('worker_threads');
const { spawn } = require('child_process');
const fs = require('fs');
const { performance } = require('perf_hooks');
const FB = require('./framebuffer');
const { FlvDemuxer } = require('./rtmp/flv');
const { encodeMessage } = require('./rtmp/framing');
const { buildArgs } = require('./ffmpeg');

const { C, READERS } = FB;
const { ffmpegPath, width, height, fpsN, fpsD, background, bitrateKbps, outFd, encoders } = workerData;
const fb = FB.attach(workerData);
const frameMs = (1000 * fpsD) / fpsN;

const out = Number.isInteger(outFd) ? fs.createWriteStream(null, { fd: outFd, autoClose: false }) : null;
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

let encoderIdx = 0;
let ff = null;
let stopping = false;
let startedAt = 0;
let restartTimer = null;
let recentErrors = [];

function startEncoder() {
  if (stopping) return;
  const encoder = encoders[encoderIdx];
  const args = buildArgs({ encoder, width, height, fpsN, fpsD, background, bitrateKbps });
  const demux = new FlvDemuxer();
  let proc;
  try {
    proc = spawn(ffmpegPath, args, { stdio: ['pipe', 'pipe', 'pipe'] });
  } catch (err) {
    parentPort.postMessage({ type: 'error', message: `Could not start ffmpeg: ${err.message}` });
    return;
  }
  ff = proc;
  startedAt = Date.now();
  recentErrors = [];
  emitTag(0, 0, Buffer.alloc(0)); // a new encoder session begins

  proc.stdin.on('error', () => {});
  proc.stdout.on('data', (d) => demux.push(d));
  demux.on('tag', (t) => emitTag(t.type, t.timestamp, t.data));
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
    if (stopping) return;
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
  parentPort.postMessage({ type: 'encoder', encoder, bitrateKbps });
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
    const slot = FB.acquire(fb, READERS.RTMP);
    FB.ensureStraight(fb, slot);
    const buf = pool[poolIdx];
    poolIdx = (poolIdx + 1) % POOL;
    buf.set(fb.views8[slot]);
    FB.release(fb, READERS.RTMP);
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
  Atomics.store(fb.ctrl, C.RTMP_ON, 0);
  clearTimeout(timer);
  clearTimeout(restartTimer);
  FB.release(fb, READERS.RTMP);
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

Atomics.store(fb.ctrl, C.RTMP_ON, 1);
startEncoder();
pump();
