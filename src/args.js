'use strict';

// Command-line parsing shared by the engine and the UI.
// Accepts both "--key=value" and "--key value" forms, like Recast's cef-ndi runtime.

const BOOLEAN_FLAGS = new Set([
  'engine', 'disable-gpu', 'preview', 'parent-watch', 'json', 'help', 'h', 'version',
  'no-ndi', 'rtmp', 'updated', 'hidden',
]);

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (typeof arg !== 'string' || !arg.startsWith('--')) continue;
    let key = arg.slice(2);
    let value;
    const eq = key.indexOf('=');
    if (eq >= 0) {
      value = key.slice(eq + 1);
      key = key.slice(0, eq);
    } else if (BOOLEAN_FLAGS.has(key)) {
      value = true;
    } else if (i + 1 < argv.length && typeof argv[i + 1] === 'string' && !argv[i + 1].startsWith('--')) {
      value = argv[++i];
    } else {
      value = true;
    }
    out[key] = value;
  }
  return out;
}

// Frame rates are given as "29.97", "59.94", "30", "30000/1001", ...
// NDI wants an exact rational number, so map the broadcast rates to N/1001.
const NTSC_RATES = { '23.976': 24000, '23.98': 24000, '29.97': 30000, '47.952': 48000, '47.95': 48000, '59.94': 60000, '119.88': 120000 };

function parseFps(input) {
  const s = String(input == null ? '' : input).trim();
  if (!s) return { n: 30, d: 1, label: '30' };
  if (s.includes('/')) {
    const [n, d] = s.split('/').map((x) => parseInt(x, 10));
    if (n > 0 && d > 0) return { n, d, label: formatFps(n, d) };
  }
  if (NTSC_RATES[s]) return { n: NTSC_RATES[s], d: 1001, label: s };
  const f = parseFloat(s);
  if (!(f > 0) || f > 240) return { n: 30, d: 1, label: '30' };
  if (Math.abs(f - Math.round(f)) < 1e-6) return { n: Math.round(f), d: 1, label: String(Math.round(f)) };
  const r = Math.round((f * 1001) / 1000);
  if (Math.abs(f - (r * 1000) / 1001) < 0.005) return { n: r * 1000, d: 1001, label: formatFps(r * 1000, 1001) };
  return { n: Math.round(f * 1000), d: 1000, label: String(f) };
}

function formatFps(n, d) {
  const v = n / d;
  if (d === 1) return String(n);
  return (Math.round(v * 100) / 100).toString();
}

function clampInt(value, min, max, fallback) {
  const n = parseInt(value, 10);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(max, n));
}

module.exports = { parseArgs, parseFps, formatFps, clampInt };
