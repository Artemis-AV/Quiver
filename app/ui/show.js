'use strict';

// ---- Show: the rundown, buttons, preview and program --------------------------------------
//
// Uses the helpers in app.js (h, call, invoke, toast, S). The monitors draw
// templates with the same runtime the outputs capture (gfx/ogfx.js).

let TPL = null; // every template, by id
let SH = null; // the Show tab's elements
let SHOW_SIG = {}; // what each part was last drawn from
let gfxContext = {}; // the latest game numbers, for previews
let gfxEvents = null;
let editor = null; // the open graphic editor, if any

// The template picker's groups, in order. Scorebugs come last: there are a lot
// of them, and the scorebug is usually picked on the Game tab.
const CATEGORIES = [
  ['lower-third', 'Lower thirds'],
  ['fullscreen', 'Full screens'],
  ['ticker', 'Tickers'],
  ['bug', 'Corner bugs'],
  ['scorebug', 'Scorebugs'],
  ['other', 'Other'],
];

async function loadTemplates() {
  try {
    TPL = await invoke('graphics');
  } catch (e) {
    TPL = TPL || {};
  }
  await loadTemplateOrigins();
}

// ---- sorting templates by type of graphic and by style ------------------------------------
//
// The template picker and the designer's list of scenes both narrow what they
// list with a Type and a Style. The one that isn't picked is how the list is
// grouped: pick Lower thirds and they're grouped by style; pick Glass and its
// graphics are grouped by type.

let ORIGINS = {}; // where each template comes from: built-in, changed or custom

async function loadTemplateOrigins() {
  try {
    ORIGINS = (await invoke('template_origins')) || {};
  } catch (e) {
    ORIGINS = ORIGINS || {};
  }
  return ORIGINS;
}

const typeOf = (t, cats = CATEGORIES) => (cats.some(([c]) => c === t.category) ? t.category : 'other');

/** A template's style: the look it's part of (Slate, Glass...), Custom for one you made, or Standard. */
function styleOf(t) {
  if (t.look && t.look !== 'bold') return String(t.look);
  return ORIGINS[t.id] === 'custom' ? 'custom' : 'standard';
}

const styleName = (s) => ({ standard: 'Standard', custom: 'Custom' })[s] || s.charAt(0).toUpperCase() + s.slice(1);
const typeName = (c, cats = CATEGORIES) => (cats.find(([k]) => k === c) || [c, c])[1];

/** Is a template one of this type and style ('' is any)? Custom takes in every one you made, in any look. */
function inFilter(t, f, cats = CATEGORIES) {
  if (f.type && typeOf(t, cats) !== f.type) return false;
  if (!f.style) return true;
  return f.style === 'custom' ? ORIGINS[t.id] === 'custom' : styleOf(t) === f.style;
}

/** The styles among these templates, in order: Standard, the looks A to Z, then Custom. */
function stylesOf(list) {
  const looks = [...new Set(list.map(styleOf))].filter((s) => s !== 'standard' && s !== 'custom').sort();
  return ['standard', ...looks, ...(list.some((t) => ORIGINS[t.id] === 'custom') ? ['custom'] : [])];
}

/**
 * The templates that pass the filter, in titled groups: by style once a type
 * is picked, otherwise by type (cats gives the types and their order).
 */
function sortTemplates(list, f, cats = CATEGORIES) {
  const shown = list.filter((t) => inFilter(t, f, cats));
  if (f.type && f.style) return shown.length ? [[`${styleName(f.style)}: ${typeName(f.type, cats).toLowerCase()}`, shown]] : [];
  if (f.type) return stylesOf(list).map((s) => [styleName(s), shown.filter((t) => styleOf(t) === s)]).filter(([, l]) => l.length);
  return cats.map(([c, label]) => [label, shown.filter((t) => typeOf(t, cats) === c)]).filter(([, l]) => l.length);
}

/** The choices for a filter: [value, label, how many there'd be] for Type and for Style, with All first. */
function filterChoices(list, f, cats = CATEGORIES) {
  const count = (g) => list.filter((t) => inFilter(t, g, cats)).length;
  const types = cats.filter(([c]) => list.some((t) => typeOf(t, cats) === c));
  return {
    type: [['', 'All', count({ type: '', style: f.style })], ...types.map(([c, label]) => [c, label, count({ type: c, style: f.style })])],
    style: [['', 'All', count({ type: f.type, style: '' })], ...stylesOf(list).map((s) => [s, styleName(s), count({ type: f.type, style: s })])],
  };
}

// Show actions go to the engine one at a time, in the order they were made,
// so a quick "3 Enter Enter" cues 3 before it's taken. Until they're all
// done, the cue they're moving to shows straight away.
let showQueue = Promise.resolve();
let pendingActs = 0;
let cueOverride = null;

const showState = () => {
  const st = (S && S.show) || { rundown: [], buttons: [], live: {}, layers: [], channels: [], cue: '' };
  return cueOverride === null ? st : Object.assign({}, st, { cue: cueOverride });
};
const tplName = (id) => (TPL && TPL[id] && TPL[id].name) || id;
const layerName = (id) => (showState().layers.find((l) => l.id === id) || {}).name || id;
const layerIds = () => showState().layers.map((l) => l.id);
/** Run a show action; `cue` is where it leaves the cue, when it moves it. */
function showAct(action, cue) {
  followTake(action);
  if (cue !== undefined) cueOverride = cue;
  pendingActs++;
  showQueue = showQueue
    .then(() => invoke('show', { action }))
    .catch((e) => toast(errText(e), true))
    .then(() => {
      if (--pendingActs > 0) return;
      return refresh().then(() => {
        if (pendingActs === 0) cueOverride = null;
        render();
      });
    });
  if (SH) updateShow();
  return showQueue;
}

/** Where the cue goes after taking `id` (down the rundown when it was cued). */
function cueAfterTake(id) {
  const st = showState();
  const i = st.rundown.findIndex((g) => g.id === id);
  if (id !== st.cue || i < 0 || i + 1 >= st.rundown.length) return st.cue;
  return st.rundown[i + 1].id;
}

/** The rundown graphic `by` places from the cue (from the top when the cue isn't in it). */
function cueStep(by) {
  const st = showState();
  if (!st.rundown.length) return st.cue;
  const i = st.rundown.findIndex((g) => g.id === st.cue);
  const j = i < 0 ? (by < 0 ? st.rundown.length - 1 : 0) : Math.max(0, Math.min(st.rundown.length - 1, i + by));
  return st.rundown[j].id;
}
const newId = () => Array.from(crypto.getRandomValues(new Uint8Array(6)), (b) => b.toString(16).padStart(2, '0')).join('');

function mediaUrl(name) {
  if (WEB) return `/app/media/${encodeURIComponent(name)}`;
  const g = S && S.graphics;
  return g ? `${g.base}/media/${encodeURIComponent(name)}?t=${g.token}` : name;
}

/** What a rundown row or button says. */
function itemLabel(g) {
  if (g.name) return g.name;
  const t = TPL && TPL[g.template];
  const texts = ((t && t.fields) || []).filter((f) => f.type === 'text' || f.type === undefined);
  // A name says the most; then a label or title; then any text.
  const rank = (f) => ['name', 'label', 'title', 'text'].indexOf(f.id) + 1 || 9;
  for (const f of texts.sort((a, b) => rank(a) - rank(b))) {
    const v = g.fields[f.id] ?? f.default ?? '';
    if (v && !String(v).includes('{')) return v;
  }
  return tplName(g.template);
}

// ---- rosters: graphics linked to a player, or to a team's starters --------------------------
// (studio_core::roster does the same on the engine's side, and has the last word.)

/** A team's roster as last read, when it has players. */
function rosterOf(side) {
  const r = S && S.rosters && S.rosters[side];
  return r && r.players && r.players.length ? r : null;
}

/** What a graphic's `roster` field links it to: a player, or a team's starters. */
function parseLink(s) {
  const m = /^(home|away):(.*)$/.exec(String(s || '').trim());
  if (!m) return null;
  if (m[2] === 'starters') return { side: m[1], starters: true };
  const i = m[2].indexOf(':');
  const number = (i < 0 ? m[2] : m[2].slice(0, i)).trim();
  const name = (i < 0 ? '' : m[2].slice(i + 1)).trim();
  return number || name ? { side: m[1], number, name } : null;
}

const playerLink = (side, p) => `${side}:${p.number}:${p.name}`;
const playerLabel = (p) => `${p.number ? `${p.number} · ` : ''}${p.name}`;

/** The player a link names: the same number and name, then the name, then a number only one player wears. */
function findPlayer(r, number, name) {
  const same = (a, b) => String(a).trim().toLowerCase() === String(b).trim().toLowerCase();
  const ps = r.players;
  const both = ps.find((p) => same(p.number, number) && same(p.name, name));
  if (both) return both;
  const byName = name.trim() && ps.find((p) => same(p.name, name));
  if (byName) return byName;
  const wearing = number.trim() ? ps.filter((p) => same(p.number, number)) : [];
  return wearing.length === 1 ? wearing[0] : null;
}

/** The starting lineup's lines from a roster: "number, name, position" ("PG, SG" reads as "PG/SG"). */
function lineupOf(r) {
  const pos = (p) => String(p.values.position || '').split(',').map((s) => s.trim()).filter(Boolean).join('/');
  return r.players.filter((p) => p.starter).slice(0, 12)
    .map((p) => [p.number, p.name.replace(/,/g, '')].concat(pos(p) ? [pos(p)] : []).join(', '))
    .join('\n');
}

/** The fields of a template a roster can fill: its team, and the fields that hold text (never a picture or a color). */
const rosterIds = (t) => (t.fields || []).filter((f) => ['team', 'text', 'textarea', 'number'].includes(f.type || 'text')).map((f) => f.id);

/** Which of a template's fields a graphic's roster link fills in (so they're not typed). */
function rosterFilled(t, g) {
  const link = parseLink(g.fields && g.fields.roster);
  const ids = rosterIds(t);
  if (!link) return new Set();
  const r = rosterOf(link.side);
  if (link.starters) return new Set(['team', 'players'].filter((k) => ids.includes(k)));
  if (!r || !findPlayer(r, link.number, link.name)) return new Set();
  return new Set(['team', ...r.keys].filter((k) => k !== 'roster' && k !== 'starter' && ids.includes(k)));
}

/** Fill a linked graphic's fields from the roster, the way the engine will. */
function fillFromRoster(g, t) {
  const link = parseLink(g.fields.roster);
  const r = link && rosterOf(link.side);
  if (!r) return;
  const ids = rosterIds(t);
  if (ids.includes('team')) g.fields.team = link.side;
  if (link.starters) {
    if (ids.includes('players')) g.fields.players = lineupOf(r);
    return;
  }
  const p = findPlayer(r, link.number, link.name);
  if (!p) return;
  g.fields.roster = playerLink(link.side, p);
  for (const k of r.keys) {
    if (k !== 'roster' && k !== 'team' && k !== 'starter' && ids.includes(k)) g.fields[k] = p.values[k] || '';
  }
}

/** A team's name, for the roster pickers. */
const teamName = (side) => (S.scoreboard.config.teams[side] || {}).name || (side === 'home' ? 'Home' : 'Away');

/** The rundown row's player picker, for a graphic linked to a player: picking one saves the graphic and cues it. */
function rowPlayerPick(g) {
  const link = parseLink(g.fields && g.fields.roster);
  const t = TPL[g.template];
  const r = link && !link.starters && rosterOf(link.side);
  if (!r || !t) return null;
  const cur = findPlayer(r, link.number, link.name);
  const stop = (e) => e.stopPropagation();
  return h('select', {
    class: 'rplayer', title: `${teamName(link.side)} roster: pick a player to put them in this graphic and cue it`,
    onclick: stop, ondblclick: stop, onmousedown: stop,
    onchange: (e) => {
      const p = r.players[Number(e.target.value)];
      e.target.blur(); // Space and Enter go back to running the show
      if (!p) return;
      const item = structuredClone(g);
      item.fields.roster = playerLink(link.side, p);
      fillFromRoster(item, t);
      showAct({ type: 'save', item, list: listOf(g) });
      showAct({ type: 'cue', item: g.id }, g.id);
    },
  },
  cur ? null : h('option', { value: '', selected: true }, `${link.number ? `${link.number} · ` : ''}${link.name} (not on the roster)`),
  r.players.map((p, i) => h('option', { value: String(i), selected: p === cur }, playerLabel(p))));
}

const allItems = () => [showState().scorebug, ...showState().rundown, ...showState().buttons].filter(Boolean);
const findItem = (id) => allItems().find((g) => g.id === id);

/** Where a graphic is on air, as { channel, layer }, if it is. */
function liveOn(id) {
  for (const [c, layers] of Object.entries(showState().live || {})) {
    for (const [layer, l] of Object.entries(layers || {})) if (l.id === id) return { channel: Number(c), layer };
  }
  return undefined;
}

// ---- channels: CG 1, CG 2... --------------------------------------------------------------
//
// Each channel has its own set of layers, like XPression's framebuffers:
// outputs choose which channel they show, and each graphic goes to one. While
// only CG 1 is in use, the Show tab looks as it did before channels.

let pgmChannel = 1; // the channel the Program monitor shows

const channelList = () => (showState().channels && showState().channels.length ? showState().channels : [{ id: 1, name: 'CG 1' }]);
const chanName = (c) => (channelList().find((x) => x.id === Number(c)) || { name: `CG ${c}` }).name;
const chanOf = (g) => Number((g && g.channel) || 1);
const liveOnChannel = (c) => ((showState().live || {})[c]) || {};

/** The names of the outputs that show a channel. */
function outputsOn(c) {
  const feeds = (S && S.settings && S.settings.feeds) || [];
  return feeds.filter((f) => (f.layers || []).some((l) => l.kind !== 'web' && Number(l.channel || 1) === Number(c))).map((f) => f.name);
}

/** A channel and where it goes: "CG 2 · Videoboard", or that nothing shows it yet. */
function chanLabel(c) {
  const outs = outputsOn(c);
  return `${chanName(c)} · ${outs.length ? outs.join(', ') : 'no output shows it yet'}`;
}

/** The channels in use: CG 1, and any an output shows, a graphic goes to or something's on air on. */
function channelsInUse() {
  const used = new Set([1]);
  for (const f of (S && S.settings && S.settings.feeds) || []) for (const l of f.layers || []) if (l.kind !== 'web') used.add(Number(l.channel || 1));
  for (const g of allItems()) used.add(chanOf(g));
  for (const c of Object.keys(showState().live || {})) if (Object.keys(liveOnChannel(c)).length) used.add(Number(c));
  return [...used].filter((c) => channelList().some((x) => x.id === c)).sort((a, b) => a - b);
}
const multiChannel = () => channelsInUse().length > 1;

/** A small tag naming a graphic's channel. */
function chanTag(c) {
  const outs = outputsOn(c);
  return h('span', { class: `chan c${c}`, title: `${chanName(c)}: ${outs.length ? `on ${outs.join(', ')}` : 'no output shows it yet (Outputs tab)'}` }, chanName(c));
}

/** Show a channel on the Program monitor. */
function viewChannel(c) {
  c = Number(c) || 1;
  if (c === pgmChannel) return;
  pgmChannel = c;
  if (!SH) return;
  SH.pgm.setChannel(c);
  renderPgmHead();
  renderStrip();
}

/** Taking a graphic shows its channel on the Program monitor, so you see what you just did. */
function followTake(action) {
  if (!['take', 'next', 'toggle'].includes(action.type)) return;
  const st = showState();
  const ref = action.type === 'next' || !action.item ? st.cue : String(action.item);
  const g = findItem(ref) || allItems().find((x) => String(x.take) === ref.replace(/^#/, ''));
  if (!g || (action.type === 'toggle' && liveOn(g.id))) return;
  viewChannel(chanOf(g));
}

// ---- the tab ----------------------------------------------------------------------------

function buildShow() {
  const page = document.getElementById('tab-show');
  const pvwBox = h('div', { class: 'monitor' });
  const pgmBox = h('div', { class: 'monitor' });
  const pvwLabel = h('div', { class: 'mon-label' });
  const pgmHead = h('div', { class: 'mon-head' });
  const take = h('button', { class: 'btn take', title: 'Take the cued graphic and move down (Space or +). Enter takes it and stays on it.', onclick: () => showAct({ type: 'next' }, cueAfterTake(showState().cue)) }, 'Take');
  const recallBox = h('div', { class: 'recall', title: 'Fast Recall: type a Take ID, then Enter' });
  const keysBtn = h('button', { class: 'btn', title: 'Keyboard shortcuts (?)', onclick: () => toggleKeys() }, '⌨ Keys');
  const keysPanel = h('div', { class: 'keys-panel', hidden: true });
  const strip = h('div', { class: 'onair-strip' });
  const rundown = h('div', { class: 'rundown' });
  const buttons = h('div', { class: 'gbuttons' });
  page.replaceChildren(
    h('div', { class: 'show' },
      h('div', { class: 'monitors' },
        h('div', { class: 'mon' }, h('div', { class: 'mon-head' }, h('span', { class: 'mon-tag pvw' }, 'Preview'), pvwLabel), pvwBox),
        h('div', { class: 'mon' }, pgmHead, pgmBox)),
      // The keys float over the lists, so the rundown stays where it is.
      h('div', { class: 'show-bar' }, take,
        h('button', { class: 'btn', title: 'Take every graphic off air, on every channel (Shift −)', onclick: () => showAct({ type: 'clear-all' }) }, 'Clear all'),
        recallBox, keysBtn,
        strip,
        keysPanel),
      h('div', { class: 'show-lists' },
        h('div', { class: 'card' },
          h('div', { class: 'row', style: { marginBottom: '8px' } }, h('h2', { style: { margin: 0 } }, 'Rundown'), h('span', { class: 'faint small' }, 'Take puts the highlighted one on air, then moves down.'), h('span', { class: 'grow' }),
            h('button', { class: 'btn', onclick: () => openEditor(null, 'rundown') }, '+ Add')),
          rundown),
        h('div', { class: 'card' },
          h('div', { class: 'row', style: { marginBottom: '8px' } }, h('h2', { style: { margin: 0 } }, 'Buttons'), h('span', { class: 'faint small' }, 'On and off with a click.'), h('span', { class: 'grow' }),
            h('button', { class: 'btn', onclick: () => openEditor(null, 'buttons') }, '+ Add')),
          buttons))));
  const pgm = new OGFX.Stage(pgmBox, { media: mediaUrl, channel: pgmChannel });
  const pvw = new OGFX.Stage(pvwBox, { media: mediaUrl });
  SH = { pvwBox, pgmBox, pvwLabel, pgmHead, take, recallBox, keysPanel, strip, rundown, buttons, pgm, pvw };
  SHOW_SIG = {};
  renderRecall();
  renderKeys();
  if (gfxEvents) {
    gfxEvents.close();
    gfxEvents = null;
  }
}

/** Follow the graphics for the program monitor (and the game's numbers). */
function followGraphics() {
  const g = S && S.graphics;
  if (!g || !SH) return;
  // The graphics server is this computer's alone: web control passes its events on.
  const url = WEB ? '/app/gfx/events' : `${g.base}/gfx/events?t=${g.token}`;
  if (gfxEvents && gfxEvents.url === url && gfxEvents.readyState !== 2) return;
  if (gfxEvents) gfxEvents.close();
  gfxEvents = OGFX.connect(url, SH.pgm, (msg) => {
    if (msg.context) {
      gfxContext = msg.context;
      if (SH) SH.pvw.setContext(gfxContext);
      if (editor) editor.preview.setContext(gfxContext);
      if (D && D.tpl) updateDesign();
    }
    if (msg.templates) {
      TPL = Object.assign({}, msg.templates);
      SHOW_SIG = {};
      updateShow();
      if (typeof renderScenes === 'function' && D) renderScenes();
      // A scene saved in the designer may be a new one of yours (Custom).
      loadTemplateOrigins().then(() => { if (typeof renderScenes === 'function' && D) renderScenes(); });
    }
  });
}

function updateShow() {
  if (!SH || !TPL) return;
  followGraphics();
  const st = showState();
  const sig = (k, v) => {
    const s = JSON.stringify(v);
    if (SHOW_SIG[k] === s) return false;
    SHOW_SIG[k] = s;
    return true;
  };
  // Which channels are in use, and where they go, change how most of the tab looks.
  const chans = channelsInUse().map((c) => [c, outputsOn(c)]);
  if (!chans.some(([c]) => c === pgmChannel)) viewChannel(1);
  if (sig('preview', [st.cue, findItem(st.cue), chans])) renderPreview();
  const rosters = ['home', 'away'].map((s) => { const r = rosterOf(s); return r && [r.file, r.sheet, r.players.map(playerLabel)]; });
  if (sig('rundown', [st.rundown, st.cue, st.live, chans, rosters])) renderRundown();
  if (sig('buttons', [st.scorebug, st.buttons, st.live, st.cue, chans])) renderButtons();
  if (sig('strip', [st.live, st.layers, chans, pgmChannel])) renderStrip();
  if (sig('pgm', [st.live, chans, pgmChannel])) renderPgmHead();
  SH.take.disabled = !st.cue;
}

function renderPreview() {
  const st = showState();
  const g = findItem(st.cue);
  SH.pvw.templates = TPL;
  SH.pvw.context = gfxContext;
  SH.pvwLabel.replaceChildren(...(g
    ? [h('span', { class: 'small' }, 'Next: ', h('b', { class: 'take-id' }, String(g.take || '')), ` ${itemLabel(g)}`), multiChannel() && chanTag(chanOf(g))]
    : [h('span', { class: 'faint small' }, 'The rundown is empty')]).filter(Boolean));
  SH.pvw.setProgram({ layers: layerIds(), live: g ? { [g.layer]: Object.assign({}, g, { serial: `${g.id}:${g.template}:${g.layer}` }) } : {} }, { instant: true });
}

function renderRundown() {
  const st = showState();
  const multi = multiChannel();
  let cueRow = null;
  const rows = st.rundown.map((g, i) => {
    const on = liveOn(g.id);
    const row = h('div', {
      class: `rrow${g.id === st.cue ? ' cue' : ''}${on ? ' live' : ''}`,
      onclick: () => showAct({ type: 'cue', item: g.id }, g.id),
      ondblclick: () => showAct({ type: 'take', item: g.id }, cueAfterTake(g.id)),
      title: 'Click to put it next; double-click to take it now',
    },
    h('span', { class: 'rnum take-id', title: `Take ID ${g.take}: type it and press Enter to recall it` }, String(g.take || i + 1)),
    h('span', { class: 'rname' }, itemLabel(g), h('span', { class: 'faint small' }, ` ${tplName(g.template)}`), rowPlayerPick(g)),
    h('span', { class: 'rwhere' }, multi && chanTag(chanOf(g)), on ? h('span', { class: 'badge live' }, 'ON AIR') : h('span', { class: 'faint small' }, layerName(g.layer))),
    h('span', { class: 'ractions' },
      h('button', { class: 'btn icon', title: 'Up', disabled: i === 0, onclick: (e) => { e.stopPropagation(); showAct({ type: 'move', item: g.id, to: i - 1 }); } }, '↑'),
      h('button', { class: 'btn icon', title: 'Down', disabled: i === st.rundown.length - 1, onclick: (e) => { e.stopPropagation(); showAct({ type: 'move', item: g.id, to: i + 1 }); } }, '↓'),
      h('button', { class: 'btn icon', title: 'Edit', onclick: (e) => { e.stopPropagation(); openEditor(g, 'rundown'); } }, '✎'),
      on
        ? h('button', { class: 'btn', onclick: (e) => { e.stopPropagation(); showAct({ type: 'off', item: g.id }); } }, 'Clear')
        : h('button', { class: 'btn', onclick: (e) => { e.stopPropagation(); showAct({ type: 'take', item: g.id }, cueAfterTake(g.id)); } }, 'Take')));
    if (g.id === st.cue) cueRow = row;
    return row;
  });
  SH.rundown.replaceChildren(...(rows.length ? rows : [h('div', { class: 'empty-list' }, 'Add lower thirds, score cards and anything else you’ll take during the game, in order.')]));
  // Keep the cued graphic in sight (Fast Recall can jump anywhere in a long rundown).
  if (cueRow && cueRow.scrollIntoView) cueRow.scrollIntoView({ block: 'nearest' });
}

function renderButtons() {
  const st = showState();
  const multi = multiChannel();
  const button = (g, editable) => {
    const on = !!liveOn(g.id);
    return h('div', { class: `gbutton${on ? ' on' : ''}${g.id === st.cue ? ' cue' : ''}` },
      h('button', { class: 'gmain', onclick: () => showAct({ type: 'toggle', item: g.id }), title: on ? 'On air: click to take it off' : 'Click to put it on air' },
        h('span', { class: 'gtop' }, h('span', { class: 'gtake take-id', title: `Take ID ${g.take}` }, String(g.take || '')), multi && chanTag(chanOf(g))),
        h('span', { class: 'glabel' }, itemLabel(g)),
        h('span', { class: 'gsub' }, on ? 'On air' : tplName(g.template))),
      editable
        ? h('button', { class: 'gedit', title: 'Edit', onclick: () => openEditor(g, 'buttons') }, '✎')
        : h('button', { class: 'gedit', title: 'Its look and position are on the Game tab', onclick: () => showTab('game') }, '⚙'));
  };
  SH.buttons.replaceChildren(button(st.scorebug, false), ...st.buttons.map((g) => button(g, true)));
}

/** The lights for what's on air: each layer, and with more than one channel in use, a row for each channel. */
function renderStrip() {
  const st = showState();
  const used = channelsInUse();
  const multi = used.length > 1;
  const on = multi ? (c) => ` on ${chanName(c)}` : () => '';
  const chips = (c) => st.layers.map((l) => {
    const live = liveOnChannel(c)[l.id];
    const g = live && findItem(live.id);
    return h('span', { class: `lchip${live ? ' on' : ''}`, title: live ? `${l.name}${on(c)}: ${g ? itemLabel(g) : tplName(live.template)}` : `${l.name}${on(c)}: nothing on air` },
      h('span', { class: `dot ${live ? 'live' : ''}` }),
      h('span', {}, l.name),
      live && h('button', { class: 'x', title: `Clear the ${l.name.toLowerCase()}${on(c)}`, onclick: () => showAct({ type: 'clear', layer: l.id, channel: c }) }, '×'));
  });
  SH.strip.classList.toggle('multi', multi);
  if (!multi) return SH.strip.replaceChildren(...chips(1));
  SH.strip.replaceChildren(...used.map((c) => {
    const any = Object.keys(liveOnChannel(c)).length > 0;
    return h('div', { class: 'lrow' },
      h('span', { class: `lchan c${c}${c === pgmChannel ? ' sel' : ''}${any ? ' on' : ''}` },
        h('button', { class: 'lchan-name', title: `Show ${chanName(c)} on Program`, onclick: () => viewChannel(c) }, chanName(c)),
        any && h('button', { class: 'x', title: `Take everything on ${chanName(c)} off air`, onclick: () => showAct({ type: 'clear-all', channel: c }) }, '×')),
      ...chips(c));
  }));
}

/** The Program monitor's heading: with more than one channel in use, which one it shows, and where that goes. */
function renderPgmHead() {
  const used = channelsInUse();
  const tag = h('span', { class: 'mon-tag pgm' }, 'Program');
  if (used.length < 2) return SH.pgmHead.replaceChildren(tag, h('span', { class: 'faint small' }, 'What the outputs show'));
  const outs = outputsOn(pgmChannel);
  SH.pgmHead.replaceChildren(tag,
    h('div', { class: 'seg chan-tabs' }, used.map((c) => h('button', {
      class: `c${c}${c === pgmChannel ? ' on' : ''}`, title: chanLabel(c), onclick: () => viewChannel(c),
    }, Object.keys(liveOnChannel(c)).length ? h('span', { class: 'dot live' }) : null, chanName(c)))),
    h('span', { class: 'faint small mon-outs', title: outs.join(', ') }, outs.length ? `${outs.length > 1 ? 'Outputs' : 'Output'}: ${outs.join(', ')}` : `No output shows ${chanName(pgmChannel)} yet`));
}

// ---- the keyboard, XPression style ----------------------------------------------------------
//
// The whole show runs from the keyboard (a number pad helps). Every graphic
// has a Take ID; typing one and pressing Enter cues it (Fast Recall).

const KEYS = [
  ['0–9, then Enter', 'Fast Recall: cue the graphic with that Take ID'],
  ['Enter', 'Take the cued graphic, and stay on it'],
  ['+  or  Space', 'Take the cued graphic and move down the rundown'],
  ['−', 'Take the cued graphic off air'],
  ['Shift −', 'Take everything off air (on every channel)'],
  ['↑  ↓', 'Move the cue up and down the rundown'],
  ['Home  End', 'Cue the first or last graphic'],
  ['E', 'Edit the cued graphic'],
  ['Backspace  Esc', 'Fix or forget the Take ID you’re typing'],
  ['?', 'Show or hide these keys'],
];

let recall = ''; // the Take ID being typed
let recallMiss = ''; // a Take ID that matched nothing
let recallTimer = null;

function setRecall(v, miss = '') {
  recall = v;
  recallMiss = miss;
  clearTimeout(recallTimer);
  // A forgotten number mustn't turn a later Enter into a recall.
  if (recall || recallMiss) recallTimer = setTimeout(() => setRecall(''), recall ? 6000 : 2500);
  renderRecall();
}

function renderRecall() {
  if (!SH) return;
  const box = SH.recallBox;
  box.classList.toggle('typing', !!recall);
  box.classList.toggle('miss', !!recallMiss);
  if (recall) box.replaceChildren(h('span', { class: 'recall-label' }, 'Take ID'), h('b', {}, recall), h('span', { class: 'caret' }), h('span', { class: 'faint small' }, 'Enter'));
  else if (recallMiss) box.replaceChildren(h('span', {}, `No Take ID ${recallMiss}`));
  else box.replaceChildren(h('span', { class: 'faint' }, 'Type a Take ID'));
}

function renderKeys() {
  if (!SH) return;
  SH.keysPanel.replaceChildren(
    h('div', { class: 'row', style: { marginBottom: '6px' } }, h('h2', { style: { margin: 0 } }, 'Keyboard'), h('span', { class: 'faint small' }, 'On the Show tab, when you’re not typing in a box.'), h('span', { class: 'grow' }),
      h('button', { class: 'btn icon', title: 'Close', onclick: () => toggleKeys(false) }, '×')),
    h('div', { class: 'keys-grid' }, KEYS.map(([k, what]) => [h('kbd', {}, k), h('span', {}, what)])));
}

function toggleKeys(open) {
  if (!SH) return;
  SH.keysPanel.hidden = open === undefined ? !SH.keysPanel.hidden : !open;
}

/** Cue the graphic with a Take ID, if there is one. */
function fastRecall(n) {
  const g = allItems().find((x) => String(x.take) === String(Number(n)));
  if (!g) return setRecall('', String(Number(n)));
  setRecall('');
  showAct({ type: 'cue', item: g.id }, g.id);
}

function cueAt(index) {
  const list = showState().rundown;
  if (!list.length) return;
  const g = list[index < 0 ? list.length - 1 : Math.min(index, list.length - 1)];
  showAct({ type: 'cue', item: g.id }, g.id);
}

const listOf = (g) => (showState().buttons.some((x) => x.id === g.id) ? 'buttons' : 'rundown');

document.addEventListener('keydown', (e) => {
  if (tab !== 'show' || editor) return;
  const t = e.target;
  if (t && t.closest && t.closest('input, textarea, select, [contenteditable]')) return;
  if (e.metaKey || e.ctrlKey || e.altKey) return; // the app's own shortcuts
  const k = e.key;
  const cue = showState().cue;
  let handled = true;
  if (/^[0-9]$/.test(k)) {
    if (recall.length < 5) setRecall(recall + k);
  } else if (k === 'Backspace' || k === 'Delete') {
    setRecall(recall.slice(0, -1));
  } else if (k === 'Escape') {
    if (recall || recallMiss) setRecall('');
    else toggleKeys(false);
  } else if (k === 'Enter') {
    if (e.repeat) {
      // Holding Enter mustn't retake.
    } else if (recall) fastRecall(recall);
    else if (cue) showAct({ type: 'take', item: cue, stay: true });
  } else if (k === '+' || k === '=' || k === ' ') {
    if (!e.repeat && cue) showAct({ type: 'take', item: cue }, cueAfterTake(cue));
  } else if (k === '-' || k === '_' || e.code === 'NumpadSubtract') {
    if (!e.repeat) showAct(e.shiftKey || k === '_' ? { type: 'clear-all' } : { type: 'off', item: cue });
  } else if (k === 'ArrowDown' || k === 'ArrowUp') {
    const to = cueStep(k === 'ArrowDown' ? 1 : -1);
    if (to) showAct({ type: 'cue', item: to }, to);
  }
  else if (k === 'Home') cueAt(0);
  else if (k === 'End') cueAt(-1);
  else if (k === 'e' || k === 'E') {
    const g = findItem(cue);
    if (g && g.id === 'scorebug') showTab('game');
    else if (g) openEditor(g, listOf(g));
  } else if (k === '?') toggleKeys();
  else handled = false;
  if (handled) e.preventDefault();
});

// Clicked buttons don't keep the keyboard: Enter and Space always run the show.
document.addEventListener('click', (e) => {
  if (tab !== 'show' || editor) return;
  const b = e.target && e.target.closest && e.target.closest('#tab-show button');
  if (b) b.blur();
});

// ---- the graphic editor -------------------------------------------------------------------

function defaultsFor(t) {
  const fields = {};
  for (const f of t.fields || []) {
    const d = f.default ?? '';
    if (d && !String(d).includes('{')) fields[f.id] = String(d);
  }
  return fields;
}

function openEditor(item, list) {
  closeEditor();
  const isNew = !item;
  // A new graphic goes to the channel on the Program monitor (CG 1 until there's more than one).
  const g = item ? structuredClone(item) : { id: newId(), name: '', template: '', channel: pgmChannel, layer: 'lower-third', fields: {}, hold: 0, x: 0, y: 0, scale: 100 };
  const overlay = h('div', { class: 'modal', onclick: (e) => { if (e.target === overlay) closeEditor(); } });
  const box = h('div', { class: 'modal-box editor' });
  overlay.append(box);
  document.body.append(overlay);
  const previewBox = h('div', { class: 'monitor' });
  const preview = new OGFX.Stage(previewBox, { media: mediaUrl, context: gfxContext });
  editor = { g, list, isNew, overlay, box, preview, previewBox, picking: isNew, thumbs: [] };
  renderEditor();
  // Straight into the first box, so editing works from the keyboard too.
  const first = !isNew && (box.querySelector('.tfield input[type=text], .tfield textarea') || box.querySelector('.form input[type=text]'));
  if (first) first.focus();
}

function dropThumbs() {
  for (const t of editor.thumbs) t.destroy();
  editor.thumbs = [];
}

function closeEditor() {
  if (!editor) return;
  dropThumbs();
  editor.preview.destroy();
  editor.overlay.remove();
  editor = null;
}

function renderEditorPreview() {
  const { g, preview } = editor;
  preview.templates = TPL;
  preview.context = gfxContext;
  if (!g.template) return preview.setProgram({ layers: layerIds(), live: {} }, { instant: true });
  preview.setProgram({ layers: layerIds(), live: { [g.layer]: Object.assign({}, g, { serial: `${g.template}:${g.layer}` }) } }, { instant: true });
}

function renderEditor() {
  const ed = editor;
  const { g } = ed;
  dropThumbs();
  // While picking, the box keeps one height, so the filters don't move as the list grows and shrinks.
  ed.box.classList.toggle('picking', !!ed.picking);
  if (ed.picking) return renderPicker();
  const t = TPL[g.template];
  const live = !ed.isNew && liveOn(g.id);
  // Saving a graphic that's on air changes it there in place (no new take,
  // and the cue stays put), so it only needs the one button.
  const save = async (andTake) => {
    try {
      await invoke('show', { action: { type: 'save', item: g, list: ed.list } });
      if (andTake && !live) {
        await invoke('show', { action: { type: 'take', item: g.id } });
        viewChannel(chanOf(g));
      }
      closeEditor();
      refresh();
    } catch (e) {
      toast(errText(e), true);
    }
  };
  ed.save = save;
  // Left empty, the name is the graphic's own text, as it's typed.
  const autoName = () => itemLabel(Object.assign({}, g, { name: '' }));
  const nameBox = h('input', { type: 'text', value: g.name, placeholder: autoName(), oninput: (e) => { g.name = e.target.value; } });
  const changed = () => {
    renderEditorPreview();
    nameBox.placeholder = autoName();
  };
  const form = h('div', { class: 'form' },
    // Not just “Name”: a template can have a Name field of its own.
    h('div', { class: 'field' }, h('label', {}, ed.list === 'buttons' ? 'Name on the button' : 'Name in the rundown'), nameBox),
    h('div', { class: 'field' }, h('label', {}, 'Take ID'),
      h('span', { class: 'row' },
        h('input', { type: 'number', min: 1, max: 99999, value: g.take || '', placeholder: 'Auto', title: 'Leave it empty for the next free number', onchange: (e) => { g.take = Math.max(0, Math.min(99999, Math.round(Number(e.target.value) || 0))); } }),
        h('span', { class: 'faint small' }, 'Type it on the Show tab and press Enter to cue it'))),
    rosterField(t, g, changed),
    ...(t.fields || []).map((f) => fieldInput(f, g, changed, rosterFilled(t, g).has(f.id))),
    h('h3', {}, 'On air'),
    channelField(g),
    h('div', { class: 'field' }, h('label', {}, 'Layer'),
      h('select', { onchange: (e) => { g.layer = e.target.value; changed(); } }, showState().layers.map((l) => h('option', { value: l.id, selected: l.id === g.layer }, l.name)))),
    h('div', { class: 'field' }, h('label', {}, 'Clears itself after'),
      h('span', { class: 'row' }, h('input', { type: 'number', min: 0, max: 3600, value: g.hold || 0, onchange: (e) => { g.hold = Math.max(0, Number(e.target.value) || 0); } }), h('span', { class: 'faint small' }, 'seconds (0 stays on until you clear it)'))),
    h('div', { class: 'field' }, h('label', {}, 'Moved'),
      h('span', { class: 'row' },
        h('span', { class: 'faint small' }, 'across'), h('input', { type: 'number', value: g.x || 0, step: 10, onchange: (e) => { g.x = Number(e.target.value) || 0; changed(); } }),
        h('span', { class: 'faint small' }, 'down'), h('input', { type: 'number', value: g.y || 0, step: 10, onchange: (e) => { g.y = Number(e.target.value) || 0; changed(); } }),
        h('span', { class: 'faint small' }, 'px'))),
    h('div', { class: 'field' }, h('label', {}, 'Size'),
      h('span', { class: 'row' },
        h('input', { type: 'number', value: g.scale || 100, min: 10, max: 400, step: 5, onchange: (e) => { g.scale = Number(e.target.value) || 100; changed(); } }),
        h('span', { class: 'faint small' }, '%'))));
  ed.box.replaceChildren(
    h('div', { class: 'modal-head' },
      h('h2', { style: { margin: 0 } }, ed.isNew ? `New ${ed.list === 'buttons' ? 'button' : 'graphic'}: ${t.name}` : `Edit: ${itemLabel(g)}`),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn', title: 'Change how this template looks, in the designer', onclick: () => designTemplate(g.template) }, 'Edit design'),
      h('button', { class: 'btn', onclick: () => {
        // Straight to the templates of the same type, in any style.
        pickerFilter.type = typeOf(t);
        pickerFilter.style = '';
        ed.picking = true;
        renderEditor();
      } }, 'Change template')),
    h('div', { class: 'editor-body' },
      h('div', {}, ed.previewBox, h('div', { class: 'faint small', style: { marginTop: '6px' } }, t.description || '')),
      form),
    h('div', { class: 'modal-foot' },
      !ed.isNew && h('button', { class: 'btn danger', onclick: async () => {
        if (!(await ask(`Remove “${itemLabel(g)}”?`, { ok: 'Remove', danger: true }))) return;
        try {
          await invoke('show', { action: { type: 'remove', item: g.id } });
          closeEditor();
          refresh();
        } catch (e) {
          toast(errText(e), true);
        }
      } }, 'Remove'),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn', onclick: closeEditor }, 'Cancel'),
      !live && h('button', { class: 'btn', onclick: () => save(true) }, ed.isNew ? 'Add and take' : 'Save and take'),
      h('button', { class: 'btn primary', title: live ? 'It changes on air straight away' : undefined, onclick: () => save(false) }, ed.isNew ? 'Add' : live ? 'Save (changes it on air)' : 'Save')));
  renderEditorPreview();
}

/** The editor's Channel: which channel the graphic goes on air on, and which outputs show it. */
function channelField(g) {
  const help = h('div', { class: 'help' });
  const say = () => {
    const c = chanOf(g);
    help.textContent = outputsOn(c).length ? '' : `No output shows ${chanName(c)} yet: pick it for an output on the Outputs tab.`;
    help.hidden = !help.textContent;
  };
  say();
  return h('div', { class: 'field' }, h('label', {}, 'Channel'),
    h('div', {},
      h('select', { style: { width: '100%' }, title: 'Which outputs it goes to: the ones showing this channel', onchange: (e) => { g.channel = Number(e.target.value); say(); } },
        channelList().map((c) => h('option', { value: c.id, selected: c.id === chanOf(g) }, chanLabel(c.id)))),
      help));
}

// What the template picker was last narrowed to, for the next time it opens.
const pickerFilter = { type: '', style: '' };

function renderPicker() {
  const ed = editor;
  const list = Object.values(TPL);
  const f = pickerFilter;
  // Every card is made once; the filters only choose which ones are shown, and where.
  const cards = new Map();
  for (const t of list) {
    const thumb = h('div', { class: 'tpl-thumb' });
    cards.set(t.id, { t, thumb, card: h('button', { class: 'tpl-card', onclick: () => {
      const keep = ed.g.template === t.id;
      const before = TPL[ed.g.template];
      ed.g.template = t.id;
      ed.g.layer = t.layer || 'lower-third';
      if (!keep) {
        // What was typed carries over into the fields the new template shares.
        const typed = ed.g.fields || {};
        ed.g.fields = defaultsFor(t);
        for (const fd of t.fields || []) {
          const was = before && (before.fields || []).find((x) => x.id === fd.id);
          if (was && (was.type || 'text') === (fd.type || 'text') && typed[fd.id] !== undefined) ed.g.fields[fd.id] = typed[fd.id];
        }
      }
      ed.picking = false;
      renderEditor();
    } }, thumb, h('div', { class: 'tpl-name' }, t.name), h('div', { class: 'faint small' }, t.description || '')) });
  }
  const bar = h('div', { class: 'tpl-filter' });
  const body = h('div', { class: 'picker' });
  const pick = (key, v) => { f[key] = v; show(); body.scrollTop = 0; };
  const row = (key, label, choices) => h('div', { class: 'tpl-filter-row' },
    h('span', { class: 'tpl-filter-label' }, label),
    h('div', { class: 'seg' }, choices.map(([v, name, n]) => h('button', {
      class: v === f[key] ? 'on' : '', title: `${n} template${n === 1 ? '' : 's'}`, onclick: () => pick(key, v),
    }, name, h('span', { class: 'n' }, String(n))))));
  const show = () => {
    // A filter left over from last time can name a type or style that's gone.
    const choices = filterChoices(list, f);
    for (const key of ['type', 'style']) if (!choices[key].some(([v]) => v === f[key])) f[key] = '';
    const fresh = filterChoices(list, f);
    bar.replaceChildren(row('type', 'Type', fresh.type), row('style', 'Style', fresh.style));
    const groups = sortTemplates(list, f);
    body.replaceChildren(...(groups.length
      ? groups.map(([label, ts]) => h('div', {}, h('h3', {}, label), h('div', { class: 'tpl-grid' }, ts.map((t) => cards.get(t.id).card))))
      : [h('div', { class: 'tpl-none' }, h('span', {}, 'No templates are that type and style.'),
        h('button', { class: 'btn small', onclick: () => { f.type = ''; f.style = ''; show(); } }, 'Show them all'))]));
  };
  ed.box.replaceChildren(
    h('div', { class: 'modal-head' }, h('h2', { style: { margin: 0 } }, 'Pick a template'), h('span', { class: 'grow' }), h('button', { class: 'btn', onclick: closeEditor }, 'Cancel')),
    bar, body);
  show();
  // Each card shows its template as it looks once on, with its sample text.
  for (const { thumb, t } of cards.values()) ed.thumbs.push(OGFX.still(thumb, t, { fields: defaultsFor(t) }, gfxContext, { media: mediaUrl }));
}

/**
 * The editor's roster link: for a player graphic, which player it shows; for a
 * starting lineup, which team's starters. Linked fields fill in from the
 * team's roster spreadsheet (linked on the Game tab) and change when it does.
 */
function rosterField(t, g, changed) {
  const ids = (t.fields || []).map((f) => f.id);
  const forPlayer = ids.includes('number') && ids.includes('name');
  const forLineup = ids.includes('players');
  if (!forPlayer && !forLineup) return null;
  const link = parseLink(g.fields.roster);
  const sides = ['home', 'away'].filter((s) => rosterOf(s));
  const label = h('label', {}, forPlayer ? 'Player' : 'Players');
  if (!sides.length && !link) {
    return h('div', { class: 'field' }, label, h('div', { class: 'faint small' }, 'Link a team’s roster spreadsheet on the Game tab to fill this in from it.'));
  }
  const pick = (v) => {
    if (!v) delete g.fields.roster;
    else {
      g.fields.roster = v;
      fillFromRoster(g, t);
    }
    changed();
    renderEditor();
  };
  const help = h('div', { class: 'help' });
  let control;
  if (forPlayer) {
    const r = link && !link.starters && rosterOf(link.side);
    const cur = r && findPlayer(r, link.number, link.name);
    const missing = link && !link.starters && !cur;
    control = h('select', { style: { width: '100%' }, onchange: (e) => pick(e.target.value) },
      h('option', { value: '' }, 'Type it in'),
      missing && h('option', { value: g.fields.roster, selected: true }, `${link.number ? `${link.number} · ` : ''}${link.name} (not on the roster)`),
      sides.map((s) => {
        const ro = rosterOf(s);
        return h('optgroup', { label: `${teamName(s)}: ${ro.file}${ro.sheet ? `, ${ro.sheet}` : ''}` },
          ro.players.map((p) => h('option', { value: playerLink(s, p), selected: !!cur && link.side === s && p === cur }, playerLabel(p))));
      }));
    if (missing) help.textContent = rosterOf(link.side) ? 'This player isn’t on the roster now, so the graphic keeps what it last said.' : `${teamName(link.side)} has no roster linked, so the graphic keeps what it last said.`;
  } else {
    const r = link && link.starters && rosterOf(link.side);
    control = h('select', { style: { width: '100%' }, onchange: (e) => pick(e.target.value) },
      h('option', { value: '' }, 'Type them in'),
      link && link.starters && !r && h('option', { value: g.fields.roster, selected: true }, `${teamName(link.side)}’s starters (no roster linked)`),
      sides.map((s) => h('option', { value: `${s}:starters`, selected: !!link && link.starters && link.side === s }, `${teamName(s)}’s starters, from the roster`)));
    if (r && !r.players.some((p) => p.starter)) help.textContent = `No one is marked in a Starter column of ${r.file}${r.sheet ? ` (${r.sheet})` : ''}, so the lineup is empty. Mark the starters with an x.`;
    else if (r) help.textContent = 'The players marked in the Starter column, in the spreadsheet’s order.';
  }
  help.hidden = !help.textContent;
  return h('div', { class: 'field' }, label, h('div', {}, control, help));
}

/** A form control for one of a template's fields (`locked`: filled in from the roster). */
function fieldInput(f, g, changed, locked) {
  const value = () => g.fields[f.id] ?? '';
  const set = (v) => {
    if (v === '' || v === null || v === undefined) delete g.fields[f.id];
    else g.fields[f.id] = String(v);
    changed();
  };
  const bound = typeof f.default === 'string' && f.default.includes('{');
  let control;
  switch (f.type) {
    case 'textarea':
      control = h('textarea', { rows: 4, value: value(), placeholder: bound ? '' : f.default || '', oninput: (e) => set(e.target.value) });
      break;
    case 'number':
      control = h('input', { type: 'number', value: value(), placeholder: f.default || '', oninput: (e) => set(e.target.value) });
      break;
    case 'toggle':
      control = sw(OGFX.truthy(value() || f.default), (on) => set(on ? 'true' : 'false'));
      break;
    case 'select':
      control = h('select', { onchange: (e) => set(e.target.value) }, (f.options || []).map((o) => {
        const [v, label] = Array.isArray(o) ? o : [o, o];
        return h('option', { value: v, selected: (value() || f.default) === v }, label);
      }));
      break;
    case 'team':
      control = seg([['home', S.scoreboard.config.teams.home.name || 'Home'], ['away', S.scoreboard.config.teams.away.name || 'Away']], value() || f.default || 'home', (v) => {
        set(v);
        renderEditor();
      });
      break;
    case 'color': {
      const resolved = value() || OGFX.fill(f.default || '#ffffff', gfxContext) || '#ffffff';
      control = h('span', { class: 'row' },
        h('input', { type: 'color', value: /^#[0-9a-f]{6}$/i.test(resolved) ? resolved : '#ffffff', oninput: (e) => set(e.target.value) }),
        bound && (value()
          ? h('button', { class: 'btn', onclick: () => { set(''); renderEditor(); } }, 'Use the team color')
          : h('span', { class: 'faint small' }, 'The team color')));
      break;
    }
    case 'image':
    case 'images': {
      const many = f.type === 'images';
      const names = OGFX.toList(value() || (bound ? '' : f.default || ''));
      control = h('div', { class: 'pics' },
        names.map((n, i) => h('span', { class: 'pic', style: { backgroundImage: `url("${n.startsWith('/') ? n.slice(1) : mediaUrl(n)}")` } },
          h('button', { class: 'x', title: 'Remove', onclick: () => { names.splice(i, 1); set(names.join('\n')); renderEditor(); } }, '×'))),
        h('button', { class: 'btn', onclick: async () => {
          try {
            const picked = await invoke('pick_media', { multiple: many });
            if (!picked.length) return;
            set((many ? names.filter((n) => !n.startsWith('/')).concat(picked) : picked.slice(0, 1)).join('\n'));
            renderEditor();
          } catch (e) {
            toast(errText(e), true);
          }
        } }, many ? 'Add pictures…' : 'Choose…'));
      break;
    }
    default:
      control = h('input', { type: 'text', value: value(), placeholder: bound ? 'From the game' : '', oninput: (e) => set(e.target.value) });
  }
  if (locked) {
    // From the roster: shown, not typed (the spreadsheet changes it).
    const shown = f.type === 'team' ? teamName(value() || 'home') : value();
    control = f.type === 'textarea'
      ? h('textarea', { rows: 4, value: shown, disabled: true, title: 'From the roster: change it in the spreadsheet' })
      : h('input', { type: 'text', value: shown, disabled: true, title: 'From the roster: change it in the spreadsheet' });
  }
  return h('div', { class: `field tfield${locked ? ' from-roster' : ''}` }, h('label', {}, f.label || f.id), control);
}

/** Open a template in the designer. */
function designTemplate(id) {
  closeEditor();
  showTab('design');
  if (D && D.tplId !== id && TPL[id]) openScene(id);
}

document.addEventListener('keydown', (e) => {
  if (!editor) return;
  if (e.key === 'Escape') closeEditor();
  // ⌘ Return saves, from any box.
  else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && editor.save && !editor.picking) {
    e.preventDefault();
    editor.save(false);
  }
});
