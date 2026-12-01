'use strict';

// Starts, watches and restarts one engine process per running output, and
// connects each engine's encoded RTMP stream to the shared RTMP server.

const { spawn } = require('child_process');
const path = require('path');
const readline = require('readline');
const { EventEmitter } = require('events');
const { MessageReader } = require('./rtmp/framing');

const NO_RETRY = new Set([3, 4]); // NDI runtime missing, bad arguments

class EngineManager extends EventEmitter {
  constructor({ app, getSettings, getServer, lookupOutput }) {
    super();
    this.app = app;
    this.getSettings = getSettings;
    this.getServer = getServer;
    this.lookupOutput = lookupOutput || (() => null);
    this.runs = new Map(); // id -> run
  }

  state(id) {
    const r = this.runs.get(id);
    if (!r) return { status: 'stopped' };
    return {
      status: r.status,
      message: r.message,
      page: r.page,
      ndi: r.ndi,
      rtmp: r.rtmp,
      preview: r.preview,
      startedAt: r.startedAt,
      restarts: r.restarts,
    };
  }

  isRunning(id) {
    const r = this.runs.get(id);
    return !!r && r.status !== 'stopped';
  }

  runningIds() {
    return [...this.runs.entries()].filter(([, r]) => r.status !== 'stopped' && !r.userStopped).map(([id]) => id);
  }

  start(output) {
    let r = this.runs.get(output.id);
    if (r && r.proc) return;
    if (!r) {
      r = { restarts: 0 };
      this.runs.set(output.id, r);
    }
    clearTimeout(r.retryTimer);
    Object.assign(r, {
      output,
      status: 'starting',
      message: '',
      page: null,
      ndi: output.ndi ? { connections: 0, fps: 0, program: false, preview: false } : null,
      rtmp: output.rtmp ? { encoder: null, fps: 0, players: 0, kbps: 0, key: output.rtmpKey } : null,
      preview: r.preview || null,
      userStopped: false,
      fatal: false,
      startedAt: Date.now(),
    });
    this.spawnEngine(output, r);
    this.changed(output.id);
  }

  spawnEngine(output, r) {
    const { app } = this;
    const settings = this.getSettings();
    const args = [];
    if (!app.isPackaged) args.push(app.getAppPath());
    if (process.argv.includes('--no-sandbox')) args.push('--no-sandbox');
    args.push(
      '--engine', '--json', '--parent-watch',
      `--name=${output.name}`,
      `--url=${output.url}`,
      `--width=${output.width}`,
      `--height=${output.height}`,
      `--fps=${output.fps}`,
      `--cache-path=${path.join(app.getPath('userData'), 'engines', output.id)}`,
    );
    if (output.groups) args.push(`--group=${output.groups}`);
    if (!output.gpu) args.push('--disable-gpu');
    if (!output.ndi) args.push('--no-ndi');
    if (settings.ndiLibPath) args.push(`--ndi-lib=${settings.ndiLibPath}`);
    if (output.rtmp) {
      args.push('--rtmp', '--rtmp-fd=3', `--rtmp-key=${output.rtmpKey}`, `--bg=${output.background}`);
      if (output.bitrate) args.push(`--bitrate=${output.bitrate}`);
    }
    if (settings.previews) args.push('--preview');

    const env = { ...process.env };
    delete env.ELECTRON_RUN_AS_NODE;
    const proc = spawn(process.execPath, args, {
      stdio: ['pipe', 'pipe', 'pipe', output.rtmp ? 'pipe' : 'ignore'],
      env,
    });
    r.proc = proc;
    r.stderr = [];

    readline.createInterface({ input: proc.stdout }).on('line', (line) => {
      if (!line.startsWith('{')) return; // Chromium log noise
      let msg;
      try { msg = JSON.parse(line); } catch { return; }
      this.onMessage(output.id, r, msg);
    });
    proc.stderr.on('data', (d) => {
      r.stderr.push(...d.toString().split('\n').filter((l) => l.trim()));
      if (r.stderr.length > 40) r.stderr.splice(0, r.stderr.length - 40);
    });
    proc.stdin.on('error', () => {});

    // The engine's encoder writes FLV tags to fd 3; feed them to the RTMP server.
    if (output.rtmp && proc.stdio[3]) {
      const server = this.getServer();
      const stream = server ? server.register(output.rtmpKey, output.name) : null;
      const reader = new MessageReader();
      reader.on('reset', () => stream && stream.begin());
      reader.on('tag', (tag) => stream && stream.push(tag));
      proc.stdio[3].on('data', (d) => reader.push(d));
      proc.stdio[3].on('error', () => {});
      r.rtmpStream = stream;
    }

    proc.on('exit', (code, signal) => this.onExit(output.id, r, proc, code, signal));
    proc.on('error', (err) => {
      r.status = 'error';
      r.message = `Could not start the engine: ${err.message}`;
      this.changed(output.id);
    });
  }

  onMessage(id, r, msg) {
    switch (msg.type) {
      case 'live':
        r.status = 'live';
        r.restarts = 0;
        if (r.ndi && !msg.ndi) r.ndi.unavailable = true;
        break;
      case 'ndi':
        if (r.ndi) r.ndi.version = msg.version;
        break;
      case 'stats':
        if (r.ndi) Object.assign(r.ndi, { connections: msg.connections, fps: msg.fps, program: msg.program, preview: msg.preview });
        break;
      case 'rtmp-encoder':
        if (r.rtmp) Object.assign(r.rtmp, { encoder: msg.encoder, bitrateKbps: msg.bitrateKbps });
        break;
      case 'rtmp-stats':
        if (r.rtmp) r.rtmp.fps = msg.fps;
        break;
      case 'page':
        r.page = { state: msg.state, detail: msg.detail || '' };
        break;
      case 'preview':
        r.preview = msg.data;
        this.emit('preview', id, msg.data);
        return;
      case 'warn':
        r.message = msg.message;
        break;
      case 'fatal':
        r.fatal = true;
        r.fatalCode = msg.code;
        r.message = msg.message;
        break;
      default:
        return;
    }
    this.changed(id);
  }

  onExit(id, r, proc, code, signal) {
    if (r.proc !== proc) return;
    r.proc = null;
    if (r.rtmpStream) {
      r.rtmpStream.end();
      r.rtmpStream = null;
    }
    if (r.userStopped || r.status === 'stopping') {
      r.status = 'stopped';
      r.message = '';
      r.ndi = null;
      r.rtmp = null;
      this.changed(id);
      this.emit('exit', id);
      return;
    }
    // Unexpected exit: show why, then try again with a growing delay.
    r.status = 'error';
    if (!r.message) {
      const last = r.stderr.filter((l) => !/^\[\d+:\d+\//.test(l)).slice(-1)[0];
      r.message = `The engine stopped unexpectedly (${signal || `exit ${code}`})${last ? `: ${last}` : ''}.`;
    }
    if (NO_RETRY.has(code)) {
      this.changed(id);
      return;
    }
    const delay = Math.min(30000, 2000 * 2 ** Math.min(r.restarts, 4));
    r.restarts += 1;
    r.retryAt = Date.now() + delay;
    r.retryTimer = setTimeout(() => {
      if (r.userStopped || r.proc) return;
      const output = this.lookupOutput(id) || r.output;
      r.status = 'starting';
      r.fatal = false;
      r.startedAt = Date.now();
      this.spawnEngine(output, r);
      this.changed(id);
    }, delay);
    this.changed(id);
  }

  stop(id) {
    const r = this.runs.get(id);
    if (!r) return Promise.resolve();
    clearTimeout(r.retryTimer);
    r.userStopped = true;
    if (!r.proc) {
      r.status = 'stopped';
      r.message = '';
      this.changed(id);
      return Promise.resolve();
    }
    r.status = 'stopping';
    this.changed(id);
    const proc = r.proc;
    return new Promise((resolve) => {
      const done = () => resolve();
      proc.once('exit', done);
      try { proc.stdin.write(JSON.stringify({ cmd: 'stop' }) + '\n'); } catch { /* ignore */ }
      setTimeout(() => { if (r.proc === proc) proc.kill('SIGTERM'); }, 2500);
      setTimeout(() => { if (r.proc === proc) proc.kill('SIGKILL'); done(); }, 5000);
    });
  }

  async restart(output) {
    await this.stop(output.id);
    this.start(output);
  }

  reload(id) {
    const r = this.runs.get(id);
    if (r && r.proc) {
      try { r.proc.stdin.write(JSON.stringify({ cmd: 'reload' }) + '\n'); } catch { /* ignore */ }
    }
  }

  setPreviews(on) {
    for (const r of this.runs.values()) {
      if (r.proc) {
        try { r.proc.stdin.write(JSON.stringify({ cmd: 'preview', on }) + '\n'); } catch { /* ignore */ }
      }
      if (!on) r.preview = null;
    }
  }

  forget(id) {
    this.runs.delete(id);
  }

  stopAll() {
    return Promise.all([...this.runs.keys()].map((id) => this.stop(id)));
  }

  changed(id) {
    this.emit('change', id);
  }
}

module.exports = { EngineManager };
