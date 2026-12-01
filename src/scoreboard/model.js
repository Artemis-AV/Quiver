'use strict';

// The scoreboard: team setup, what's on air, and the live values.
//
// Each field is either "auto" (from the data feed, e.g. ScoreSight) or
// "manual" (set from the control panel). An auto field that the feed doesn't
// carry falls back to its manual value, so fouls can be kept by hand while the
// scores come from OCR. Changes from the feed that could be OCR flicker must
// read the same twice in a row before they go on air (see needsConfirm).

const crypto = require('crypto');
const { EventEmitter } = require('events');
const { FIELDS, FIELD_IDS, byId, clean, stateUsable } = require('./fields');

const POSITIONS = ['bottom', 'top', 'center'];
const HEX = /^#[0-9a-f]{6}$/i;

function defaults() {
  return {
    port: 18120,
    lan: true,
    key: '',
    source: { enabled: true, url: 'http://127.0.0.1:18099/xml', intervalMs: 200, stableReads: 2 },
    map: Object.fromEntries(FIELDS.map((f) => [f.id, f.feed])),
    mode: Object.fromEntries(FIELDS.map((f) => [f.id, 'auto'])),
    manual: { homeScore: 0, awayScore: 0, clock: '8:00', period: '1st', shotClock: '', homeFouls: 0, awayFouls: 0 },
    teams: {
      home: { name: 'HOME', color: '#9038a6', logo: '' },
      away: { name: 'AWAY', color: '#498edc', logo: '' },
    },
    show: { bug: true, caption: false, fouls: false, shotClock: true },
    caption: '',
    bonusAt: 5,
    periodLength: '8:00',
    layout: { position: 'bottom', scale: 100, offsetX: 0, offsetY: 0 },
  };
}

const clampInt = (v, lo, hi, d) => {
  const n = parseInt(v, 10);
  return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : d;
};
const str = (v, max) => String(v == null ? '' : v).replace(/[\u0000-\u001f]/g, ' ').trim().slice(0, max);

function normalizeTeam(t, d) {
  const o = t || {};
  return {
    name: 'name' in o ? str(o.name, 24) : d.name,
    color: HEX.test(o.color || '') ? o.color.toLowerCase() : d.color,
    logo: /^[a-z]+-[0-9a-f]{8,32}\.(png|jpe?g|gif|webp|svg)$/i.test(o.logo || '') ? o.logo : '',
  };
}

function cleanManual(id, value, fallback) {
  const c = clean(byId[id].kind, value);
  return c.ok ? c.value : fallback;
}

// A period length is whole minutes and seconds, like 8:00.
function cleanLength(value, fallback) {
  const c = clean('clock', value);
  return c.ok && !c.value.includes('.') && c.value !== '0:00' ? c.value : fallback;
}

// Fill in defaults and clamp everything. Used on load and on every update.
function normalize(input) {
  const d = defaults();
  const o = input || {};
  const src = o.source || {};
  const out = {
    port: clampInt(o.port, 1024, 65535, d.port),
    lan: o.lan !== undefined ? !!o.lan : d.lan,
    key: /^[0-9a-f]{16,64}$/.test(o.key || '') ? o.key : crypto.randomBytes(12).toString('hex'),
    source: {
      enabled: src.enabled !== undefined ? !!src.enabled : d.source.enabled,
      url: 'url' in src ? str(src.url, 500) : d.source.url,
      intervalMs: clampInt(src.intervalMs, 100, 5000, d.source.intervalMs),
      stableReads: clampInt(src.stableReads, 1, 5, d.source.stableReads),
    },
    map: {},
    mode: {},
    manual: {},
    teams: {
      home: normalizeTeam((o.teams || {}).home, d.teams.home),
      away: normalizeTeam((o.teams || {}).away, d.teams.away),
    },
    show: {},
    caption: 'caption' in o ? str(o.caption, 80) : d.caption,
    bonusAt: clampInt(o.bonusAt, 0, 20, d.bonusAt),
    periodLength: cleanLength(o.periodLength, d.periodLength),
    layout: {
      position: POSITIONS.includes((o.layout || {}).position) ? o.layout.position : d.layout.position,
      scale: clampInt((o.layout || {}).scale, 50, 150, d.layout.scale),
      offsetX: clampInt((o.layout || {}).offsetX, -900, 900, d.layout.offsetX),
      offsetY: clampInt((o.layout || {}).offsetY, -500, 500, d.layout.offsetY),
    },
  };
  for (const id of FIELD_IDS) {
    out.map[id] = o.map && typeof o.map[id] === 'string' ? str(o.map[id], 100) : d.map[id];
    out.mode[id] = o.mode && o.mode[id] === 'manual' ? 'manual' : 'auto';
    out.manual[id] = cleanManual(id, o.manual ? o.manual[id] : undefined, d.manual[id]);
  }
  for (const k of Object.keys(d.show)) out.show[k] = o.show && k in o.show ? !!o.show[k] : d.show[k];
  return out;
}

function mergeDeep(base, patch) {
  if (!patch || typeof patch !== 'object' || Array.isArray(patch)) return base;
  const out = { ...base };
  for (const [k, v] of Object.entries(patch)) {
    out[k] = v && typeof v === 'object' && !Array.isArray(v) && base[k] && typeof base[k] === 'object' ? mergeDeep(base[k], v) : v;
  }
  return out;
}

// Clock text <-> milliseconds.
function clockToMs(text) {
  const m = /^(\d{1,2}):(\d{2})$/.exec(String(text || ''));
  if (m) return (parseInt(m[1], 10) * 60 + parseInt(m[2], 10)) * 1000;
  const t = /^(\d{1,2})\.(\d)$/.exec(String(text || ''));
  if (t) return parseInt(t[1], 10) * 1000 + parseInt(t[2], 10) * 100;
  return 0;
}
function msToClock(ms) {
  const v = Math.max(0, ms);
  if (v >= 60000) {
    const s = Math.floor(v / 1000);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }
  const tenths = Math.floor(v / 100);
  return `${Math.floor(tenths / 10)}.${tenths % 10}`;
}

const PERIODS = ['1st', '2nd', '3rd', '4th', 'OT', '2OT', '3OT', '4OT'];

// Does a new reading need confirming before it goes on air? Scores, fouls and
// the period always do. Clocks only when they jump: counting down a second at a
// time is accepted at once, but a jump (or a misread) must read the same twice.
function needsConfirm(kind, prev, next) {
  if (kind === 'score' || kind === 'count' || kind === 'period') return true;
  if (prev === undefined) return false;
  if (kind === 'clock') {
    const a = clockToMs(prev);
    const b = clockToMs(next);
    return b > a + 500 || a - b > 2500;
  }
  if (kind === 'shot') {
    if (prev === '' || next === '') return true;
    const a = parseFloat(prev);
    const b = parseFloat(next);
    return b > a + 0.5 || a - b > 2.5;
  }
  return false;
}

class Scoreboard extends EventEmitter {
  constructor(config) {
    super();
    this.cfg = normalize(config);
    this.live = {};          // field -> cleaned value from the feed
    this.pending = {};       // field -> { value, count } waiting to be confirmed
    this.feed = { format: '', fields: {}, at: 0 };
    this.sourceStatus = { state: 'off', error: '', keys: [] };
    this.ignored = {};       // field -> raw readings we couldn't use (count)
    this.clock = { running: false, remainingMs: clockToMs(this.cfg.manual.clock), startedAt: 0 };
    this.clockTimer = null;
    this.lastDisplay = '';
    this.rev = 0;
  }

  // ---- reading ----------------------------------------------------------------------

  manualClockMs() {
    const c = this.clock;
    return c.running ? Math.max(0, c.remainingMs - (Date.now() - c.startedAt)) : c.remainingMs;
  }

  fieldSource(id) {
    if (this.cfg.mode[id] === 'manual') return 'manual';
    return this.live[id] !== undefined ? 'feed' : 'fallback';
  }

  value(id) {
    if (this.fieldSource(id) === 'feed') return this.live[id];
    if (id === 'clock') return msToClock(this.manualClockMs());
    return this.cfg.manual[id];
  }

  display() {
    const c = this.cfg;
    const v = (id) => this.value(id);
    const fouls = { home: v('homeFouls'), away: v('awayFouls') };
    const team = (side, other) => ({
      name: c.teams[side].name,
      color: c.teams[side].color,
      logo: c.teams[side].logo ? `/logos/${c.teams[side].logo}` : '',
      score: v(`${side}Score`),
      fouls: fouls[side],
      bonus: c.bonusAt > 0 && Number(fouls[other]) >= c.bonusAt,
    });
    return {
      show: {
        bug: c.show.bug,
        caption: c.show.caption && !!c.caption,
        fouls: c.show.fouls,
      },
      caption: c.caption,
      home: team('home', 'away'),
      away: team('away', 'home'),
      period: v('period'),
      clock: v('clock'),
      shotClock: c.show.shotClock ? String(v('shotClock') || '') : '',
      layout: { ...c.layout },
    };
  }

  // Everything the control panel shows.
  control() {
    const fields = {};
    for (const f of FIELDS) {
      const key = this.cfg.map[f.id];
      const raw = key && this.feed.fields[key];
      fields[f.id] = {
        label: f.label,
        kind: f.kind,
        mode: this.cfg.mode[f.id],
        source: this.fieldSource(f.id),
        value: this.value(f.id),
        feedKey: key,
        raw: raw ? raw.value : null,
        rawState: raw ? raw.state || '' : null,
        ignored: this.ignored[f.id] || 0,
      };
    }
    const { key, ...config } = this.cfg;
    return {
      config,
      fields,
      clockRunning: this.clock.running,
      feed: { format: this.feed.format, at: this.feed.at, keys: Object.keys(this.feed.fields) },
      source: this.sourceStatus,
      display: this.display(),
    };
  }

  // ---- feed ----------------------------------------------------------------------------

  applyFeed(doc) {
    this.feed = { format: doc.format, fields: doc.fields, at: Date.now() };
    const stable = this.cfg.source.stableReads;
    for (const f of FIELDS) {
      const key = this.cfg.map[f.id];
      const entry = key ? doc.fields[key] : undefined;
      if (!entry) continue;
      if (!stateUsable(entry.state)) continue;
      const c = clean(f.kind, entry.value);
      if (!c.ok) {
        this.ignored[f.id] = (this.ignored[f.id] || 0) + 1;
        continue;
      }
      if (this.live[f.id] === c.value) {
        delete this.pending[f.id];
        continue;
      }
      if (this.live[f.id] !== undefined && stable > 1 && needsConfirm(f.kind, this.live[f.id], c.value)) {
        const p = this.pending[f.id];
        if (p && p.value === c.value) p.count++;
        else this.pending[f.id] = { value: c.value, count: 1 };
        if (this.pending[f.id].count < stable) continue;
      }
      delete this.pending[f.id];
      this.live[f.id] = c.value;
    }
    this.changed(false);
  }

  setSourceStatus(status) {
    this.sourceStatus = { state: status.state, error: status.error, lastOk: status.lastOk, format: status.format, latencyMs: status.latencyMs };
    this.emit('control');
  }

  // A different feed or mapping: forget what the old one said.
  forgetFeed() {
    this.live = {};
    this.pending = {};
    this.ignored = {};
    this.feed = { format: '', fields: {}, at: 0 };
  }

  // ---- changes -------------------------------------------------------------------------

  // Apply a partial config from the control panel (deep-merged, then normalized).
  update(patch) {
    const p = { ...(patch || {}) };
    delete p.key;
    delete p.port;
    delete p.lan;
    const before = this.cfg;
    const merged = mergeDeep(before, p);
    // Team logos change only through upload/remove.
    for (const side of ['home', 'away']) if (merged.teams && merged.teams[side]) merged.teams[side].logo = before.teams[side].logo;
    this.cfg = normalize(merged);
    const mapChanged = FIELD_IDS.some((id) => before.map[id] !== this.cfg.map[id]);
    const srcChanged = before.source.url !== this.cfg.source.url;
    if (srcChanged) this.forgetFeed();
    else if (mapChanged) {
      for (const id of FIELD_IDS) {
        if (before.map[id] !== this.cfg.map[id]) {
          delete this.live[id];
          delete this.pending[id];
          delete this.ignored[id];
        }
      }
      if (this.feed.at) this.applyFeed({ format: this.feed.format, fields: this.feed.fields });
    }
    if (p.manual && 'clock' in p.manual) this.setClock(this.cfg.manual.clock, false);
    this.changed(true);
    return { ok: true };
  }

  setServerSettings({ port, lan }) {
    this.cfg = normalize({ ...this.cfg, ...(port !== undefined ? { port } : {}), ...(lan !== undefined ? { lan } : {}) });
    this.emit('save');
  }

  setLogo(side, file) {
    if (!this.cfg.teams[side]) return;
    this.cfg.teams[side].logo = file || '';
    this.cfg = normalize(this.cfg);
    this.changed(true);
  }

  act(a) {
    const c = this.cfg;
    const m = c.manual;
    const team = a && (a.team === 'home' || a.team === 'away') ? a.team : null;
    const delta = clampInt(a && a.delta, -10, 10, 0);
    switch (a && a.type) {
      case 'score':
        if (!team) return { ok: false, error: 'Which team?' };
        m[`${team}Score`] = Math.max(0, Math.min(299, Number(m[`${team}Score`]) + delta));
        break;
      case 'fouls':
        if (!team) return { ok: false, error: 'Which team?' };
        m[`${team}Fouls`] = Math.max(0, Math.min(30, Number(m[`${team}Fouls`]) + delta));
        break;
      case 'period': {
        const i = Math.max(0, PERIODS.indexOf(m.period));
        m.period = PERIODS[Math.max(0, Math.min(PERIODS.length - 1, i + delta))];
        break;
      }
      case 'clock':
        if (a.op === 'start') this.startClock();
        else if (a.op === 'stop') this.stopClock();
        else if (a.op === 'toggle') { if (this.clock.running) this.stopClock(); else this.startClock(); }
        else if (a.op === 'reset') this.setClock(c.periodLength, true);
        else if (a.op === 'set') {
          const v = cleanManual('clock', a.value, null);
          if (!v) return { ok: false, error: 'Enter the time as minutes:seconds, like 8:00.' };
          this.setClock(v, true);
        } else if (a.op === 'adjust') {
          this.clock.remainingMs = Math.max(0, this.manualClockMs() + clampInt(a.seconds, -60, 60, 0) * 1000);
          if (this.clock.running) this.clock.startedAt = Date.now();
        } else return { ok: false, error: 'Unknown clock command.' };
        break;
      case 'new-game':
        Object.assign(m, { homeScore: 0, awayScore: 0, homeFouls: 0, awayFouls: 0, period: '1st', shotClock: '' });
        this.setClock(c.periodLength, true);
        break;
      case 'reset-fouls':
        Object.assign(m, { homeFouls: 0, awayFouls: 0 });
        break;
      case 'swap-teams': {
        // Home and away were set up the wrong way round: swap everything per side.
        const { home, away } = c.teams;
        c.teams = { home: away, away: home };
        for (const [h, aw] of [['homeScore', 'awayScore'], ['homeFouls', 'awayFouls']]) {
          [m[h], m[aw]] = [m[aw], m[h]];
          [c.map[h], c.map[aw]] = [c.map[aw], c.map[h]];
          [c.mode[h], c.mode[aw]] = [c.mode[aw], c.mode[h]];
          [this.live[h], this.live[aw]] = [this.live[aw], this.live[h]];
          for (const obj of [this.live, this.pending, this.ignored]) {
            if (obj[h] === undefined) delete obj[h];
            if (obj[aw] === undefined) delete obj[aw];
          }
        }
        this.pending = {};
        break;
      }
      default:
        return { ok: false, error: 'Unknown action.' };
    }
    this.cfg = normalize(this.cfg);
    this.changed(true);
    return { ok: true };
  }

  // ---- the manual game clock -------------------------------------------------------------

  setClock(text, stop) {
    if (stop) this.clock.running = false;
    this.clock.remainingMs = clockToMs(text);
    if (this.clock.running) this.clock.startedAt = Date.now();
    this.cfg.manual.clock = text;
    this.tick();
  }

  startClock() {
    if (this.clock.running || this.manualClockMs() <= 0) return;
    this.clock.running = true;
    this.clock.startedAt = Date.now();
    this.tick();
  }

  stopClock() {
    if (!this.clock.running) return;
    this.clock.remainingMs = this.manualClockMs();
    this.clock.running = false;
    this.cfg.manual.clock = msToClock(this.clock.remainingMs);
    this.tick();
    this.emit('save');
  }

  // While the manual clock runs, push each new value (tenths under a minute),
  // waking just after the shown value changes.
  tick() {
    clearTimeout(this.clockTimer);
    this.clockTimer = null;
    if (!this.clock.running) {
      this.changed(false);
      return;
    }
    const left = this.manualClockMs();
    if (left <= 0) {
      this.clock.running = false;
      this.clock.remainingMs = 0;
      this.cfg.manual.clock = '0.0';
      this.changed(true);
      return;
    }
    this.changed(false);
    const step = (left > 60000 ? left % 1000 : left % 100) + 1;
    this.clockTimer = setTimeout(() => this.tick(), Math.min(step, left));
  }

  changed(persist) {
    const d = this.display();
    const json = JSON.stringify(d);
    if (json !== this.lastDisplay) {
      this.lastDisplay = json;
      this.rev++;
      this.emit('display', { ...d, rev: this.rev });
    }
    this.emit('control');
    if (persist) this.emit('save');
  }

  currentDisplay() {
    return { ...this.display(), rev: this.rev };
  }

  toConfig() {
    return JSON.parse(JSON.stringify(this.cfg));
  }

  dispose() {
    clearTimeout(this.clockTimer);
  }
}

module.exports = { Scoreboard, normalize, defaults, clockToMs, msToClock, PERIODS };
