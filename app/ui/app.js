'use strict';

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);

let S = null; // state from the app
let SRC = null; // displays, cameras, NDI sources
let tab = 'show';
let previewFeed = null;

const FPS = ['23.976', '24', '25', '29.97', '30', '50', '59.94', '60'];
const SIZES = [[1920, 1080], [1280, 720], [3840, 2160], [1080, 1920]];
const CHROMA = '#00b140';
const GUIDE = 'https://artemis-av.com/guide/';

/** Quiver in a web browser on another computer (web control; see web.js). */
const WEB = window.QUIVER_WEB || null;
/** The keyboard and screen in front of the operator. */
const IS_WINDOWS = /Windows/.test(navigator.userAgent);
if (IS_WINDOWS) document.documentElement.classList.add('win');
if (WEB) document.documentElement.classList.add('web');
/** The computer Quiver runs on (with web control, not the one in front of the operator). */
const HOST_WINDOWS = WEB ? WEB.host === 'windows' : IS_WINDOWS;
/** What to call the computer the app runs on. */
const HOST = HOST_WINDOWS ? 'PC' : 'Mac';

// ---- helpers -------------------------------------------------------------------------

function h(tag, props, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k.startsWith('on') && typeof v === 'function') e.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === 'class') e.className = v;
    else if (k === 'style' && typeof v === 'object') Object.assign(e.style, v);
    else if (k === 'html') e.innerHTML = v;
    else if (k === 'value') e.value = v;
    else if (k === 'checked') e.checked = !!v;
    else e.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid === null || kid === undefined || kid === false) continue;
    e.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  }
  return e;
}

function sw(checked, onchange, title) {
  return h('label', { class: 'switch', title }, h('input', { type: 'checkbox', checked, onchange: (e) => onchange(e.target.checked) }), h('span'));
}

function seg(options, value, onpick) {
  return h('div', { class: 'seg' }, options.map(([v, label]) => h('button', { class: v === value ? 'on' : '', onclick: () => onpick(v) }, label)));
}

// ---- questions in the window --------------------------------------------------------------
//
// The app's web view has no confirm() or prompt(): they answer "Cancel" at
// once without showing anything. These ask in the window instead.

function askBox(body, buttons, onKey) {
  return new Promise((resolve) => {
    const done = (v) => {
      overlay.remove();
      document.removeEventListener('keydown', key, true);
      resolve(v);
    };
    // Keys go to the question only, not to the Show tab or the designer behind it.
    const key = (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        done(buttons.cancel);
      } else if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault();
        done(onKey ? onKey() : buttons.ok);
      }
    };
    const overlay = h('div', { class: 'modal ask', onclick: (e) => { if (e.target === overlay) done(buttons.cancel); } },
      h('div', { class: 'modal-box ask-box' },
        body,
        h('div', { class: 'modal-foot' }, h('span', { class: 'grow' }),
          h('button', { class: 'btn', onclick: () => done(buttons.cancel) }, buttons.cancelLabel),
          h('button', { class: `btn ${buttons.danger ? 'danger-fill' : 'primary'}`, onclick: () => done(onKey ? onKey() : buttons.ok) }, buttons.okLabel))));
    document.body.append(overlay);
    document.addEventListener('keydown', key, true);
    const input = overlay.querySelector('input');
    if (input) {
      input.focus();
      input.select();
    } else overlay.querySelector('.btn.primary, .btn.danger-fill').focus();
  });
}

/** A yes-or-no question. Resolves true for yes. */
function ask(message, { ok = 'OK', cancel = 'Cancel', danger = false } = {}) {
  return askBox(h('div', { class: 'ask-msg' }, message), { ok: true, cancel: false, okLabel: ok, cancelLabel: cancel, danger });
}

/** Ask for a line of text. Resolves the text, or null when cancelled. */
function askText(message, value = '', { ok = 'OK', placeholder = '' } = {}) {
  const input = h('input', { type: 'text', value, placeholder });
  return askBox(h('div', { class: 'ask-msg' }, h('div', { style: { marginBottom: '10px' } }, message), input), { ok: null, cancel: null, okLabel: ok, cancelLabel: 'Cancel' }, () => input.value);
}

function errText(e) {
  if (typeof e === 'string') return e;
  if (e && typeof e === 'object') return Object.values(e).join(' ');
  return String(e);
}

function toast(msg, err = false, ms = 4000) {
  const t = h('div', { class: `toast${err ? ' err' : ''}` }, msg);
  document.getElementById('toasts').append(t);
  setTimeout(() => t.remove(), ms);
}

async function call(cmd, args, ok) {
  try {
    const r = await invoke(cmd, args);
    if (ok) toast(ok);
    refresh();
    return r;
  } catch (e) {
    toast(errText(e), true);
    throw e;
  }
}

const scoreboard = (patch) => call('update_scoreboard', { patch }).catch(() => {});
const act = (action) => call('act', { action }).catch(() => {});

function debounce(fn, ms) {
  let t = null;
  return (...a) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
}

const phone = () => (S && S.settings ? S.settings.phone : { port: 18120, key: '' });
/** Previews and logos, from the phone server on this computer (or, with web control, from the page's own server). */
const local = (path) => (WEB ? `/app${path}${path.includes('?') ? '&' : '?'}web` : `http://127.0.0.1:${phone().port}${path}${path.includes('?') ? '&' : '?'}key=${phone().key}`);
const feedStatus = (id) => ((S && S.feeds) || []).find((f) => f.id === id)?.status || {};
const field = (id) => ((S && S.scoreboard.fields) || []).find((f) => f.field === id);
const lan = () => (SRC && SRC.lanAddress) || 'this-mac.local';

/** Copy text. A web page on another computer (web control, over plain
 * http) has no navigator.clipboard, so it copies the old way there. */
function copyText(text) {
  if (navigator.clipboard && window.isSecureContext) {
    navigator.clipboard.writeText(text).then(() => toast('Copied.'), () => toast('Couldn’t copy it.', true));
    return;
  }
  const t = h('textarea', { style: { position: 'fixed', opacity: '0' } }, text);
  document.body.append(t);
  t.select();
  const ok = document.execCommand('copy');
  t.remove();
  toast(ok ? 'Copied.' : 'Couldn’t copy it.', !ok);
}

function setFocusSafe(input, value) {
  if (document.activeElement !== input && input.value !== value) input.value = value;
}

// ---- tabs and refresh --------------------------------------------------------------------

for (const b of document.querySelectorAll('.tab')) {
  b.addEventListener('click', () => showTab(b.dataset.tab));
}

function showTab(name) {
  tab = name;
  for (const b of document.querySelectorAll('.tab')) b.classList.toggle('active', b.dataset.tab === name);
  for (const p of document.querySelectorAll('.page')) p.classList.toggle('active', p.id === `tab-${name}`);
  loadSources();
  if (name === 'show' && !SH) buildShow();
  if (name === 'design') openDesignTab();
  if (name === 'outputs') buildOutputs();
  if (name === 'reader') {
    // Start from the saved settings (swapping sides moves the boxes).
    R = null;
    buildReader();
  }
  if (name === 'settings') buildSettings();
  render();
}

async function refresh() {
  try {
    S = await invoke('state');
  } catch {
    return;
  }
  for (const n of S.notices || []) toast(n, false, 10000);
  render();
}

async function loadSources() {
  try {
    SRC = await invoke('sources');
  } catch {
    /* keep the old list */
  }
}

function render() {
  if (!S) return;
  renderTop();
  if (tab === 'show') updateShow();
  if (tab === 'design') updateDesign();
  if (tab === 'game') updateGame();
  if (tab === 'outputs') updateOutputs();
  if (tab === 'reader') updateReader();
  if (tab === 'settings') updateSettings();
}

function renderTop() {
  const d = S.scoreboard.display;
  const watching = (S.feeds || []).reduce((n, f) => n + ['ndi', 'srt', 'rtmp'].reduce((m, k) => m + ((f.status[k] && f.status[k].watching) || 0), 0), 0);
  const problems = (S.feeds || []).some((f) => ['ndi', 'srt', 'rtmp', 'display'].some((k) => f.status[k] && !f.status[k].ok));
  const top = document.getElementById('topstatus');
  top.replaceChildren(
    h('span', { class: 'chip' }, h('span', { class: `dot ${d.visible ? 'live' : ''}` }), d.visible ? 'Scorebug on air' : 'Scorebug off air'),
    h('span', { class: 'chip', title: 'Receivers watching all outputs' }, h('span', { class: `dot ${problems ? 'bad' : watching ? 'ok' : ''}` }), `${watching} watching`),
  );
  const u = S.update || {};
  const banner = document.getElementById('banner');
  if (u.status === 'available' && u.latest) {
    banner.hidden = false;
    banner.replaceChildren(
      h('span', {}, `Quiver ${u.latest.version} is available.`),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn', onclick: () => invoke('open_external', { url: u.latest.url }) }, 'What’s new'),
      WEB ? h('span', { class: 'small' }, `Install it on the ${HOST}.`) : h('button', { class: 'btn primary', onclick: () => call('install_update') }, 'Install and restart'),
    );
  } else if (['downloading', 'installing', 'relaunching'].includes(u.status)) {
    banner.hidden = false;
    const pct = u.status === 'downloading' ? ` ${Math.round((u.progress || 0) * 100)}%` : '';
    banner.replaceChildren(h('span', {}, `${u.status === 'downloading' ? 'Downloading the update' : u.status === 'installing' ? 'Checking the update' : 'Restarting'}…${pct}`));
  } else {
    banner.hidden = true;
  }
}

// ---- Game ----------------------------------------------------------------------------------

let G = null;

const SPORTS = [['basketball', 'Basketball'], ['football', 'Football'], ['baseball', 'Baseball'], ['softball', 'Softball']];
const isBaseball = (sport) => sport === 'baseball' || sport === 'softball';
const FIELD_COLORS = {
  homeScore: '#3e8ef7', awayScore: '#e5484d', clock: '#f5a524', period: '#a78bfa', shotClock: '#30a46c', homeFouls: '#7dd3fc', awayFouls: '#fda4af',
  down: '#f472b6', toGo: '#fb923c', ballOn: '#facc15', homeTimeouts: '#67e8f9', awayTimeouts: '#fca5a5', inning: '#a78bfa', balls: '#4ade80',
  strikes: '#f87171', outs: '#fbbf24',
};

/** The scoreboard's numbers for the sport being scored: [id, label, color]. */
function sportFields() {
  return ((S && S.scoreboard && S.scoreboard.fields) || []).map((f) => [f.field, f.label, FIELD_COLORS[f.field] || '#3e8ef7']);
}

/** The scorebug templates, the sport's own first (softball uses baseball's). */
function scorebugLooks(sport) {
  const want = isBaseball(sport) ? 'baseball' : sport;
  const mine = (t) => (t.sport || want) === want;
  // Within a sport: the standard design, then the looks (Edge, Glass...), then your own, each A to Z.
  const rank = (t) => ({ standard: 0, custom: 2 })[styleOf(t)] ?? 1;
  return Object.values(TPL || {}).filter((t) => t.category === 'scorebug' && t.id !== '__design')
    .sort((a, b) => mine(b) - mine(a) || rank(a) - rank(b) || String(a.name).localeCompare(String(b.name)));
}

/**
 * A new sport: its numbers, and if the scorebug in use is another sport's,
 * the new sport's scorebug in the same look (Slate stays Slate).
 */
async function setSport(sport) {
  if (sport === S.scoreboard.config.sport) return;
  await scoreboard({ sport });
  const bug = S.show && S.show.scorebug;
  const want = isBaseball(sport) ? 'baseball' : sport;
  const cur = bug && TPL && TPL[bug.template];
  if (bug && (!cur || (cur.sport && cur.sport !== want))) {
    const mine = scorebugLooks(sport).filter((t) => t.sport === want);
    const look = (cur && cur.look && mine.find((t) => t.look === cur.look)) || mine[0];
    if (look) await call('show', { action: { type: 'save', item: Object.assign({}, bug, { template: look.id }), list: '' } }).catch(() => {});
  }
}

/** Little lights for a count: balls, strikes, outs. Clicking one sets the count. */
function dots(n, onpick) {
  const el = h('span', { class: 'dots' });
  el.set = (v, color) => {
    el.replaceChildren(...Array.from({ length: n }, (_, i) => h('button', { class: `dot-btn${i < v ? ' on' : ''}`, style: i < v ? { background: color } : {},
      title: `Set to ${i + 1 === v ? i : i + 1}`, onclick: () => onpick(i + 1 === v ? i : i + 1) })));
  };
  return el;
}

function teamBlock(side, sport) {
  const name = h('input', { type: 'text', class: 'name', placeholder: side === 'home' ? 'HOME' : 'AWAY', onchange: (e) => scoreboard({ teams: { [side]: { name: e.target.value } } }) });
  const color = h('input', { type: 'color', title: 'Team color', oninput: debounce((e) => scoreboard({ teams: { [side]: { color: e.target.value } } }), 250) });
  const logo = h('div', { class: 'logo', title: 'Choose a logo (right-click to remove)', onclick: () => call('pick_logo', { team: side }).catch(() => {}), oncontextmenu: (e) => { e.preventDefault(); call('clear_logo', { team: side }).catch(() => {}); } }, '+');
  const score = h('div', { class: 'score' });
  const fouls = h('b');
  const bonus = h('span', { class: 'badge', hidden: true }, 'BONUS');
  const timeouts = h('b');
  const src = h('div', { class: 'src' });
  // Football: a touchdown, field goal, two points (a safety or a conversion), one (the kick).
  const adds = sport === 'football' ? [6, 3, 2, 1] : isBaseball(sport) ? [1, 2] : [1, 2, 3];
  const ball = sport === 'football' ? h('button', { class: 'btn small ball', title: 'This team has the ball (click again: nobody)',
    onclick: () => act({ type: 'possession', team: S.scoreboard.display[side].possession ? null : side }) }, 'Has the ball') : null;
  const batting = isBaseball(sport) ? h('span', { class: 'badge', hidden: true }, 'AT BAT') : null;
  const setScore = h('button', { class: 'btn small', onclick: async () => { const v = await askText(`${side === 'home' ? 'Home' : 'Away'} ${isBaseball(sport) ? 'runs' : 'score'}`, String(S.scoreboard.display[side].score), { ok: 'Set' }); if (v !== null && /^\d+$/.test(v.trim())) act({ type: 'set-score', team: side, value: Number(v.trim()) }); } }, isBaseball(sport) ? 'Set runs…' : 'Set score…');
  const extra = sport === 'football'
    ? h('div', { class: 'fouls' }, 'Timeouts',
      h('button', { class: 'btn icon', title: 'A timeout used', onclick: () => act({ type: 'timeouts', team: side, delta: -1 }) }, '−'),
      timeouts,
      h('button', { class: 'btn icon', title: 'One back', onclick: () => act({ type: 'timeouts', team: side, delta: 1 }) }, '+'),
      h('span', { class: 'grow' }), setScore)
    : isBaseball(sport)
      ? h('div', { class: 'fouls' }, batting, h('span', { class: 'grow' }), setScore)
      : h('div', { class: 'fouls' }, 'Fouls',
        h('button', { class: 'btn icon', onclick: () => act({ type: 'fouls', team: side, delta: -1 }) }, '−'),
        fouls,
        h('button', { class: 'btn icon', onclick: () => act({ type: 'fouls', team: side, delta: 1 }) }, '+'),
        bonus,
        h('span', { class: 'grow' }), setScore);
  const roster = h('div', { class: 'roster-link' });
  const root = h('div', { class: 'team' },
    h('div', { class: 'head' }, logo, name, color),
    score,
    h('div', { class: `btns c${adds.length + 1}` },
      adds.map((n) => h('button', { class: 'btn', onclick: () => act({ type: 'score', team: side, delta: n }) }, `+${n}`)),
      h('button', { class: 'btn', onclick: () => act({ type: 'score', team: side, delta: -1 }) }, '−1')),
    ball && h('div', { class: 'row', style: { marginTop: '8px' } }, ball),
    extra,
    src,
    roster);
  return { root, name, color, logo, score, fouls, bonus, timeouts, ball, batting, src, roster };
}

/**
 * A team's roster spreadsheet, under its score: link one, pick its sheet, and
 * see what was read. Graphics linked to the roster (a player's lower third, a
 * starting lineup) fill in from it, and follow it whenever it's saved.
 */
function renderRosterLink(el, side) {
  const r = (S.rosters || {})[side] || null;
  const sig = JSON.stringify(r && [r.path, r.sheet, r.sheets, r.error, r.players.length, r.players.filter((p) => p.starter).length, r.readAt]);
  if (el.dataset.sig === sig) return;
  el.dataset.sig = sig;
  const team = side;
  const pick = () => call('pick_roster', { team }).catch(() => {});
  if (!r) {
    el.replaceChildren(h('div', { class: 'row' },
      h('button', { class: 'btn small', title: 'An Excel workbook or a CSV file with a row for each player', onclick: pick }, 'Link a roster…'),
      h('span', { class: 'faint small' }, 'For player lower thirds and starting lineups')));
    return;
  }
  const starters = r.players.filter((p) => p.starter).length;
  const read = r.readAt ? new Date(r.readAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' }) : '';
  el.replaceChildren(
    h('div', { class: 'row' },
      h('span', { class: 'dim small' }, 'Roster'),
      h('button', { class: 'btn small link', title: WEB ? `${r.file}\nClick to download it` : `${r.path}\nClick to open it`, onclick: () => call('open_roster', { team }).catch(() => {}) }, r.file),
      r.sheets && r.sheets.length > 1 && h('select', { title: 'The sheet the players come from', onchange: (e) => call('set_roster_sheet', { team, sheet: e.target.value }).catch(() => {}) },
        r.sheets.map((s) => h('option', { value: s, selected: s === r.sheet }, s))),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn small', title: 'Link another spreadsheet', onclick: pick }, 'Change…'),
      h('button', { class: 'btn icon', title: 'Unlink the roster (graphics keep what they say)', onclick: async () => {
        if (await ask(`Unlink ${r.file}? Graphics linked to it keep what they say now.`, { ok: 'Unlink' })) call('clear_roster', { team }).catch(() => {});
      } }, '×')),
    r.error
      ? h('div', { class: 'small err' }, r.error)
      : h('div', { class: 'faint small' }, `${r.players.length} player${r.players.length === 1 ? '' : 's'}, ${starters} starter${starters === 1 ? '' : 's'}.${read ? ` Read at ${read}, and again whenever it’s saved.` : ''}`));
}

/** Football's down, distance, ball on and flag. */
function footballPanel() {
  const down = h('div');
  const toGo = h('b', { class: 'val' });
  const ballOn = h('input', { type: 'number', min: 1, max: 50, placeholder: '–', title: 'The yard line, 1 to 50 (empty hides it)', onchange: (e) => act({ type: 'ball-on', value: e.target.value }) });
  const step = (d) => {
    const cur = parseInt(S.scoreboard.display.toGo, 10);
    act({ type: 'to-go', value: String(isNaN(cur) ? 10 : Math.min(99, Math.max(1, cur + d))) });
  };
  const flag = h('button', { class: 'btn flag', title: 'A flag on the play', onclick: () => act({ type: 'flag', on: !S.scoreboard.display.flag }) }, 'Flag');
  const root = h('div', { class: 'sport-panel' },
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'Down'), down),
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'To go'),
      h('button', { class: 'btn icon', onclick: () => step(-1) }, '−'), toGo, h('button', { class: 'btn icon', onclick: () => step(1) }, '+'),
      h('button', { class: 'btn small', onclick: () => act({ type: 'to-go', value: 'Goal' }) }, 'Goal')),
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'Ball on'), ballOn),
    h('button', { class: 'btn', title: 'A new set of downs', onclick: () => act({ type: 'first-down' }) }, '1st & 10'),
    flag);
  return { root, down, toGo, ballOn, flag };
}

/** Baseball and softball: the inning, the count, outs and runners. */
function baseballPanel() {
  const inning = h('b', { class: 'val' });
  const half = h('div');
  const count = (balls, strikes) => act({ type: 'count', balls, strikes });
  const balls = dots(3, (v) => count(v, Number(S.scoreboard.display.strikes) || 0));
  const strikes = dots(2, (v) => count(Number(S.scoreboard.display.balls) || 0, v));
  const outs = dots(3, (v) => act({ type: 'outs', delta: v - (Number(S.scoreboard.display.outs) || 0) }));
  const base = (n, label) => h('button', { class: `base b${n}`, title: `Runner on ${label}`, onclick: () => act({ type: 'base', base: n }) }, h('span', {}));
  const bases = { 1: base(1, 'first'), 2: base(2, 'second'), 3: base(3, 'third') };
  const root = h('div', { class: 'sport-panel baseball' },
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'Inning'),
      h('button', { class: 'btn icon', title: 'Previous inning', onclick: () => act({ type: 'inning', delta: -1 }) }, '‹'),
      inning,
      h('button', { class: 'btn icon', title: 'Next inning', onclick: () => act({ type: 'inning', delta: 1 }) }, '›'),
      half,
      h('button', { class: 'btn small', title: 'Three outs: the next half-inning', onclick: () => act({ type: 'half-inning', delta: 1 }) }, 'Next half')),
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'Balls'), balls, h('button', { class: 'btn', onclick: () => act({ type: 'pitch', result: 'ball' }) }, 'Ball')),
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'Strikes'), strikes,
      h('button', { class: 'btn', onclick: () => act({ type: 'pitch', result: 'strike' }) }, 'Strike'),
      h('button', { class: 'btn', title: 'A strike, but never the third', onclick: () => act({ type: 'pitch', result: 'foul' }) }, 'Foul')),
    h('div', { class: 'grp' }, h('button', { class: 'btn small', title: 'Back to 0-0', onclick: () => count(0, 0) }, 'New batter')),
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'Outs'), outs,
      h('button', { class: 'btn', title: 'An out (the third ends the half-inning)', onclick: () => act({ type: 'outs', delta: 1 }) }, 'Out')),
    h('div', { class: 'grp' }, h('span', { class: 'dim' }, 'On base'), h('div', { class: 'diamond' }, bases[3], bases[2], bases[1]),
      h('button', { class: 'btn small', onclick: () => act({ type: 'clear-bases' }) }, 'Clear')));
  return { root, inning, half, balls, strikes, outs, bases };
}

function buildGame() {
  const page = document.getElementById('tab-game');
  const sport = (S && S.scoreboard.config.sport) || 'basketball';
  const feedSel = h('select', { onchange: (e) => { previewFeed = e.target.value; G.img.dataset.src = ''; updateGame(); } });
  const img = h('img', { alt: '' });
  const empty = h('div', { class: 'empty' });
  const chips = h('span', { class: 'outputs-chips' });
  const onair = h('button', { class: 'onair', onclick: () => act({ type: 'on-air', on: !S.scoreboard.display.visible }) });
  const sportSeg = h('div');
  const home = teamBlock('home', sport);
  const away = teamBlock('away', sport);
  const clock = h('div', { class: 'clock' });
  const period = h('div', { class: 'period' });
  const startStop = h('button', { class: 'btn big primary', onclick: () => act({ type: 'clock', op: 'toggle' }) });
  const shot = h('div', { class: 'shot' });
  const caption = h('input', { type: 'text', class: 'grow', placeholder: 'A line under the scorebug', onchange: (e) => scoreboard({ caption: e.target.value }) });
  const show = {};
  const showSwitch = (key, label) => {
    show[key] = h('input', { type: 'checkbox', onchange: (e) => scoreboard({ show: { [key]: e.target.checked } }) });
    return h('label', { class: 'check' }, h('span', { class: 'switch' }, show[key], h('span')), label);
  };
  const look = h('select', { class: 'grow', title: 'Which scorebug design', onchange: (e) => {
    const bug = S.show && S.show.scorebug;
    if (bug) call('show', { action: { type: 'save', item: Object.assign({}, bug, { template: e.target.value }), list: '' } }).catch(() => {});
  } });
  // Which channel the scorebug goes to: only asked once more than one is in use.
  const channel = h('select', { class: 'grow', title: 'Which outputs the scorebug goes to: the ones showing this channel', onchange: (e) => {
    const bug = S.show && S.show.scorebug;
    if (bug) call('show', { action: { type: 'save', item: Object.assign({}, bug, { channel: Number(e.target.value) }), list: '' } }).catch(() => {});
  } });
  const channelRow = h('div', { class: 'row', style: { marginTop: '10px' } }, h('span', { class: 'dim' }, 'Channel'), channel);
  const position = h('div');
  const scale = h('input', { type: 'range', min: 50, max: 150, step: 5, class: 'grow', oninput: debounce((e) => scoreboard({ layout: { scale: Number(e.target.value) } }), 120) });
  const sources = h('tbody');
  const qr = h('div', { class: 'qr' });
  const link = h('code', { class: 'small' });
  const fb = sport === 'football' ? footballPanel() : null;
  const bb = isBaseball(sport) ? baseballPanel() : null;
  const shotName = sport === 'football' ? 'Play clock' : 'Shot clock';
  const shotValues = sport === 'football' ? ['40', '25'] : ['30', '24', '14'];

  const readerOff = h('div', {});
  page.replaceChildren(h('div', { class: 'game' },
    h('div', {},
      h('div', { class: 'card' },
        h('div', { class: 'row sport-row' }, h('span', { class: 'dim' }, 'Sport'), sportSeg),
        h('div', { class: 'teams' }, home.root, away.root),
        !bb && h('div', { class: 'clockrow' },
          h('div', {}, clock, h('div', { class: 'row' }, period,
            h('button', { class: 'btn icon', title: sport === 'football' ? 'Previous quarter' : 'Previous period', onclick: () => act({ type: 'period', delta: -1 }) }, '‹'),
            h('button', { class: 'btn icon', title: sport === 'football' ? 'Next quarter' : 'Next period', onclick: () => act({ type: 'period', delta: 1 }) }, '›'))),
          h('div', { class: 'row wrap' },
            startStop,
            h('button', { class: 'btn', onclick: () => act({ type: 'clock', op: 'adjust', seconds: -1 }) }, '−1s'),
            h('button', { class: 'btn', onclick: () => act({ type: 'clock', op: 'adjust', seconds: 1 }) }, '+1s'),
            h('button', { class: 'btn', onclick: async () => { const v = await askText('Game clock (m:ss)', S.scoreboard.display.clock, { ok: 'Set' }); if (v) act({ type: 'clock', op: 'set', value: v.trim() }); } }, 'Set…'),
            h('button', { class: 'btn', onclick: () => act({ type: 'clock', op: 'reset' }) }, 'Reset')),
          h('div', {},
            h('div', { class: 'row' }, h('span', { class: 'dim' }, shotName), shot),
            h('div', { class: 'row' }, shotValues.map((v) => h('button', { class: 'btn', onclick: () => act({ type: 'shot-clock', value: v }) }, v)),
              h('button', { class: 'btn', onclick: () => act({ type: 'shot-clock', value: '' }) }, 'Off')))),
        fb && fb.root,
        bb && bb.root),
      h('div', { class: 'card' },
        h('h2', {}, 'On the scorebug'),
        h('div', { class: 'row' }, h('span', { class: 'dim' }, 'Look'), look),
        channelRow,
        h('div', { class: 'row', style: { marginTop: '10px' } }, h('span', { class: 'dim' }, 'Caption'), caption),
        h('div', { class: 'row wrap', style: { marginTop: '10px', gap: '18px' } }, showSwitch('caption', 'Show the caption'),
          sport === 'basketball' && showSwitch('fouls', 'Fouls'), !bb && showSwitch('shotClock', shotName),
          h('span', { class: 'grow' }), position),
        h('div', { class: 'row', style: { marginTop: '10px' } }, h('span', { class: 'dim' }, 'Size'), scale)),
      h('div', { class: 'card' },
        h('h2', {}, 'Game'),
        h('div', { class: 'row wrap' },
          h('button', { class: 'btn', onclick: async () => { if (await ask(`Start a new game? ${bb ? 'Runs, the inning, the count, outs and runners' : sport === 'football' ? 'Scores, timeouts, downs, the quarter and the clock' : 'Scores, fouls, the period and the clock'} reset.`, { ok: 'New game', danger: true })) act({ type: 'new-game' }); } }, 'New game'),
          h('button', { class: 'btn', onclick: () => act({ type: 'swap-teams' }) }, 'Swap sides'),
          sport === 'basketball' && h('button', { class: 'btn', onclick: () => act({ type: 'reset-fouls' }) }, 'Reset fouls'),
          sport === 'football' && h('button', { class: 'btn', title: 'Both teams back to their full timeouts (the second half)', onclick: () => act({ type: 'reset-timeouts' }) }, 'Reset timeouts')))),
    h('div', {},
      h('div', { class: 'card' },
        h('div', { class: 'row', style: { marginBottom: '10px' } }, h('h2', { style: { margin: 0 } }, 'Output'), feedSel, h('span', { class: 'grow' })),
        h('div', { class: 'preview' }, img, empty),
        h('div', { class: 'outputs-chips', style: { marginTop: '8px' } }, chips),
        onair),
      h('div', { class: 'card' },
        h('h2', {}, 'Where the numbers come from'),
        readerOff,
        h('table', { class: 'fields' }, sources)),
      h('div', { class: 'card' },
        h('h2', {}, 'Score from a phone'),
        h('div', { class: 'row', style: { alignItems: 'flex-start', gap: '12px' } }, qr,
          h('div', { class: 'grow' }, h('div', { class: 'dim small' }, 'Scan with a phone or tablet on the same Wi-Fi.'), h('div', { class: 'spacer' }), link))))));
  G = { sport, feedSel, img, empty, chips, onair, sportSeg, home, away, clock, period, startStop, shot, caption, show, look, channel, channelRow, position, scale, sources, qr, link, readerOff, fb, bb };
}

function chipsFor(st, id) {
  const out = [];
  const names = { ndi: 'NDI', srt: 'SRT', rtmp: 'RTMP', display: 'Display' };
  for (const k of ['ndi', 'srt', 'rtmp', 'display']) {
    const o = st[k];
    if (!o) continue;
    const cls = !o.ok ? 'bad' : o.watching > 0 ? 'ok' : '';
    const txt = !o.ok ? `${names[k]}: problem` : k === 'display' ? names[k] : `${names[k]} ${o.watching}`;
    out.push(h('span', { class: 'chip', title: o.detail }, h('span', { class: `dot ${cls}` }), txt));
  }
  // The frame rate going out, flagged when the Mac can't keep up.
  const want = Number(((S.settings.feeds || []).find((f) => f.id === id) || {}).fps) || 0;
  if (st.running && st.fps > 0) {
    const slow = want > 0 && st.fps < 0.9 * want;
    const title = slow ? `${st.fps.toFixed(1)} of ${want} frames a second: this ${HOST} is too busy. Close other apps, or pick a smaller size or a lower frame rate.` : 'Frames a second going out';
    out.push(h('span', { class: 'chip', title }, h('span', { class: `dot ${slow ? 'bad' : ''}` }), `${st.fps.toFixed(1)} fps`));
  }
  return out;
}

function updateGame() {
  const sb = S.scoreboard;
  const d = sb.display;
  const cfg = sb.config;
  // Another sport has other controls.
  if (!G || G.sport !== cfg.sport) buildGame();
  const feeds = S.settings.feeds;
  if (!feeds.find((f) => f.id === previewFeed)) previewFeed = feeds[0]?.id || null;
  if (G.feedSel.options.length !== feeds.length || [...G.feedSel.options].some((o, i) => o.value !== feeds[i].id || o.text !== feeds[i].name)) {
    G.feedSel.replaceChildren(...feeds.map((f) => h('option', { value: f.id }, f.name)));
  }
  G.feedSel.value = previewFeed || '';
  G.feedSel.hidden = feeds.length < 2;
  const running = previewFeed && feedStatus(previewFeed).running;
  const src = previewFeed ? local(`/preview/${previewFeed}`) : '';
  if (running && G.img.dataset.src !== src) {
    G.img.src = src;
    G.img.dataset.src = src;
  }
  if (!running && G.img.dataset.src) {
    G.img.removeAttribute('src');
    G.img.dataset.src = '';
  }
  // A picture that stopped loading shows a broken-image mark in WebView2; keep it out of sight.
  G.img.style.visibility = running ? '' : 'hidden';
  G.empty.hidden = !!running;
  G.empty.textContent = !feeds.length ? 'Add an output on the Outputs tab.' : S.phoneError ? S.phoneError : 'Turn on an output for this feed (NDI, SRT, RTMP or a display) to see it here.';
  G.chips.replaceChildren(...chipsFor(feedStatus(previewFeed), previewFeed));
  G.onair.textContent = d.visible ? 'ON AIR — click to take it off' : 'Put the scorebug on air';
  G.onair.classList.toggle('on', d.visible);
  G.sportSeg.replaceChildren(seg(SPORTS, cfg.sport, (v) => setSport(v)));

  for (const side of ['home', 'away']) {
    const t = G[side];
    const td = d[side];
    const tc = cfg.teams[side];
    t.root.style.setProperty('--team', tc.color);
    setFocusSafe(t.name, tc.name);
    if (document.activeElement !== t.color) t.color.value = tc.color;
    t.score.textContent = td.score;
    t.fouls.textContent = td.fouls;
    t.bonus.hidden = !td.bonus;
    t.timeouts.textContent = td.timeouts;
    if (t.ball) t.ball.classList.toggle('on', !!td.possession);
    if (t.batting) t.batting.hidden = !td.possession;
    const logo = tc.logo ? `url("${local(`/logo/${side}`)}&v=${tc.logo}")` : '';
    if (t.logo.style.backgroundImage !== logo) t.logo.style.backgroundImage = logo;
    t.logo.classList.toggle('has', !!tc.logo);
    t.logo.textContent = tc.logo ? '' : '+';
    const f = field(`${side}Score`);
    t.src.textContent = f && f.source === 'reader' ? 'From the scoreboard' : '';
    renderRosterLink(t.roster, side);
  }
  G.clock.textContent = d.clock;
  G.period.textContent = d.period;
  G.startStop.textContent = sb.clockRunning ? 'Stop clock' : 'Start clock';
  G.shot.textContent = d.shotClock || '–';
  if (G.fb) {
    const n = { '1st': '1', '2nd': '2', '3rd': '3', '4th': '4' }[d.down] || '0';
    G.fb.down.replaceChildren(seg([['1', '1st'], ['2', '2nd'], ['3', '3rd'], ['4', '4th'], ['0', '—']], n, (v) => act({ type: 'down', value: Number(v) })));
    G.fb.toGo.textContent = d.toGo || '–';
    setFocusSafe(G.fb.ballOn, d.ballOn || '');
    G.fb.flag.classList.toggle('on', !!d.flag);
  }
  if (G.bb) {
    G.bb.inning.textContent = d.inning;
    G.bb.half.replaceChildren(seg([['top', '▲ Top'], ['bottom', '▼ Bottom']], d.top ? 'top' : 'bottom', (v) => {
      if ((v === 'top') !== d.top) act({ type: 'half-inning', delta: v === 'top' ? -1 : 1 });
    }));
    G.bb.balls.set(Number(d.balls) || 0, '#4ade80');
    G.bb.strikes.set(Number(d.strikes) || 0, '#f87171');
    G.bb.outs.set(Number(d.outs) || 0, '#fbbf24');
    d.bases.forEach((on, i) => G.bb.bases[i + 1].classList.toggle('on', !!on));
  }
  setFocusSafe(G.caption, cfg.caption || '');
  for (const k of Object.keys(G.show)) G.show[k].checked = !!cfg.show[k];
  const looks = scorebugLooks(cfg.sport);
  const cur = S.show && S.show.scorebug && S.show.scorebug.template;
  const sig = JSON.stringify([looks.map((t) => [t.id, t.name]), cur]);
  if (G.look.dataset.sig !== sig) {
    G.look.dataset.sig = sig;
    // This sport's looks (and ones for any sport) first; the other sports' under their own heading.
    const want = isBaseball(cfg.sport) ? 'baseball' : cfg.sport;
    const opt = (t) => h('option', { value: t.id, selected: t.id === cur }, t.name);
    const others = looks.filter((t) => t.sport && t.sport !== want);
    G.look.replaceChildren(...looks.filter((t) => !others.includes(t)).map(opt),
      ...(others.length ? [h('optgroup', { label: 'Other sports' }, ...others.map(opt))] : []));
  }
  const bugChannel = chanOf(S.show && S.show.scorebug);
  const chanSig = JSON.stringify([channelList().map((c) => chanLabel(c.id)), bugChannel]);
  G.channelRow.hidden = !multiChannel();
  if (G.channel.dataset.sig !== chanSig) {
    G.channel.dataset.sig = chanSig;
    G.channel.replaceChildren(...channelList().map((c) => h('option', { value: c.id, selected: c.id === bugChannel }, chanLabel(c.id))));
  }
  G.position.replaceChildren(seg([['bottom', 'Bottom'], ['top', 'Top'], ['center', 'Middle']], cfg.layout.position, (v) => scoreboard({ layout: { position: v } })));
  if (document.activeElement !== G.scale) G.scale.value = cfg.layout.scale;

  const reading = S.settings.reader.enabled;
  G.readerOff.hidden = reading;
  if (!reading && !G.readerOff.childNodes.length) {
    G.readerOff.append(h('div', { class: 'dim' }, 'Everything comes from your buttons (and phones).'),
      h('button', { class: 'btn', style: { marginTop: '8px' }, onclick: () => showTab('reader') }, 'Read the gym’s scoreboard instead…'));
  }
  G.sources.hidden = !reading;
  G.sources.replaceChildren(...(!reading ? [] : sportFields().map(([id, label]) => {
    const f = field(id) || {};
    const mode = (cfg.mode && cfg.mode[id]) || 'auto';
    const fromReader = f.source === 'reader';
    return h('tr', {},
      h('td', {}, label),
      h('td', {}, h('span', { class: 'from', title: fromReader ? 'From the scoreboard' : 'From your buttons' }, h('span', { class: `dot ${fromReader ? 'ok' : ''}` }), h('b', {}, f.value || '–'))),
      h('td', { style: { textAlign: 'right' } }, seg([['auto', 'Auto'], ['manual', 'Buttons']], mode, (v) => scoreboard({ mode: { [id]: v } }))));
  })));
  const link = S.phoneLink;
  if (G.link.textContent !== (link || '')) G.link.textContent = link || 'Phone control is off (Settings).';
  if (SRC && SRC.phoneQr && G.qr.dataset.for !== link) {
    G.qr.innerHTML = SRC.phoneQr;
    G.qr.dataset.for = link;
  }
  G.qr.hidden = !link;
}

// ---- Outputs -------------------------------------------------------------------------------

let drafts = []; // { feed, dirty, isNew, errors, el }

/** An output's graphics: which channel, and which of its layers (all when none are picked). */
function graphicsLayers(l, touch) {
  const all = ((S && S.show && S.show.layers) || []);
  const only = l.only || [];
  const pick = (id, on) => {
    const set = new Set(only.length ? only : all.map((x) => x.id));
    if (on) set.add(id);
    else set.delete(id);
    l.only = set.size === all.length ? [] : all.map((x) => x.id).filter((x) => set.has(x));
    touch();
    buildOutputs();
  };
  const channel = h('select', { class: 'chan-pick', title: 'Which channel’s graphics this output shows. Each graphic goes to a channel (Show tab).', onchange: (e) => { l.channel = Number(e.target.value); touch(); } },
    channelList().map((c) => h('option', { value: c.id, selected: c.id === Number(l.channel || 1) }, c.name)));
  return h('div', { class: 'row wrap', style: { gap: '4px 12px' } },
    channel,
    h('span', { class: 'faint small' }, only.length ? 'Shows' : 'Shows all of'),
    all.map((x) => h('label', { class: 'check small' }, h('input', { type: 'checkbox', checked: !only.length || only.includes(x.id), onchange: (e) => pick(x.id, e.target.checked) }), x.name)));
}

/** A channel this output doesn't show yet (for another Graphics item), if there is one. */
function nextChannelFor(f) {
  const shown = new Set(f.layers.filter((l) => l.kind !== 'web').map((l) => Number(l.channel || 1)));
  return (channelList().find((c) => !shown.has(c.id)) || {}).id;
}

function newFeed() {
  const n = S.settings.feeds.length + drafts.filter((d) => d.isNew).length + 1;
  const id = Math.random().toString(16).slice(2, 14);
  return {
    id, name: `Feed ${n}`, width: 1920, height: 1080, fps: '29.97',
    layers: [{ id: Math.random().toString(16).slice(2, 14), kind: 'graphics', name: '', url: '', visible: true, only: [], channel: 1 }],
    ndi: true, ndiGroups: '', srt: false, srtPort: 9000 + n - 1, srtLatency: 120, srtPassphrase: '', rtmp: false, rtmpKey: '',
    display: false, displayScreen: '', keyScreen: '', background: '#000000', ndiBackground: false, bitrate: 0,
  };
}

function buildOutputs() {
  if (!S) return;
  const keep = drafts.filter((d) => d.dirty || d.isNew);
  drafts = S.settings.feeds.map((f) => keep.find((d) => d.feed.id === f.id) || { feed: structuredClone(f), dirty: false, isNew: false, errors: {} });
  drafts.push(...keep.filter((d) => d.isNew));
  const page = document.getElementById('tab-outputs');
  page.replaceChildren(h('div', { class: 'feeds' },
    h('div', { class: 'row', style: { marginBottom: '12px' } },
      h('div', {}, h('h2', { style: { margin: 0 } }, 'Outputs'), h('div', { class: 'dim small' }, 'Each output is a picture (a channel of the show’s graphics, and any web overlays) sent to NDI, SRT, RTMP or a display.')),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn primary', onclick: () => { drafts.push({ feed: newFeed(), dirty: true, isNew: true, errors: {} }); buildOutputs(); } }, '+ New output')),
    drafts.map(feedCard)));
}

function feedCard(d) {
  const f = d.feed;
  const touch = () => {
    d.dirty = true;
    saveBtn.disabled = false;
    revertBtn.hidden = false;
  };
  const set = (k, v) => {
    f[k] = v;
    touch();
  };
  const err = (k) => (d.errors[k] ? h('div', { class: 'err small' }, d.errors[k]) : null);
  const saveBtn = h('button', { class: 'btn primary', disabled: !d.dirty, onclick: async () => {
    try {
      const saved = await invoke('save_feed', { feed: f });
      d.feed = saved;
      d.dirty = false;
      d.isNew = false;
      d.errors = {};
      toast(`Saved ${saved.name}.`);
      await refresh();
      buildOutputs();
    } catch (e) {
      d.errors = typeof e === 'object' ? e : { name: String(e) };
      buildOutputs();
    }
  } }, d.isNew ? 'Add output' : 'Save changes');
  const revertBtn = h('button', { class: 'btn', hidden: !d.dirty, onclick: () => {
    if (d.isNew) drafts = drafts.filter((x) => x !== d);
    else Object.assign(d, { feed: structuredClone(S.settings.feeds.find((x) => x.id === f.id)), dirty: false, errors: {} });
    buildOutputs();
  } }, d.isNew ? 'Cancel' : 'Undo changes');
  const status = h('div', { class: 'outputs-chips', 'data-status': f.id });

  const sizeKey = `${f.width}x${f.height}`;
  const sizeSel = h('select', { onchange: (e) => { if (e.target.value === 'custom') { custom.hidden = false; return; } const [w, hh] = e.target.value.split('x').map(Number); f.width = w; f.height = hh; custom.hidden = true; touch(); } },
    SIZES.map(([w, hh]) => h('option', { value: `${w}x${hh}`, selected: sizeKey === `${w}x${hh}` }, `${w} × ${hh}${hh > w ? ' (vertical)' : ''}`)),
    h('option', { value: 'custom', selected: !SIZES.some(([w, hh]) => `${w}x${hh}` === sizeKey) }, 'Other size'));
  const custom = h('span', { class: 'row', hidden: SIZES.some(([w, hh]) => `${w}x${hh}` === sizeKey) },
    h('input', { type: 'number', value: f.width, min: 16, max: 7680, onchange: (e) => set('width', Number(e.target.value)) }), '×',
    h('input', { type: 'number', value: f.height, min: 16, max: 4320, onchange: (e) => set('height', Number(e.target.value)) }));
  const fpsSel = h('select', { onchange: (e) => set('fps', e.target.value) }, FPS.map((v) => h('option', { value: v, selected: f.fps === v }, `${v} fps`)));

  const layerStatus = (id) => (feedStatus(f.id).layers || []).find((l) => l.id === id)?.status || '';
  const layers = h('div', { class: 'layers' }, f.layers.map((l, i) => h('div', { class: 'layer' },
    h('span', { style: { width: '96px' }, class: 'dim' }, l.kind === 'web' ? 'Web overlay' : 'Graphics'),
    l.kind === 'web'
      ? h('div', { class: 'grow' }, h('input', { type: 'url', style: { width: '100%' }, value: l.url, placeholder: 'https://… (the overlay’s output link)', onchange: (e) => { l.url = e.target.value.trim(); touch(); } }), h('div', { class: 'faint small', 'data-layer': l.id }, layerStatus(l.id)))
      : h('div', { class: 'grow' }, graphicsLayers(l, touch), h('div', { class: 'faint small', 'data-layer': l.id }, layerStatus(l.id))),
    h('span', { title: 'Show on this output' }, sw(l.visible, async (on) => {
      l.visible = on;
      if (d.isNew) return touch();
      try { await invoke('set_layer_visible', { feed: f.id, layer: l.id, visible: on }); } catch (e) { toast(errText(e), true); }
    })),
    h('button', { class: 'btn icon', title: 'Move down (in front)', disabled: i === f.layers.length - 1, onclick: () => { f.layers.splice(i + 1, 0, f.layers.splice(i, 1)[0]); touch(); buildOutputs(); } }, '↓'),
    h('button', { class: 'btn icon', title: 'Move up (behind)', disabled: i === 0, onclick: () => { f.layers.splice(i - 1, 0, f.layers.splice(i, 1)[0]); touch(); buildOutputs(); } }, '↑'),
    h('button', { class: 'btn icon danger', title: 'Remove', onclick: () => { f.layers.splice(i, 1); touch(); buildOutputs(); } }, '×'))),
    h('div', { class: 'row', style: { marginTop: '8px' } },
      h('button', { class: 'btn', onclick: () => { f.layers.push({ id: Math.random().toString(16).slice(2, 14), kind: 'web', name: '', url: '', visible: true }); touch(); buildOutputs(); } }, '+ Web overlay'),
      nextChannelFor(f) && h('button', { class: 'btn', title: 'The show’s graphics from a channel this output doesn’t show yet', onclick: () => { f.layers.push({ id: Math.random().toString(16).slice(2, 14), kind: 'graphics', name: '', url: '', visible: true, only: [], channel: nextChannelFor(f) }); touch(); buildOutputs(); } }, '+ Graphics'),
      h('span', { class: 'faint small' }, 'Lower in the list is in front.')),
    err('layers'));

  const screens = (SRC && SRC.screens) || [];
  const screenSel = (value, onpick, none) => h('select', { onchange: (e) => onpick(e.target.value) },
    none && h('option', { value: '', selected: !value }, none),
    !none && h('option', { value: '', selected: !value }, 'The first display that isn’t the main one'),
    screens.map((s) => h('option', { value: s.id, selected: value === s.id }, `${s.name} (${s.width}×${s.height})${s.main ? ' — main screen' : ''}`)));

  const dest = (key, title, desc, body) => h('div', { class: 'dest' },
    h('div', { class: 'row' }, sw(f[key], (on) => { set(key, on); buildOutputs(); }), h('b', {}, title), h('span', { class: 'dim small' }, desc), h('span', { class: 'grow' })),
    f[key] && h('div', { class: 'body' }, body));

  const srtUrl = `srt://${lan()}:${f.srtPort}`;
  const rtmpUrl = `rtmp://${lan()}:${S.settings.rtmpPort}/live/${f.rtmpKey || 'key'}`;
  const bgSel = (c) => h('button', { class: `swatch${f.background.toLowerCase() === c ? ' sel' : ''}`, style: { background: c }, title: c === CHROMA ? 'Chroma green' : c, onclick: () => { set('background', c); buildOutputs(); } });

  d.el = h('div', { class: 'card' },
    h('div', { class: 'feed-head' },
      h('input', { type: 'text', class: `title${d.errors.name ? ' invalid' : ''}`, value: f.name, onchange: (e) => set('name', e.target.value) }),
      status, h('span', { class: 'grow' }), revertBtn, saveBtn,
      !d.isNew && h('button', { class: 'btn danger', onclick: async () => { if (await ask(`Remove ${f.name}?`, { ok: 'Remove', danger: true })) { await call('remove_feed', { id: f.id }); buildOutputs(); } } }, 'Remove')),
    err('name'),
    h('h3', {}, 'Picture'),
    h('div', { class: 'row wrap' }, sizeSel, custom, fpsSel),
    h('h3', {}, 'Graphics'),
    layers,
    h('h3', {}, 'Send to'),
    dest('ndi', 'NDI', 'vMix, OBS, TriCaster and other NDI apps', [
      h('div', { class: 'small' }, 'Shows up on the network as ', h('b', {}, `${f.name}`), ` from this ${HOST}.`),
      h('div', { class: 'row', style: { marginTop: '6px' } }, h('label', { class: 'check' }, sw(f.ndiBackground, (on) => set('ndiBackground', on)), 'Use the background color on NDI too (no transparency)')),
      SRC && SRC.ndi && !SRC.ndi.ok && h('div', { class: 'err small', style: { marginTop: '6px' } }, SRC.ndi.error),
    ]),
    dest('srt', 'SRT', 'a stream other computers and encoders pull', [
      h('div', { class: 'field' }, h('label', {}, 'Port'), h('div', {}, h('input', { type: 'number', value: f.srtPort, min: 1024, max: 65535, onchange: (e) => set('srtPort', Number(e.target.value)) }), err('srtPort'))),
      h('div', { class: 'field' }, h('label', {}, 'Latency'), h('div', { class: 'row' }, h('input', { type: 'number', value: f.srtLatency, min: 20, max: 8000, onchange: (e) => set('srtLatency', Number(e.target.value)) }), h('span', { class: 'dim' }, 'ms'))),
      h('div', { class: 'field' }, h('label', {}, 'Passphrase'), h('div', {}, h('input', { type: 'password', value: f.srtPassphrase, placeholder: 'None', onchange: (e) => set('srtPassphrase', e.target.value) }), err('srtPassphrase'), h('div', { class: 'help' }, 'Optional: 10 to 79 characters. Receivers then need it too.'))),
      h('div', { class: 'urlbox' }, h('span', { class: 'dim' }, 'Receivers open'), h('code', {}, srtUrl), h('span', { class: 'faint small' }, 'as caller')),
    ]),
    dest('rtmp', 'RTMP', `players pull it from this ${HOST}`, [
      h('div', { class: 'field' }, h('label', {}, 'Stream key'), h('div', {}, h('input', { type: 'text', value: f.rtmpKey, placeholder: 'from the name', onchange: (e) => set('rtmpKey', e.target.value) }), err('rtmpKey'))),
      h('div', { class: 'urlbox' }, h('span', { class: 'dim' }, 'Players open'), h('code', {}, rtmpUrl)),
      S.rtmpError && h('div', { class: 'err small' }, S.rtmpError),
    ]),
    dest('display', 'Display', 'full screen on a display: HDMI into an ATEM or another switcher', [
      h('div', { class: 'field' }, h('label', {}, 'Show on'), screenSel(f.displayScreen, (v) => set('displayScreen', v))),
      h('div', { class: 'field' }, h('label', {}, 'Key on'), h('div', {}, screenSel(f.keyScreen, (v) => set('keyScreen', v), 'No key output'), err('keyScreen'), h('div', { class: 'help' }, 'For a switcher’s fill + key: a second display shows the key in black and white.'))),
    ]),
    h('h3', {}, 'Background'),
    h('div', { class: 'row' }, bgSel('#000000'), bgSel(CHROMA), bgSel('#0047bb'), bgSel('#ffffff'),
      h('input', { type: 'color', value: f.background, title: 'Another color', onchange: (e) => { set('background', e.target.value); buildOutputs(); } }),
      h('span', { class: 'dim small' }, 'Fills the see-through parts on SRT, RTMP and the display. Chroma green keys out on an ATEM.')),
    h('h3', {}, 'Quality'),
    h('div', { class: 'row' }, h('span', { class: 'dim' }, 'SRT and RTMP bitrate'), h('input', { type: 'number', value: f.bitrate || '', placeholder: 'Auto', min: 0, max: 100000, onchange: (e) => set('bitrate', Number(e.target.value) || 0) }), h('span', { class: 'dim' }, 'kbps')));
  return d.el;
}

function updateOutputs() {
  if (!drafts.length && S.settings.feeds.length) buildOutputs();
  for (const el of document.querySelectorAll('[data-status]')) el.replaceChildren(...chipsFor(feedStatus(el.dataset.status), el.dataset.status));
  for (const el of document.querySelectorAll('[data-layer]')) {
    for (const f of S.feeds || []) {
      const l = (f.status.layers || []).find((x) => x.id === el.dataset.layer);
      if (l && el.textContent !== l.status) el.textContent = l.status;
    }
  }
}

// ---- Scoreboard reader --------------------------------------------------------------------

let R = null; // { reader draft, selected field }

function readerDraft() {
  return structuredClone(S.settings.reader);
}

const saveReader = debounce(async () => {
  try {
    await invoke('save_reader', { reader: R.reader });
    await refresh();
  } catch (e) {
    toast(errText(e), true);
  }
}, 300);

function buildReader() {
  if (!S) return;
  R = R || { reader: readerDraft(), selected: 'homeScore' };
  const r = R.reader;
  const page = document.getElementById('tab-reader');
  const setR = (k, v, rebuild = true) => {
    r[k] = v;
    saveReader();
    if (rebuild) buildReader();
  };
  const kinds = [['camera', 'Camera or capture card'], ['ndi', 'NDI'], ['file', 'Video file'], ['feed', 'ScoreSight or data feed']];
  const cams = (SRC && SRC.cameras) || [];
  const ndis = (SRC && SRC.ndiSources) || [];
  let sourceBody = null;
  if (r.kind === 'camera') {
    sourceBody = h('select', { style: { width: '100%' }, onchange: (e) => setR('device', e.target.value) }, h('option', { value: '' }, cams.length ? 'Pick one' : 'No cameras found'), cams.map((c) => h('option', { value: c.id, selected: r.device === c.id }, c.name)));
  } else if (r.kind === 'ndi') {
    sourceBody = h('div', { class: 'row' }, h('select', { class: 'grow', onchange: (e) => setR('device', e.target.value) }, h('option', { value: '' }, ndis.length ? 'Pick one' : 'Looking for NDI sources…'),
      [...new Set([...ndis, r.device].filter(Boolean))].map((n) => h('option', { value: n, selected: r.device === n }, n))),
      h('button', { class: 'btn', onclick: async () => { await loadSources(); buildReader(); } }, 'Refresh'));
  } else if (r.kind === 'file') {
    sourceBody = h('div', { class: 'row' }, h('code', { class: 'grow small' }, r.path || 'None chosen'),
      h('button', { class: 'btn', onclick: async () => { const p = await invoke('pick_video_file'); if (p) setR('path', p); } }, 'Choose…'));
  } else if (r.kind === 'feed') {
    sourceBody = h('div', {},
      h('div', { class: 'field' }, h('label', {}, 'Address'), h('input', { type: 'url', value: r.url, onchange: (e) => setR('url', e.target.value, false) })),
      h('div', { class: 'help' }, 'ScoreSight’s feed is http://127.0.0.1:18099/xml. Below, the name each number has in the feed.'),
      sportFields().map(([id, label]) => h('div', { class: 'field' }, h('label', {}, label), h('input', { type: 'text', value: r.feedMap[id] || '', onchange: (e) => { r.feedMap[id] = e.target.value; saveReader(); } }))));
  }
  const video = r.kind !== 'feed' && r.kind !== 'none';
  const FIELDS = sportFields();
  if (!FIELDS.some((f) => f[0] === R.selected)) R.selected = (FIELDS[0] || ['homeScore'])[0];
  const list = h('div', { class: 'fieldlist' }, FIELDS.map(([id, label, color]) => {
    const b = r.boxes.find((x) => x.field === id);
    const f = field(id) || {};
    return h('div', { class: `item${R.selected === id ? ' sel' : ''}`, onclick: () => { R.selected = id; buildReader(); } },
      h('span', { class: 'sw', style: { background: color } }),
      h('div', {}, h('div', {}, label), h('div', { class: 'faint small', 'data-reading': id })),
      video ? (b ? h('span', { class: 'dim small' }, 'boxed') : h('span', { class: 'faint small' }, 'no box')) : h('span'));
  }));
  const sel = r.boxes.find((x) => x.field === R.selected);
  const boxTools = video && h('div', { class: 'card' },
    h('h2', {}, (FIELDS.find((x) => x[0] === R.selected) || ['', ''])[1]),
    !sel ? h('div', { class: 'dim' }, 'Drag on the video to draw a box around these digits.') : h('div', {},
      h('div', { class: 'field stack' }, h('label', {}, 'Digits'), seg([['segments', 'Seven-segment'], ['text', 'Printed or matrix']], sel.style, (v) => { sel.style = v; saveReader(); buildReader(); })),
      sel.style === 'segments' && h('div', { class: 'field' }, h('label', {}, 'Lean'), h('div', { class: 'row' },
        h('input', { type: 'number', value: sel.slant, step: 1, min: -20, max: 20, onchange: (e) => { sel.slant = Number(e.target.value); saveReader(); } }), h('span', { class: 'dim' }, '°'),
        h('button', { class: 'btn', onclick: async () => { try { sel.slant = await invoke('detect_slant', { x: sel.x, y: sel.y, w: sel.w, h: sel.h }); saveReader(); buildReader(); } catch (e) { toast(errText(e), true); } } }, 'Detect'))),
      h('div', { class: 'row', style: { marginTop: '8px' } }, h('button', { class: 'btn danger', onclick: () => { r.boxes = r.boxes.filter((x) => x !== sel); saveReader(); buildReader(); } }, 'Remove box'))));

  const vid = h('div', { class: 'video' }, h('img', { alt: '', id: 'readerImg' }), h('div', { class: 'empty', id: 'readerEmpty' }, 'Waiting for video…'));
  if (video) attachBoxEditor(vid);

  page.replaceChildren(h('div', { class: 'reader' },
    h('div', {},
      h('div', { class: 'card' },
        h('div', { class: 'row' }, h('h2', { style: { margin: 0 } }, 'Read the scoreboard'), h('span', { class: 'grow' }), h('span', { class: 'small dim', id: 'readerStatus' })),
        h('div', { class: 'help' }, 'Point a camera at the gym’s scoreboard (or use a capture card, NDI or a recording), then draw a box around each number.')),
      video ? h('div', { class: 'card' },
        h('div', { class: 'row', style: { marginBottom: '8px' } },
          h('label', { class: 'check' }, sw(!!R.view, (on) => { R.view = on; updateReader(); buildReader(); }), 'Show what the reader sees'),
          h('span', { class: 'small dim' }, R.view ? 'White is lit, black isn’t. Each box shows exactly what it reads.' : '')),
        vid) : null,
      !video && r.kind === 'feed' && h('div', { class: 'card' }, sourceBody)),
    h('div', {},
      h('div', { class: 'card' },
        h('div', { class: 'row' }, h('label', { class: 'check' }, sw(r.enabled, (on) => setR('enabled', on)), h('b', {}, r.enabled ? 'Reading' : 'Off'))),
        h('h3', {}, 'From'),
        h('select', { style: { width: '100%' }, onchange: (e) => { r.kind = e.target.value; r.device = ''; saveReader(); buildReader(); } },
          h('option', { value: 'none', selected: r.kind === 'none' }, 'Pick a source'),
          kinds.map(([v, l]) => h('option', { value: v, selected: r.kind === v }, l))),
        video && h('div', { style: { marginTop: '8px' } }, sourceBody),
        h('div', { class: 'field' }, h('label', { title: 'How often the reader looks at the video. At 30, every frame of most cameras.' }, 'Readings a second'), h('input', { type: 'number', min: 1, max: 30, value: r.rate, onchange: (e) => setR('rate', Number(e.target.value), false) }))),
      video && pictureCard(),
      h('div', { class: 'card' }, h('h2', {}, 'Numbers'), list),
      boxTools)));
  updateReader();
}

const PICTURE_DEFAULTS = { autoLevels: true, black: 0, white: 255, highContrast: false, invert: false, autoInvert: true, italic: 0, connectivity: 0, erode: 0, dilate: 0 };

/** The picture controls, one set for the whole board, as Scoreboard OCR has
 * them. Automatic until a level is moved: the sliders then start from where
 * automatic was cutting, so the picture doesn't jump. Black and white levels
 * cut directly, halfway between them. Each change applies at once, without
 * reopening the video. */
function pictureCard() {
  const r = R.reader;
  const p = (r.picture = { ...PICTURE_DEFAULTS, ...(r.picture || {}) });
  const st = S.reader || {};
  const auto = p.autoLevels;
  const shown = auto && st.autoLevels ? { black: st.autoLevels[0], white: st.autoLevels[1] } : p;
  const changed = () => Object.keys(PICTURE_DEFAULTS).some((k) => p[k] !== PICTURE_DEFAULTS[k]);
  const reset = h('div', { class: 'row', style: { marginTop: '6px' } },
    h('button', { class: 'btn', onclick: () => { r.picture = { ...PICTURE_DEFAULTS }; put(true); } }, 'Back to automatic'));
  reset.hidden = !changed();
  const put = (rebuild = false) => {
    saveReader();
    reset.hidden = !changed();
    if (rebuild) buildReader();
  };
  const slider = (label, key, min, max, help, opts = {}) => {
    const out = h('span', { class: 'num small dim', 'data-level': opts.level ? key : null }, `${opts.level ? shown[key] : p[key]}`);
    const input = h('input', {
      type: 'range', class: 'grow', min, max, step: 1, value: opts.level ? shown[key] : p[key], title: help,
      'data-level': opts.level ? key : null,
      oninput: (e) => {
        const v = Number(e.target.value);
        if (opts.level && p.autoLevels) {
          // Moving a level takes over from automatic, starting where it was.
          const now = (S.reader && S.reader.autoLevels) || [shown.black, shown.white];
          p.autoLevels = false;
          p.black = now[0];
          p.white = now[1];
          document.getElementById('levelsMode').textContent = 'Set by hand';
        }
        p[key] = v;
        if (key === 'black' && p.white <= v) p.white = Math.min(255, v + 1);
        if (key === 'white' && p.black >= v) p.black = Math.max(0, v - 1);
        out.textContent = `${v}`;
        for (const el of document.querySelectorAll('input[data-level]')) if (el !== e.target) el.value = p[el.dataset.level];
        for (const el of document.querySelectorAll('span[data-level]')) el.textContent = `${p[el.dataset.level]}`;
        put();
      },
    });
    return h('div', { class: 'field tune' }, h('label', { title: help }, label), h('div', { class: 'row' }, input, out));
  };
  const check = (label, key, help, rebuild = false, off = false) => {
    const el = h('label', { class: `check${off ? ' faint' : ''}`, title: help }, sw(!!p[key], (on) => { p[key] = on; put(rebuild); }), label);
    el.querySelector('input').disabled = off;
    return el;
  };
  return h('div', { class: 'card picture' },
    h('div', { class: 'row' }, h('h2', { style: { margin: 0 } }, 'Picture'), h('span', { class: 'grow' }),
      h('span', { class: 'small dim', id: 'levelsMode' }, auto ? 'Automatic' : 'Set by hand')),
    h('div', { class: 'help' }, 'For every box. Turn on “Show what the reader sees” to watch the picture change: digits should be solid white, everything else black.'),
    check('High contrast', 'highContrast', 'Brings up dim strokes so they read as bold as the bright ones.'),
    check('Invert colors', 'invert', p.autoInvert ? 'Field auto invert is working this out for each box. Turn it off to choose here.' : 'For dark digits on a light face (LCD and printed boards). Off: light digits on a dark face (LED and bulb boards).', true, p.autoInvert),
    check('Field auto invert', 'autoInvert', 'Works out for each box whether its digits are light or dark, instead of using Invert colors.', true),
    slider('Black level', 'black', 0, 254, 'Raise it to drop dim things (glow, unlit segments, borders) to black.', { level: true }),
    slider('White level', 'white', 1, 255, 'Lower it to bring dim digits up to white. Lit starts halfway between the two levels.', { level: true }),
    slider('Italic correction', 'italic', -30, 30, 'Straightens slanted digits, on top of each box’s lean.'),
    slider('Pixel connectivity', 'connectivity', 0, 10, 'Joins dots and bulbs into solid strokes.'),
    slider('Erode', 'erode', 0, 10, 'Thins what’s lit: pulls apart digits that run together.'),
    slider('Dilate', 'dilate', 0, 10, 'Thickens what’s lit: joins up broken segments.'),
    reset);
}

function attachBoxEditor(vid) {
  const r = R.reader;
  const pos = (e) => {
    const b = vid.getBoundingClientRect();
    return [Math.min(1, Math.max(0, (e.clientX - b.left) / b.width)), Math.min(1, Math.max(0, (e.clientY - b.top) / b.height))];
  };
  for (const b of r.boxes) {
    const color = FIELD_COLORS[b.field] || '#3e8ef7';
    const el = h('div', { class: `box${b.field === R.selected ? ' sel' : ''}`, style: { left: `${b.x * 100}%`, top: `${b.y * 100}%`, width: `${b.w * 100}%`, height: `${b.h * 100}%`, '--c': color } },
      h('span', { class: 'tag' }, (sportFields().find((f) => f[0] === b.field) || [])[1], ' ', h('span', { 'data-boxread': b.field })),
      h('span', { class: 'grip' }));
    el.style.setProperty('--c', color);
    el.addEventListener('mousedown', (e) => {
      e.stopPropagation();
      R.selected = b.field;
      const resize = e.target.classList.contains('grip');
      const [sx, sy] = pos(e);
      const start = { ...b };
      const move = (ev) => {
        const [x, y] = pos(ev);
        if (resize) {
          b.w = Math.max(0.01, Math.min(1 - b.x, start.w + x - sx));
          b.h = Math.max(0.01, Math.min(1 - b.y, start.h + y - sy));
        } else {
          b.x = Math.max(0, Math.min(1 - b.w, start.x + x - sx));
          b.y = Math.max(0, Math.min(1 - b.h, start.y + y - sy));
        }
        Object.assign(el.style, { left: `${b.x * 100}%`, top: `${b.y * 100}%`, width: `${b.w * 100}%`, height: `${b.h * 100}%` });
      };
      const up = () => {
        window.removeEventListener('mousemove', move);
        window.removeEventListener('mouseup', up);
        saveReader();
        buildReader();
      };
      window.addEventListener('mousemove', move);
      window.addEventListener('mouseup', up);
    });
    vid.append(el);
  }
  // Drag on empty video: draw the selected number's box.
  vid.addEventListener('mousedown', (e) => {
    const [sx, sy] = pos(e);
    const ghost = h('div', { class: 'box sel' });
    const color = FIELD_COLORS[R.selected];
    ghost.style.setProperty('--c', color);
    vid.append(ghost);
    let rect = null;
    const move = (ev) => {
      const [x, y] = pos(ev);
      rect = { x: Math.min(sx, x), y: Math.min(sy, y), w: Math.abs(x - sx), h: Math.abs(y - sy) };
      Object.assign(ghost.style, { left: `${rect.x * 100}%`, top: `${rect.y * 100}%`, width: `${rect.w * 100}%`, height: `${rect.h * 100}%` });
    };
    const up = async () => {
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', up);
      if (rect && rect.w > 0.005 && rect.h > 0.005) {
        r.boxes = r.boxes.filter((b) => b.field !== R.selected);
        const box = { field: R.selected, ...rect, style: 'segments', digits: 0, slant: 0 };
        r.boxes.push(box);
        try {
          box.slant = await invoke('detect_slant', { x: box.x, y: box.y, w: box.w, h: box.h });
        } catch { /* no video yet */ }
        saveReader();
      }
      buildReader();
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', up);
  });
}

function updateReader() {
  if (!R) return;
  const st = S.reader;
  const r = R.reader;
  const status = document.getElementById('readerStatus');
  if (status) {
    const waiting = r.kind !== 'feed' && !st?.width;
    status.textContent = !r.enabled ? '' : !st ? 'Starting…' : st.error ? st.error : st.width ? `${st.width}×${st.height}, ${st.rate.toFixed(1)} readings a second` : waiting ? 'Waiting for video…' : `${st.rate.toFixed(1)} readings a second`;
    status.className = `small ${st && st.error ? 'err' : 'dim'}`;
  }
  const img = document.getElementById('readerImg');
  const empty = document.getElementById('readerEmpty');
  if (img) {
    // Only once a picture has come in: until then the preview has nothing to show.
    const live = r.enabled && st && st.running && !st.error && st.width > 0;
    if (st && st.width && st.height) img.parentElement.style.aspectRatio = `${st.width} / ${st.height}`;
    const src = local(R.view ? '/preview/reader-view' : '/preview/reader');
    if (live && img.dataset.src !== src) {
      img.src = src;
      img.dataset.src = src;
    }
    if (!live && img.dataset.src) {
      img.removeAttribute('src');
      img.dataset.src = '';
    }
    img.style.visibility = live ? '' : 'hidden';
    empty.hidden = !!live;
    empty.textContent = !r.enabled ? 'Turn the reader on to see the video.' : (st && st.error) || 'Waiting for video…';
  }
  for (const el of document.querySelectorAll('[data-reading]')) {
    const f = field(el.dataset.reading) || {};
    const txt = f.raw === undefined || f.raw === null ? 'nothing read yet' : `reads “${f.raw}” → ${f.value || '–'}${f.pending ? ` (checking ${f.pending})` : ''}`;
    if (el.textContent !== txt) el.textContent = txt;
  }
  // While the levels are automatic, the sliders follow what the reader is doing.
  const p = r.picture || {};
  if (p.autoLevels !== false && st && st.autoLevels) {
    const lv = { black: st.autoLevels[0], white: st.autoLevels[1] };
    for (const el of document.querySelectorAll('input[data-level]')) if (document.activeElement !== el) el.value = lv[el.dataset.level];
    for (const el of document.querySelectorAll('span[data-level]')) el.textContent = `${lv[el.dataset.level]}`;
  }
  for (const el of document.querySelectorAll('[data-boxread]')) {
    const f = field(el.dataset.boxread) || {};
    const txt = f.raw ? `· ${f.raw}` : '';
    if (el.textContent !== txt) el.textContent = txt;
  }
}

// ---- Settings ------------------------------------------------------------------------------

function buildSettings() {
  if (!S) return;
  const s = S.settings;
  const general = (patch, ok) => call('save_general', { patch }, ok).catch(() => {});
  const u = S.update || {};
  const ndi = SRC && SRC.ndi;
  const page = document.getElementById('tab-settings');
  page.replaceChildren(h('div', { class: 'settings' },
    h('div', { class: 'card', id: 'accountCard' }),
    h('div', { class: 'card' },
      h('h2', {}, 'Phone control'),
      h('div', { class: 'row' }, h('label', { class: 'check' }, sw(s.phone.enabled, (on) => general({ phone: { enabled: on } })), 'Let phones and tablets on this network keep score')),
      h('div', { class: 'field' }, h('label', {}, 'Port'), h('input', { type: 'number', value: s.phone.port, min: 1024, max: 65535, disabled: !!WEB, title: WEB ? `Set on the ${HOST} running Quiver` : 'Web control uses this port too', onchange: (e) => general({ phone: { port: Number(e.target.value) } }) })),
      S.phoneLink && h('div', { class: 'field' }, h('label', {}, 'Link'), h('div', { class: 'row' }, h('code', { class: 'small grow' }, S.phoneLink),
        h('button', { class: 'btn', onclick: () => copyText(S.phoneLink) }, 'Copy'),
        h('button', { class: 'btn', onclick: async () => { if (await ask('Make a new link? Phones using the old one stop working.', { ok: 'New link' })) call('new_phone_link', {}, 'Made a new link.').then(() => { loadSources(); buildSettings(); }); } }, 'New link'))),
      S.phoneError && h('div', { class: 'err' }, S.phoneError)),
    webCard(),
    h('div', { class: 'card' },
      h('h2', {}, 'NDI'),
      ndi ? (ndi.ok ? h('div', {}, 'NDI ', ndi.version, h('div', { class: 'faint small' }, ndi.path)) : h('div', {}, h('div', { class: 'err' }, ndi.error),
        h('button', { class: 'btn', style: { marginTop: '8px' }, onclick: () => invoke('open_external', { url: 'https://ndi.video/tools/' }) }, 'Get NDI Tools'))) : h('div', { class: 'dim' }, 'Checking…'),
      h('div', { class: 'field' }, h('label', {}, 'NDI library'), h('input', { type: 'text', value: s.ndiLibPath, placeholder: 'Found automatically', onchange: (e) => general({ ndiLibPath: e.target.value }) }))),
    h('div', { class: 'card' },
      h('h2', {}, 'RTMP server'),
      h('div', { class: 'field' }, h('label', {}, 'Port'), h('input', { type: 'number', value: s.rtmpPort, min: 1, max: 65535, onchange: (e) => general({ rtmpPort: Number(e.target.value) }) })),
      S.rtmpError && h('div', { class: 'err' }, S.rtmpError)),
    h('div', { class: 'card' },
      h('h2', {}, 'Updates'),
      h('div', {}, `This is Quiver ${S.version}.`),
      h('div', { class: 'row', style: { marginTop: '8px' } }, h('label', { class: 'check' }, sw(s.updates.auto, (on) => general({ updates: { auto: on } })), 'Check for updates automatically')),
      h('div', { class: 'row', style: { marginTop: '8px' } },
        h('button', { class: 'btn', onclick: () => call('check_updates') }, 'Check now'),
        u.status === 'available' && !WEB && h('button', { class: 'btn primary', onclick: () => call('install_update') }, `Install ${u.latest.version} and restart`),
        h('span', { class: 'dim', id: 'updateStatus' }))),
    !WEB && h('div', { class: 'card' },
      h('h2', {}, `This ${HOST}`),
      h('div', { class: 'row' }, h('label', { class: 'check' }, sw(s.openAtLogin, (on) => general({ openAtLogin: on })), HOST_WINDOWS ? 'Open Quiver when you sign in' : 'Open Quiver when you log in')),
      h('div', { class: 'row', style: { marginTop: '10px' } }, h('button', { class: 'btn', onclick: () => invoke('show_data_folder') }, 'Show settings folder'),
        SRC && h('span', { class: 'faint small' }, SRC.dataDir))),
    h('div', { class: 'card' },
      h('h2', {}, 'Help'),
      h('div', { class: 'dim' }, 'The guide explains everything step by step, from the first scorebug on air to designing your own graphics.'),
      h('div', { class: 'row', style: { marginTop: '10px' } }, h('button', { class: 'btn', onclick: () => invoke('open_external', { url: GUIDE }).catch((e) => toast(errText(e), true)) }, 'Open the guide')))));
  accountSig = '';
  updateSettings();
}

/** Web control: on this computer, turning it on and its link; in a browser on another computer, signing out. */
function webCard() {
  if (WEB) {
    return h('div', { class: 'card' },
      h('h2', {}, 'Web control'),
      h('div', { class: 'dim' }, `You’re running Quiver on the ${HOST} from this browser. Everything you do here happens on the ${HOST}, and its outputs keep going if you close this page.`),
      h('div', { class: 'row', style: { marginTop: '10px' } }, h('button', { class: 'btn', onclick: () => invoke('web_sign_out') }, 'Sign out')));
  }
  const s = S.settings;
  const link = S.webLink;
  return h('div', { class: 'card', id: 'webCard' },
    h('h2', {}, 'Web control'),
    h('div', { class: 'row' }, h('label', { class: 'check' }, sw(s.web.enabled, (on) => call('save_general', { patch: { web: { enabled: on } } }).then(async () => { await refresh(); await loadSources(); buildSettings(); }).catch(() => {})), 'Let other computers on this network run Quiver in a web browser')),
    h('div', { class: 'faint small', style: { marginTop: '6px' } }, `They get this whole window, and the graphics still go out from this ${HOST}. It uses the phone control port.`),
    link && [
      h('div', { class: 'field' }, h('label', {}, 'Link'), h('div', { class: 'row' }, h('code', { class: 'small grow' }, link),
        h('button', { class: 'btn', onclick: () => copyText(link) }, 'Copy'),
        h('button', { class: 'btn', onclick: async () => { if (await ask('Make a new link and access code? Every browser using web control is signed out.', { ok: 'New link' })) call('new_web_link', {}, 'Made a new link.').then(() => { loadSources(); buildSettings(); }); } }, 'New link'))),
      h('div', { class: 'field' }, h('label', {}, 'Access code'), h('div', { class: 'row' }, h('code', { class: 'access-code' }, s.web.key.replace(/(.{4})(?=.)/g, '$1 ')),
        h('span', { class: 'faint small' }, `Type it at ${link.replace(/\/?\?key=.*$/, '')}`))),
      SRC && SRC.webQr && h('div', { class: 'qr', style: { marginTop: '10px' }, html: SRC.webQr }),
      h('div', { class: 'field' }, h('label', {}, 'Using it now'), h('div', { id: 'webClients', class: 'small dim' })),
      h('div', { class: 'notice small', style: { marginTop: '10px' } }, 'Anyone with the link or the code can do everything in Quiver. Share them only with people you trust, on a network you trust.'),
    ]);
}

function updateSettings() {
  renderAccount();
  const clients = document.getElementById('webClients');
  if (clients) {
    const list = S.webClients || [];
    const txt = list.length ? list.map((c) => c.address).join(', ') : 'No other computers right now';
    if (clients.textContent !== txt) clients.textContent = txt;
  }
  const el = document.getElementById('updateStatus');
  if (!el) return;
  const u = S.update || {};
  const txt = { checking: 'Checking…', 'up-to-date': 'You have the latest version.', available: `${u.latest && u.latest.version} is available.`, error: u.error || '' }[u.status] || '';
  if (el.textContent !== txt) el.textContent = txt;
}

// ---- Settings: the Artemis AV account, and sync -------------------------------------------

let accountSig = '';

function syncWhen(ms) {
  if (!ms) return '';
  const mins = Math.round((Date.now() - ms) / 60000);
  if (mins < 1) return 'just now';
  if (mins === 1) return 'a minute ago';
  if (mins < 60) return `${mins} minutes ago`;
  return new Date(ms).toLocaleString([], { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });
}

function megabytes(b) {
  if (b < 1048576) return `${Math.ceil(b / 1024)} KB`;
  return `${(b / 1048576).toFixed(b >= 104857600 ? 0 : 1)} MB`;
}

async function accountSignIn() {
  try {
    const r = await invoke('account_sign_in');
    invoke('open_external', { url: r.link }).catch((e) => toast(errText(e), true));
    refresh();
  } catch (e) {
    toast(errText(e), true);
  }
}

/** The status line under the account: how syncing is going. Returns its text and class. */
function syncStatusText(a) {
  const st = a.status || {};
  if (!a.signedIn || !a.sync.on) return ['', 'dim'];
  const used = st.used != null && st.limit ? `. ${megabytes(st.used)} of ${megabytes(st.limit)} used` : '';
  switch (st.state) {
    case 'syncing': return ['Syncing…', 'dim'];
    case 'ok': return [`Up to date, synced ${syncWhen(st.last)}${used}`, 'dim'];
    case 'offline': return [st.message, 'dim'];
    case 'error': return [st.message, 'err'];
    default: return ['Getting ready to sync…', 'dim'];
  }
}

function accountParts(a) {
  const parts = [h('h2', {}, 'Your Artemis AV account')];
  if (a.notice) parts.push(h('div', { class: 'notice small' }, a.notice));
  if (a.signingIn) {
    parts.push(
      h('div', { class: 'dim' }, `Finish signing in on ${a.website}: your browser opened it. Check that it shows this code, then choose Allow.`),
      h('div', { class: 'signin-code' }, a.signingIn.code),
      h('div', { class: 'row' },
        h('button', { class: 'btn', onclick: () => invoke('open_external', { url: a.signingIn.link }).catch((e) => toast(errText(e), true)) }, 'Open the page again'),
        h('button', { class: 'btn', onclick: () => call('account_cancel_sign_in').catch(() => {}) }, 'Cancel')));
    return parts;
  }
  if (!a.signedIn) {
    parts.push(
      h('div', { class: 'dim' }, 'Sign in to keep your graphics, templates and teams in your account and use them on your other computers. Quiver works the same without an account.'),
      h('div', { class: 'row', style: { marginTop: '10px' } },
        h('button', { class: 'btn primary', onclick: accountSignIn }, 'Sign in…'),
        h('span', { class: 'faint small' }, `No account yet? You can make one on ${a.website} as you sign in.`)));
    return parts;
  }
  const choose = (patch) => call('account_set_sync', { choice: Object.assign({}, a.sync, patch) }).catch(() => {});
  parts.push(
    h('div', {}, 'Signed in as ', h('strong', {}, a.name || a.email), a.name ? h('span', { class: 'dim' }, ` (${a.email})`) : null),
    h('div', { class: 'row', style: { marginTop: '12px' } }, h('label', { class: 'check' }, sw(a.sync.on, (on) => choose({ on })), `Sync this ${HOST} with your account`)),
    h('div', { class: 'faint small sync-note' }, 'Changes on one computer show up on your others within half a minute. Outputs, the phone link, the reader and the game itself (score and clock) stay on each computer.'));
  if (a.sync.on) {
    parts.push(h('div', { class: 'sync-parts' },
      h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: a.sync.graphics, onchange: (e) => choose({ graphics: e.target.checked }) }), 'Graphics, templates and pictures'),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: a.sync.teams, onchange: (e) => choose({ teams: e.target.checked }) }), 'Teams, logos and the scorebug’s look')));
  }
  parts.push(h('div', { class: 'row', style: { marginTop: '12px' } },
    a.sync.on && h('button', { class: 'btn', onclick: () => call('account_sync_now').catch(() => {}) }, 'Sync now'),
    h('button', { class: 'btn', onclick: async () => { if (await ask(`Sign out of your Artemis AV account? This ${HOST} stops syncing. Everything on it stays here.`, { ok: 'Sign out' })) call('account_sign_out').catch(() => {}); } }, 'Sign out'),
    h('span', { id: 'syncStatus', class: 'small dim' })));
  return parts;
}

/** Fill in the account card: rebuilt when what it offers changes, its status line updated in place. */
function renderAccount() {
  const card = document.getElementById('accountCard');
  if (!card || !S || !S.account) return;
  const a = S.account;
  const sig = JSON.stringify([a.signedIn, a.name, a.email, a.signingIn, a.notice, a.sync, a.website]);
  if (sig !== accountSig) {
    accountSig = sig;
    card.replaceChildren(...accountParts(a).filter(Boolean));
  }
  const st = document.getElementById('syncStatus');
  if (st) {
    const [text, cls] = syncStatusText(a);
    if (st.textContent !== text) st.textContent = text;
    st.className = `small ${cls}`;
  }
}

// Live previews cost the outputs a little: stop them while the window is hidden.
document.addEventListener('visibilitychange', () => {
  for (const img of document.querySelectorAll('img[data-src]')) {
    if (document.hidden) {
      img.removeAttribute('src');
      img.dataset.src = '';
    }
  }
  if (!document.hidden) render();
});

// ---- start ---------------------------------------------------------------------------------

(async () => {
  await loadSources();
  await loadTemplates();
  await refresh();
  showTab('show');
  setInterval(refresh, 300);
  setInterval(() => { if (tab !== 'game' || !SRC || !SRC.phoneQr) loadSources(); }, 5000);
})();
