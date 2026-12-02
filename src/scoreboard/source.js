'use strict';

// Polls a scoreboard data feed: an http(s) URL such as ScoreSight's
// http://localhost:18099/xml, or a file that another app keeps rewriting.
// Emits 'data' with the parsed fields and 'status' whenever the connection
// state changes. Never more than one request in flight; backs off while the
// feed is unreachable so a closed ScoreSight costs nothing.

const fs = require('fs');
const http = require('http');
const https = require('https');
const { EventEmitter } = require('events');
const { fileURLToPath } = require('url');
const { parseFeed } = require('./xml');

const TIMEOUT_MS = 2000;
const MAX_BODY = 2 * 1024 * 1024;
const BACKOFF_MS = [1000, 2000, 3000, 5000];

const agents = {
  'http:': new http.Agent({ keepAlive: true, maxSockets: 1 }),
  'https:': new https.Agent({ keepAlive: true, maxSockets: 1 }),
};

// "http://…", "https://…", "file:///…", or a plain absolute path.
function describeTarget(target) {
  const t = String(target || '').trim();
  if (/^https?:\/\//i.test(t)) return { kind: 'http', url: t };
  if (/^file:\/\//i.test(t)) {
    try { return { kind: 'file', path: fileURLToPath(t) }; } catch { return { kind: 'bad' }; }
  }
  if (t.startsWith('/') || /^~\//.test(t)) return { kind: 'file', path: t.replace(/^~(?=\/)/, require('os').homedir()) };
  return { kind: t ? 'bad' : 'none' };
}

function fetchText(url) {
  return new Promise((resolve, reject) => {
    const u = new URL(url);
    const lib = u.protocol === 'https:' ? https : http;
    const req = lib.get(u, { agent: agents[u.protocol], headers: { Accept: 'application/xml, text/xml, application/json, */*' } }, (res) => {
      if (res.statusCode !== 200) {
        res.resume();
        reject(new Error(`HTTP ${res.statusCode}`));
        return;
      }
      const parts = [];
      let size = 0;
      res.on('data', (d) => {
        size += d.length;
        if (size > MAX_BODY) req.destroy(new Error('the feed is larger than 2 MB'));
        else parts.push(d);
      });
      res.on('end', () => resolve({ body: Buffer.concat(parts), type: res.headers['content-type'] || '' }));
      res.on('error', reject);
    });
    req.setTimeout(TIMEOUT_MS, () => req.destroy(new Error('no answer within 2 seconds')));
    req.on('error', reject);
  });
}

function friendlyError(err) {
  const code = err && err.code;
  if (code === 'ECONNREFUSED') return 'Nothing is answering at that address. Is ScoreSight running with its HTTP server on?';
  if (code === 'ENOTFOUND' || code === 'EAI_AGAIN') return 'That host name could not be found.';
  if (code === 'ENOENT') return 'That file does not exist.';
  if (code === 'EACCES') return 'Overlay Studio is not allowed to read that file.';
  if (code === 'ECONNRESET') return 'The connection was reset.';
  return (err && err.message) || String(err);
}

class DataSource extends EventEmitter {
  constructor() {
    super();
    this.config = { enabled: false, url: '', intervalMs: 200 };
    this.timer = null;
    this.busy = false;
    this.failures = 0;
    this.generation = 0;
    this.lastFile = null; // { mtimeMs, size } of the last file read
    this.status = { state: 'off', error: '', since: Date.now(), lastOk: 0, format: '', keys: [], latencyMs: 0 };
  }

  configure({ enabled, url, intervalMs }) {
    const next = { enabled: !!enabled, url: String(url || '').trim(), intervalMs: Math.max(100, Math.min(5000, parseInt(intervalMs, 10) || 200)) };
    const changed = next.enabled !== this.config.enabled || next.url !== this.config.url;
    this.config = next;
    if (changed) this.restart();
  }

  restart() {
    this.stop();
    this.generation++;
    this.failures = 0;
    this.lastFile = null;
    const target = describeTarget(this.config.url);
    if (!this.config.enabled || target.kind === 'none') return this.setStatus({ state: 'off', error: '', keys: [], format: '' });
    if (target.kind === 'bad') return this.setStatus({ state: 'error', error: 'Enter an address starting with http:// or a full file path.', keys: [], format: '' });
    this.setStatus({ state: 'connecting', error: '' });
    this.schedule(0);
  }

  stop() {
    clearTimeout(this.timer);
    this.timer = null;
  }

  schedule(ms) {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.poll(), ms);
  }

  setStatus(patch) {
    const prev = this.status;
    const next = { ...prev, ...patch };
    if (patch.state && patch.state !== prev.state) next.since = Date.now();
    this.status = next;
    if (patch.state !== prev.state || patch.error !== undefined && patch.error !== prev.error || patch.keys) this.emit('status', next);
  }

  async poll() {
    this.timer = null;
    if (!this.config.enabled) return;
    if (this.busy) { // a request from before a restart is still out
      this.schedule(50);
      return;
    }
    const gen = this.generation;
    const target = describeTarget(this.config.url);
    this.busy = true;
    const t0 = Date.now();
    try {
      let doc;
      if (target.kind === 'http') {
        const { body, type } = await fetchText(target.url);
        doc = parseFeed(body, type);
      } else {
        const st = await fs.promises.stat(target.path);
        if (this.lastFile && this.lastFile.mtimeMs === st.mtimeMs && this.lastFile.size === st.size) {
          doc = null; // unchanged since the last read
        } else {
          const body = await fs.promises.readFile(target.path);
          doc = parseFeed(body, /\.json$/i.test(target.path) ? 'application/json' : '');
          this.lastFile = { mtimeMs: st.mtimeMs, size: st.size };
        }
      }
      if (gen !== this.generation) return;
      this.failures = 0;
      if (doc) {
        const keys = Object.keys(doc.fields);
        const keysChanged = keys.join('\u0000') !== this.status.keys.join('\u0000');
        this.setStatus({ state: 'ok', error: '', lastOk: Date.now(), format: doc.format, latencyMs: Date.now() - t0, ...(keysChanged ? { keys } : {}) });
        this.emit('data', doc);
      } else {
        this.setStatus({ state: 'ok', error: '', lastOk: Date.now() });
      }
      this.schedule(this.config.intervalMs);
    } catch (err) {
      if (gen !== this.generation) return;
      // A file caught halfway through being rewritten parses badly once: retry soon.
      const quickRetry = target.kind === 'file' && this.failures === 0 && !/ENOENT|EACCES/.test(err.code || '');
      this.failures++;
      if (target.kind === 'file') this.lastFile = null;
      this.setStatus({ state: 'error', error: friendlyError(err) });
      this.schedule(quickRetry ? 50 : BACKOFF_MS[Math.min(this.failures - 1, BACKOFF_MS.length - 1)]);
    } finally {
      this.busy = false;
    }
  }
}

module.exports = { DataSource, describeTarget };
