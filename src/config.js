'use strict';

// Settings and outputs, stored as JSON in ~/Library/Application Support/Overlay Relay.

const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { parseFps } = require('./args');

const DEFAULT_REPO = (require('../package.json').build || {}).updateRepo || 'Artemis-AV/overlay-relay';

function defaults() {
  return {
    version: 1,
    outputs: [],
    settings: {
      ndiLibPath: '',
      rtmpPort: 1935,
      previews: true,
      openAtLogin: false,
      updates: { repo: DEFAULT_REPO, auto: true, prerelease: false, token: '' },
    },
    resume: [],
  };
}

function newId() {
  return crypto.randomBytes(6).toString('hex');
}

function slugify(s) {
  return String(s || '').toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 48) || 'output';
}

const FPS_CHOICES = ['23.976', '24', '25', '29.97', '30', '50', '59.94', '60'];

// Fill in defaults and clamp anything out of range.
function normalizeOutput(input) {
  const o = input || {};
  const even = (n, lo, hi, d) => {
    const v = parseInt(n, 10);
    return Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) & ~1 : d;
  };
  const fps = parseFps(o.fps);
  return {
    id: typeof o.id === 'string' && o.id ? o.id : newId(),
    name: String(o.name || '').trim().slice(0, 64),
    url: String(o.url || '').trim(),
    width: even(o.width, 16, 7680, 1920),
    height: even(o.height, 16, 4320, 1080),
    fps: FPS_CHOICES.includes(String(o.fps)) ? String(o.fps) : fps.label,
    gpu: o.gpu !== false,
    ndi: o.ndi !== false,
    groups: String(o.groups || '').trim(),
    rtmp: !!o.rtmp,
    rtmpKey: slugify(o.rtmpKey || o.name),
    background: /^#[0-9a-f]{6}$/i.test(o.background || '') ? o.background.toLowerCase() : '#000000',
    bitrate: Math.max(0, Math.min(100000, parseInt(o.bitrate, 10) || 0)), // kbps, 0 = automatic
    autostart: !!o.autostart,
  };
}

function validateOutput(o, all) {
  const errors = {};
  if (!o.name) errors.name = 'Give the output a name.';
  else if (all.some((x) => x.id !== o.id && x.name.toLowerCase() === o.name.toLowerCase())) errors.name = 'Another output already uses this name.';
  if (!/^(https?|file):\/\/\S+$/i.test(o.url)) errors.url = 'Enter a full URL starting with https://.';
  if (!o.ndi && !o.rtmp) errors.destinations = 'Turn on NDI, RTMP, or both.';
  if (o.rtmp && all.some((x) => x.id !== o.id && x.rtmp && x.rtmpKey === o.rtmpKey)) errors.rtmpKey = 'Another output already uses this stream key.';
  return errors;
}

class ConfigStore {
  constructor(dir) {
    this.file = path.join(dir, 'config.json');
    this.data = defaults();
  }

  load() {
    try {
      const raw = JSON.parse(fs.readFileSync(this.file, 'utf8'));
      const d = defaults();
      d.outputs = Array.isArray(raw.outputs) ? raw.outputs.map(normalizeOutput) : [];
      d.settings = { ...d.settings, ...(raw.settings || {}) };
      d.settings.updates = { ...defaults().settings.updates, ...((raw.settings || {}).updates || {}) };
      d.settings.rtmpPort = Math.max(1, Math.min(65535, parseInt(d.settings.rtmpPort, 10) || 1935));
      d.resume = Array.isArray(raw.resume) ? raw.resume : [];
      this.data = d;
    } catch {
      this.data = defaults();
    }
    return this.data;
  }

  save() {
    fs.mkdirSync(path.dirname(this.file), { recursive: true });
    const tmp = `${this.file}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(this.data, null, 2));
    fs.renameSync(tmp, this.file);
  }
}

module.exports = { ConfigStore, normalizeOutput, validateOutput, slugify, FPS_CHOICES, DEFAULT_REPO };
