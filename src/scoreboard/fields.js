'use strict';

// The basketball scorebug's live fields, the feed names ScoreSight uses for
// them by default, and how raw OCR text is cleaned up before it goes on air.
// A reading that doesn't look like a valid value is ignored, so the graphic
// keeps the last good one instead of flashing garbage.

const FIELDS = [
  { id: 'homeScore', label: 'Home score', kind: 'score', feed: 'Home Score' },
  { id: 'awayScore', label: 'Away score', kind: 'score', feed: 'Away Score' },
  { id: 'clock', label: 'Game clock', kind: 'clock', feed: 'Time' },
  { id: 'period', label: 'Period', kind: 'period', feed: 'Period' },
  { id: 'shotClock', label: 'Shot clock', kind: 'shot', feed: 'Shot Clock' },
  { id: 'homeFouls', label: 'Home fouls', kind: 'count', feed: 'Home Fouls' },
  { id: 'awayFouls', label: 'Away fouls', kind: 'count', feed: 'Away Fouls' },
];
const FIELD_IDS = FIELDS.map((f) => f.id);
const byId = Object.fromEntries(FIELDS.map((f) => [f.id, f]));

const ORDINALS = { 1: '1st', 2: '2nd', 3: '3rd', 4: '4th' };

// Returns { ok: true, value } or { ok: false }.
function clean(kind, raw) {
  const s = String(raw == null ? '' : raw).trim();
  switch (kind) {
    case 'score':
    case 'count': {
      const digits = s.replace(/[^\d]/g, '');
      if (!digits || digits.length > 3 || s.replace(/[\d\s]/g, '').length > 1) return { ok: false };
      const n = parseInt(digits, 10);
      return n <= (kind === 'score' ? 299 : 30) ? { ok: true, value: n } : { ok: false };
    }
    case 'clock': {
      const mss = (min, sec) => (sec < 60 ? { ok: true, value: `${parseInt(min || '0', 10)}:${String(sec).padStart(2, '0')}` } : { ok: false });
      const t = s.replace(/\s+/g, '');
      let m;
      if ((m = /^(\d{1,2})?[:;](\d{2})$/.exec(t))) return mss(m[1], parseInt(m[2], 10));   // 5:58, 05:58, :45
      if ((m = /^(\d{1,2})\.(\d)$/.exec(t))) {                                             // 45.3: seconds and tenths
        return parseInt(m[1], 10) < 60 ? { ok: true, value: `${parseInt(m[1], 10)}.${m[2]}` } : { ok: false };
      }
      if ((m = /^(\d{1,2})\.(\d{2})$/.exec(t))) return mss(m[1], parseInt(m[2], 10));      // 5.58: the colon read as a dot
      if ((m = /^(\d{1,2})(\d{2})$/.exec(t))) return mss(m[1], parseInt(m[2], 10));        // 558: the colon not read at all
      if ((m = /^(\d{1,2})$/.exec(t))) return mss('0', parseInt(m[1], 10));                // 45: seconds
      return { ok: false };
    }
    case 'period': {
      if (!s) return { ok: false };
      if (/^\d$/.test(s)) {
        const n = parseInt(s, 10);
        if (n === 0) return { ok: false };
        return { ok: true, value: ORDINALS[n] || (n === 5 ? 'OT' : `${n - 4}OT`) };
      }
      const m = /^(\d)\s*(st|nd|rd|th)$/i.exec(s);
      if (m) return { ok: true, value: ORDINALS[m[1]] || `${m[1]}th` };
      if (/^(\d)?\s*OT\s*(\d)?$/i.test(s)) return { ok: true, value: s.toUpperCase().replace(/\s+/g, '') };
      if (/^[A-Za-z]{2,6}$/.test(s)) return { ok: true, value: s.toUpperCase() }; // HALF, FINAL
      return { ok: false };
    }
    case 'shot': {
      if (!s || /^[-–—]+$/.test(s)) return { ok: true, value: '' }; // blank: shot clock off
      if (/^\d{1,2}$/.test(s)) return { ok: true, value: String(parseInt(s, 10)) };
      if (/^\d\.\d$/.test(s)) return { ok: true, value: s };
      return { ok: false };
    }
    default:
      return s ? { ok: true, value: s } : { ok: false };
  }
}

// ScoreSight marks each reading; skip the ones it couldn't read cleanly.
function stateUsable(state) {
  return !state || !/fail/i.test(state);
}

module.exports = { FIELDS, FIELD_IDS, byId, clean, stateUsable };
