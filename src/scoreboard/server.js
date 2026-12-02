'use strict';

// The scoreboard's web server.
//
//   /scorebug            the graphic itself: a transparent 1920x1080 page that
//                        an Overlay Studio output (or OBS, vMix...) renders
//   /control?key=...     the control panel, for the app window or a phone
//   /events              live updates (server-sent events)
//   /api/...             control actions; these need the key
//
// The graphic and its updates are open to the local network, like an NDI
// source. Changing anything needs the control key that's in the control URL.

const http = require('http');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { EventEmitter } = require('events');
const { lanAddresses } = require('../rtmp/server');

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.woff2': 'font/woff2',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
};
const PAGE_CSP = "default-src 'self'; img-src 'self' data: blob:; style-src 'self'; script-src 'self'; connect-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'";
const ASSETS = new Set(['scorebug.css', 'scorebug.js', 'control.css', 'control.js']);
const FONT = /^[a-z0-9-]+\.woff2$/;
const LOGO = /^(home|away)-[0-9a-f]{16}\.(png|jpe?g|gif|webp|svg)$/;
const MAX_JSON = 64 * 1024;
const MAX_LOGO = 8 * 1024 * 1024;

function sniffImage(buf) {
  if (buf.length < 12) return null;
  if (buf[0] === 0x89 && buf.toString('latin1', 1, 4) === 'PNG') return 'png';
  if (buf[0] === 0xff && buf[1] === 0xd8 && buf[2] === 0xff) return 'jpg';
  if (buf.toString('latin1', 0, 4) === 'GIF8') return 'gif';
  if (buf.toString('latin1', 0, 4) === 'RIFF' && buf.toString('latin1', 8, 12) === 'WEBP') return 'webp';
  const head = buf.subarray(0, 1024).toString('utf8').replace(/^﻿/, '').trimStart();
  if (/^(<\?xml[^>]*>\s*)?(<!--[\s\S]*?-->\s*)*(<!DOCTYPE svg[^>]*>\s*)?<svg[\s>]/i.test(head)) return 'svg';
  return null;
}

class ScoreboardServer extends EventEmitter {
  constructor({ model, webDir, fontDirs, logoDir, log }) {
    super();
    this.model = model;
    this.webDir = webDir;
    this.fontDirs = fontDirs || [];
    this.logoDir = logoDir;
    this.log = log || (() => {});
    this.server = null;
    this.port = 0;
    this.host = '';
    this.clients = new Set();
    this.controlTimer = null;
    this.heartbeat = null;
    this.onDisplay = (d) => this.broadcast('display', d, false);
    this.onControl = () => this.scheduleControl();
    model.on('display', this.onDisplay);
    model.on('control', this.onControl);
  }

  get listening() {
    return !!this.server;
  }

  listen(port, host) {
    return new Promise((resolve, reject) => {
      const srv = http.createServer((req, res) => this.handle(req, res).catch((err) => {
        this.log(`scoreboard: ${req.method} ${req.url}: ${err.stack || err}`);
        if (!res.headersSent) this.json(res, 500, { ok: false, error: 'Something went wrong.' });
        else res.end();
      }));
      srv.keepAliveTimeout = 30000;
      const onError = (err) => reject(err);
      srv.once('error', onError);
      srv.listen(port, host, () => {
        srv.off('error', onError);
        srv.on('error', (err) => this.emit('error', err));
        this.server = srv;
        this.port = srv.address().port;
        this.host = host;
        this.heartbeat = setInterval(() => {
          for (const c of this.clients) c.res.write(':\n\n');
        }, 15000);
        resolve(this.port);
      });
    });
  }

  close() {
    clearInterval(this.heartbeat);
    clearTimeout(this.controlTimer);
    this.heartbeat = null;
    for (const c of this.clients) c.res.end();
    this.clients.clear();
    if (this.server) {
      this.server.close();
      if (this.server.closeAllConnections) this.server.closeAllConnections();
    }
    this.server = null;
  }

  dispose() {
    this.close();
    this.model.off('display', this.onDisplay);
    this.model.off('control', this.onControl);
  }

  urls() {
    const local = `http://127.0.0.1:${this.port}`;
    const lan = this.host === '127.0.0.1' ? [] : lanAddresses().map((ip) => `http://${ip}:${this.port}`);
    return { local, lan };
  }

  info() {
    const { local, lan } = this.urls();
    return { port: this.port, local, lan, scorebug: `${local}/scorebug` };
  }

  // ---- live updates --------------------------------------------------------------------

  broadcast(event, data, controlOnly) {
    const msg = `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
    for (const c of this.clients) if (!controlOnly || c.control) c.res.write(msg);
  }

  scheduleControl() {
    if (this.controlTimer) return;
    this.controlTimer = setTimeout(() => {
      this.controlTimer = null;
      if ([...this.clients].some((c) => c.control)) this.broadcast('control', this.controlState(), true);
    }, 100);
  }

  controlState() {
    return { ...this.model.control(), server: this.info() };
  }

  // ---- requests ------------------------------------------------------------------------

  authorized(req, url) {
    const given = String(url.searchParams.get('key') || req.headers['x-scoreboard-key'] || '');
    const key = this.model.cfg.key;
    const a = Buffer.from(given);
    const b = Buffer.from(key);
    return a.length === b.length && crypto.timingSafeEqual(a, b);
  }

  async handle(req, res) {
    const url = new URL(req.url, 'http://localhost');
    const p = url.pathname;
    res.setHeader('X-Content-Type-Options', 'nosniff');
    res.setHeader('Referrer-Policy', 'no-referrer');

    if (req.method === 'GET' || req.method === 'HEAD') {
      if (p === '/') return this.redirect(res, '/scorebug');
      if (p === '/scorebug' || p === '/scorebug/') return this.file(res, path.join(this.webDir, 'scorebug.html'), { page: true });
      if (p === '/control' || p === '/control/') return this.file(res, path.join(this.webDir, 'control.html'), { page: true });
      if (p.startsWith('/assets/') && ASSETS.has(p.slice(8))) return this.file(res, path.join(this.webDir, p.slice(8)));
      if (p.startsWith('/fonts/') && FONT.test(p.slice(7))) {
        const name = p.slice(7);
        const dir = this.fontDirs.find((d) => fs.existsSync(path.join(d, name)));
        return dir ? this.file(res, path.join(dir, name), { immutable: true }) : this.notFound(res);
      }
      if (p.startsWith('/logos/') && LOGO.test(p.slice(7))) return this.file(res, path.join(this.logoDir, p.slice(7)), { immutable: true, logo: true });
      if (p === '/events') return this.events(req, res, url);
      if (p === '/api/state') {
        if (!this.authorized(req, url)) return this.denied(res);
        return this.json(res, 200, this.controlState());
      }
      return this.notFound(res);
    }

    if (p.startsWith('/api/')) {
      if (!this.authorized(req, url)) return this.denied(res);
      // Only same-origin pages may post (a page elsewhere can't read the key, but be strict anyway).
      const origin = req.headers.origin;
      let sameOrigin = true;
      if (origin && origin !== 'null') {
        try { sameOrigin = new URL(origin).host === req.headers.host; } catch { sameOrigin = false; }
      }
      if (!sameOrigin) return this.json(res, 403, { ok: false, error: 'Cross-origin request refused.' });
      if (req.method === 'POST' && p === '/api/update') return this.json(res, 200, this.model.update(await this.readJson(req)));
      if (req.method === 'POST' && p === '/api/action') return this.json(res, 200, this.model.act(await this.readJson(req)));
      if (p === '/api/logo') {
        const team = url.searchParams.get('team');
        if (team !== 'home' && team !== 'away') return this.json(res, 400, { ok: false, error: 'Which team?' });
        if (req.method === 'POST') return this.json(res, 200, await this.saveLogo(team, req));
        if (req.method === 'DELETE') return this.json(res, 200, this.removeLogo(team));
      }
    }
    res.writeHead(405, { Allow: 'GET, HEAD, POST, DELETE' });
    res.end();
  }

  events(req, res, url) {
    res.writeHead(200, {
      'Content-Type': 'text/event-stream; charset=utf-8',
      'Cache-Control': 'no-cache, no-transform',
      Connection: 'keep-alive',
    });
    res.write('retry: 1000\n\n');
    const client = { res, control: url.searchParams.has('key') && this.authorized(req, url) };
    this.clients.add(client);
    res.write(`event: display\ndata: ${JSON.stringify(this.model.currentDisplay())}\n\n`);
    if (client.control) res.write(`event: control\ndata: ${JSON.stringify(this.controlState())}\n\n`);
    const done = () => this.clients.delete(client);
    req.on('close', done);
    res.on('error', done);
  }

  readBody(req, limit) {
    return new Promise((resolve, reject) => {
      const parts = [];
      let size = 0;
      req.on('data', (d) => {
        size += d.length;
        if (size > limit) {
          reject(Object.assign(new Error('too large'), { status: 413 }));
          req.destroy();
          return;
        }
        parts.push(d);
      });
      req.on('end', () => resolve(Buffer.concat(parts)));
      req.on('error', reject);
    });
  }

  async readJson(req) {
    const body = await this.readBody(req, MAX_JSON);
    try {
      return JSON.parse(body.toString('utf8') || '{}');
    } catch {
      return {};
    }
  }

  async saveLogo(team, req) {
    let body;
    try {
      body = await this.readBody(req, MAX_LOGO);
    } catch (err) {
      return { ok: false, error: err.status === 413 ? 'That image is larger than 8 MB.' : 'The upload failed.' };
    }
    const ext = sniffImage(body);
    if (!ext) return { ok: false, error: 'Use a PNG, JPEG, GIF, WebP or SVG image.' };
    const file = `${team}-${crypto.createHash('sha1').update(body).digest('hex').slice(0, 16)}.${ext}`;
    fs.mkdirSync(this.logoDir, { recursive: true });
    fs.writeFileSync(path.join(this.logoDir, file), body);
    const previous = this.model.cfg.teams[team].logo;
    this.model.setLogo(team, file);
    this.cleanupLogo(previous);
    return { ok: true, logo: file };
  }

  removeLogo(team) {
    const previous = this.model.cfg.teams[team].logo;
    this.model.setLogo(team, '');
    this.cleanupLogo(previous);
    return { ok: true };
  }

  cleanupLogo(file) {
    if (!file || !LOGO.test(file)) return;
    const t = this.model.cfg.teams;
    if (t.home.logo === file || t.away.logo === file) return;
    fs.rm(path.join(this.logoDir, file), { force: true }, () => {});
  }

  // ---- responses -------------------------------------------------------------------------

  file(res, file, { page = false, immutable = false, logo = false } = {}) {
    fs.readFile(file, (err, data) => {
      if (err) return this.notFound(res);
      const headers = {
        'Content-Type': TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream',
        'Cache-Control': immutable ? 'public, max-age=31536000, immutable' : 'no-cache',
        'Content-Length': data.length,
      };
      if (page) headers['Content-Security-Policy'] = PAGE_CSP;
      if (logo) headers['Content-Security-Policy'] = "default-src 'none'; style-src 'unsafe-inline'; img-src data:";
      res.writeHead(200, headers);
      res.end(res.req && res.req.method === 'HEAD' ? undefined : data);
    });
  }

  json(res, status, obj) {
    const body = JSON.stringify(obj);
    res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store', 'Content-Length': Buffer.byteLength(body) });
    res.end(body);
  }

  redirect(res, to) {
    res.writeHead(302, { Location: to });
    res.end();
  }

  denied(res) {
    this.json(res, 401, { ok: false, error: 'This needs the control key: open the control panel from Overlay Studio.' });
  }

  notFound(res) {
    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Not found');
  }
}

module.exports = { ScoreboardServer, sniffImage };
