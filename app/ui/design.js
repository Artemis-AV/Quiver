'use strict';

// ---- Design: the scene designer, XPression style -----------------------------------------------
//
// Templates (scenes) are drawn on the canvas by the same runtime the outputs
// capture, so what's on the canvas is what goes to air. On the left: the
// scenes, and the objects in the open one (front first). On the right: the
// object inspector, or the scene's own settings and published fields when
// nothing is selected. Uses the helpers in app.js and show.js (h, invoke,
// toast, TPL, gfxContext, mediaUrl).

let D = null; // the Design tab, once built

const DKEY = '__design';
const W = 1920;
const H = 1080;

const OBJECTS = {
  rect: { label: 'Rectangle', icon: '▭' },
  text: { label: 'Text', icon: 'T' },
  image: { label: 'Image', icon: '▨' },
  shape: { label: 'Shape', icon: '◆' },
  group: { label: 'Group', icon: '▣' },
  ticker: { label: 'Ticker', icon: '⇠' },
  rotator: { label: 'Rotator', icon: '⟳' },
  timer: { label: 'Clock', icon: '◷' },
};

const TIMER_MODES = [['down', 'Count down minutes'], ['until', 'Count down to a time'], ['up', 'Count up'], ['clock', 'Time of day']];

const SCENE_CATS = [
  ['scorebug', 'Scorebugs'],
  ['lower-third', 'Lower thirds'],
  ['fullscreen', 'Full screens'],
  ['ticker', 'Tickers'],
  ['bug', 'Corner bugs'],
  ['other', 'Other'],
];

const PRESETS = [
  ['', 'None'],
  ['fade', 'Fade'],
  ['wipe-right', 'Wipe from left'],
  ['wipe-left', 'Wipe from right'],
  ['wipe-down', 'Wipe from top'],
  ['wipe-up', 'Wipe from bottom'],
  ['wipe-center', 'Wipe from center'],
  ['wipe-middle', 'Wipe from middle'],
  ['slide-right', 'Slide in from left'],
  ['slide-left', 'Slide in from right'],
  ['slide-down', 'Slide in from top'],
  ['slide-up', 'Slide in from bottom'],
  ['push-right', 'Push from left'],
  ['push-left', 'Push from right'],
  ['push-down', 'Push from top'],
  ['push-up', 'Push from bottom'],
  ['grow-x', 'Grow across'],
  ['grow-y', 'Grow up'],
  ['zoom', 'Zoom'],
  ['pop', 'Pop'],
  ['flip', 'Flip'],
  ['blur', 'Blur'],
];

const LOOPS = {
  '': null,
  pulse: { keyframes: [{ opacity: 1 }, { opacity: 0.25 }], duration: 800, ease: 'inout', alternate: true },
  breathe: { keyframes: [{ scale: '1' }, { scale: '1.08' }], duration: 1200, ease: 'inout', alternate: true },
  spin: { keyframes: [{ rotate: '0deg' }, { rotate: '360deg' }], duration: 4000, ease: 'linear' },
};

// The fonts that come with the app: they look the same on every computer.
const BUILT_IN_FONTS = ['Roboto', 'Barlow Condensed', 'Montserrat', 'Saira Condensed', 'Antonio'];

const FONTS = [
  ['', 'Roboto'],
  ['Barlow Condensed', 'Barlow Condensed'],
  ['Montserrat', 'Montserrat'],
  ['Saira Condensed', 'Saira Condensed'],
  ['Antonio', 'Antonio'],
  ['Helvetica Neue', 'Helvetica Neue'],
  ['Avenir Next', 'Avenir Next'],
  ['Avenir Next Condensed', 'Avenir Next Condensed'],
  ['Futura', 'Futura'],
  ['DIN Condensed', 'DIN Condensed'],
  ['DIN Alternate', 'DIN Alternate'],
  ['Gill Sans', 'Gill Sans'],
  ['Impact', 'Impact'],
  ['Arial Black', 'Arial Black'],
  ['Georgia', 'Georgia'],
  ['Menlo', 'Menlo'],
];

const GAME_TEXT = [
  ['{game.home.name}', 'Home name'],
  ['{game.home.score}', 'Home score'],
  ['{game.home.fouls}', 'Home fouls'],
  ['{game.home.timeouts}', 'Home timeouts left'],
  ['{game.away.name}', 'Away name'],
  ['{game.away.score}', 'Away score'],
  ['{game.away.fouls}', 'Away fouls'],
  ['{game.away.timeouts}', 'Away timeouts left'],
  ['{game.period}', 'Period or quarter'],
  ['{game.clock}', 'Clock'],
  ['{game.shotClock}', 'Shot clock'],
  ['{game.caption}', 'Caption'],
  ['{game.downDistance}', 'Football: down and distance (3rd & 7)'],
  ['{game.down}', 'Football: down'],
  ['{game.toGo}', 'Football: yards to go'],
  ['{game.ballOn}', 'Football: ball on'],
  ['{game.playClock}', 'Football: play clock'],
  ['{game.inning}', 'Baseball: inning'],
  ['{game.top|if:▲:▼}', 'Baseball: ▲ or ▼ (top or bottom)'],
  ['{game.count}', 'Baseball: the count (2-1)'],
  ['{game.balls}', 'Baseball: balls'],
  ['{game.strikes}', 'Baseball: strikes'],
  ['{game.outs}', 'Baseball: outs'],
];

const SHOW_WHEN = [
  ['{game.showCaption}', 'The caption is on'],
  ['{game.showFouls}', 'Team fouls are on'],
  ['{game.home.bonus}', 'Home is in the bonus'],
  ['{game.away.bonus}', 'Away is in the bonus'],
  ['{game.shotClock|ne:}', 'There’s a shot clock'],
  ['{game.home.possession}', 'Home has the ball (or bats)'],
  ['{game.away.possession}', 'Away has the ball (or bats)'],
  ['{game.downDistance}', 'Football: there’s a down'],
  ['{game.ballOn}', 'Football: the ball is on a yard line'],
  ['{game.flag}', 'Football: a flag is down'],
  ['{game.home.timeouts|gt:0}', 'Home has a timeout left'],
  ['{game.away.timeouts|gt:0}', 'Away has a timeout left'],
  ['{game.top}', 'Baseball: top of the inning'],
  ['{game.top|not}', 'Baseball: bottom of the inning'],
  ['{game.bases.first}', 'Baseball: runner on first'],
  ['{game.bases.second}', 'Baseball: runner on second'],
  ['{game.bases.third}', 'Baseball: runner on third'],
  ['{game.outs|gt:0}', 'Baseball: one out or more'],
  ['{game.outs|gt:1}', 'Baseball: two outs or more'],
  ['{game.home.logo}', 'Home has a logo'],
  ['{game.home.logo|not}', 'Home has no logo'],
  ['{game.away.logo}', 'Away has a logo'],
  ['{game.away.logo|not}', 'Away has no logo'],
];

const FIELD_TYPES = [
  ['text', 'Text'],
  ['textarea', 'Long text'],
  ['number', 'Number'],
  ['toggle', 'On or off'],
  ['select', 'Choice'],
  ['team', 'Team'],
  ['color', 'Color'],
  ['image', 'Picture'],
  ['images', 'Pictures'],
];

// ---- the template being edited ---------------------------------------------------------------

const clone = (x) => JSON.parse(JSON.stringify(x));
const num = (v, d = 0) => (typeof v === 'number' && isFinite(v) ? v : d);
const isGroup = (el) => (el.type || 'group') === 'group';
const pkey = (p) => p.join('.');
const unkey = (k) => (k === '' ? [] : k.split('.').map(Number));
const slug = (s) => String(s || '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
const rand = () => Array.from(crypto.getRandomValues(new Uint8Array(2)), (b) => b.toString(16).padStart(2, '0')).join('');

/** The element at a path of indexes into elements and children. */
function at(path, tpl = D.tpl) {
  let list = tpl.elements;
  let el = null;
  for (const i of path) {
    el = list && list[i];
    if (!el) return null;
    list = el.children;
  }
  return el;
}

/** The list a path's element is in. */
function siblings(path) {
  if (path.length === 1) return D.tpl.elements;
  const parent = at(path.slice(0, -1));
  if (!parent.children) parent.children = [];
  return parent.children;
}

/** Every element, in paint order (back to front), with its path and parent offset. */
function walk(cb) {
  const rec = (list, base, ox, oy) => (list || []).forEach((el, i) => {
    const path = base.concat(i);
    cb(el, path, ox, oy);
    if (isGroup(el)) rec(el.children, path, ox + num(el.x), oy + num(el.y));
  });
  rec(D.tpl.elements, [], 0, 0);
}

function objName(el) {
  if (el.id) return el.id;
  const kind = (OBJECTS[el.type || 'group'] || OBJECTS.group).label;
  if (el.type === 'text' && el.text) return `${kind}: ${String(el.text).slice(0, 24)}`;
  if (el.type === 'shape') return `${kind}: ${el.shape || 'rectangle'}`;
  return kind;
}

const isAncestor = (a, b) => a.length < b.length && a.every((v, i) => b[i] === v);
/** Paths in paint order (back to front). */
function cmpPath(a, b) {
  for (let i = 0; i < Math.min(a.length, b.length); i++) if (a[i] !== b[i]) return a[i] - b[i];
  return a.length - b.length;
}
/** The keys of these objects, wherever they are now. */
function keysOf(objs) {
  const want = new Set(objs);
  const out = [];
  walk((el, path) => { if (want.has(el)) out.push(pkey(path)); });
  return out;
}
/** Selected paths, without ones inside another selected group. */
const topSelected = () => D.sel.map(unkey).filter((p) => !D.sel.some((k) => isAncestor(unkey(k), p)));

// ---- undo -------------------------------------------------------------------------------------------

function pushUndo(tag) {
  const now = Date.now();
  // Typing in one box, or one drag, is one step.
  if (tag && tag === D.undoTag && now - D.undoAt < 900) {
    D.undoAt = now;
    return;
  }
  D.undo.push({ tpl: JSON.stringify(D.tpl), sel: D.sel.slice() });
  if (D.undo.length > 200) D.undo.shift();
  D.redo = [];
  D.undoTag = tag;
  D.undoAt = now;
}

function undoRedo(from, to) {
  if (!from.length) return;
  to.push({ tpl: JSON.stringify(D.tpl), sel: D.sel.slice() });
  const s = from.pop();
  D.tpl = JSON.parse(s.tpl);
  D.sel = s.sel.filter((k) => at(unkey(k)));
  D.undoTag = null;
  refreshAll();
}

const dirty = () => !!D.tpl && JSON.stringify(D.tpl) !== D.saved;

// ---- the tab ---------------------------------------------------------------------------------------

function openDesignTab() {
  if (!D) buildDesign();
  loadOrigins();
  if (!D.tpl) {
    const first = TPL && (TPL[SCOREBUG_ID()] ? SCOREBUG_ID() : Object.keys(TPL)[0]);
    if (first) openScene(first);
  }
  renderScenes();
  requestAnimationFrame(() => drawOverlay());
}

const SCOREBUG_ID = () => ((S && S.show && S.show.scorebug && S.show.scorebug.template) || 'basketball-bold');

async function loadOrigins() {
  D.origins = await loadTemplateOrigins();
  renderScenes();
}

// What the list of scenes is narrowed to (Type and Style, like the Show tab's template picker).
const sceneFilter = { type: '', style: '' };

function buildDesign() {
  const page = document.getElementById('tab-design');
  const scenes = h('div', { class: 'd-scenes' });
  const sceneType = h('select', { title: 'Only one type of graphic', onchange: (e) => { sceneFilter.type = e.target.value; renderScenes(); } });
  const sceneStyle = h('select', { title: 'Only one style', onchange: (e) => { sceneFilter.style = e.target.value; renderScenes(); } });
  const tree = h('div', { class: 'd-tree' });
  const insp = h('div', { class: 'd-insp' });
  const host = h('div', { class: 'd-host' });
  const overlay = h('div', { class: 'd-overlay' });
  const viewport = h('div', { class: 'd-viewport' }, h('div', { class: 'd-canvas' }, host, overlay));
  const status = h('span', { class: 'faint small d-status' });
  const title = h('span', { class: 'd-title' });
  // The menu lets go of the keys once it has added something, so arrows and
  // Delete work on the new object straight away.
  const addMenu = h('select', { class: 'd-add', title: 'Add an object', onchange: (e) => { e.target.blur(); addObject(e.target.value); e.target.value = ''; } },
    h('option', { value: '' }, '+ Add'),
    ['text', 'rect', 'shape', 'image', 'group', 'ticker', 'rotator', 'timer'].map((t) => h('option', { value: t }, OBJECTS[t].label)));
  const zoomSel = h('select', { title: 'Zoom (⌘0 fits)', onchange: (e) => setZoom(e.target.value === 'fit' ? 'fit' : Number(e.target.value)) },
    [['fit', 'Fit'], ['0.25', '25%'], ['0.5', '50%'], ['0.75', '75%'], ['1', '100%'], ['1.5', '150%'], ['2', '200%']].map(([v, l]) => h('option', { value: v }, l)));
  const revertBtn = h('button', { class: 'btn', title: 'Put back what was last saved', disabled: true, onclick: () => revertScene() }, 'Revert');
  const backSel = h('select', { title: 'Background', onchange: (e) => { D.backdrop = e.target.value; viewport.dataset.backdrop = D.backdrop; } },
    [['checker', 'Checkerboard'], ['black', 'Black'], ['green', 'Green'], ['white', 'White']].map(([v, l]) => h('option', { value: v }, l)));
  const tools = h('div', { class: 'd-tools' },
    title, status, h('span', { class: 'grow' }),
    h('button', { class: 'btn icon', title: 'Undo (⌘Z)', onclick: () => undoRedo(D.undo, D.redo) }, '↶'),
    h('button', { class: 'btn icon', title: 'Redo (⇧⌘Z)', onclick: () => undoRedo(D.redo, D.undo) }, '↷'),
    addMenu,
    h('label', { class: 'check small', title: 'Show the parts that only appear sometimes, like the caption' }, h('input', { type: 'checkbox', checked: true, onchange: (e) => { D.showHidden = e.target.checked; drawCanvas(); } }), 'All parts'),
    h('label', { class: 'check small', title: 'Title-safe and action-safe areas' }, h('input', { type: 'checkbox', onchange: (e) => { D.safe = e.target.checked; drawOverlay(); } }), 'Safe areas'),
    backSel, zoomSel,
    h('button', { class: 'btn', title: 'Bring in a scene someone shared', onclick: () => importScene() }, 'Import…'),
    h('button', { class: 'btn', title: 'Save this scene and its pictures to a file to share', onclick: () => exportScene() }, 'Export…'),
    h('button', { class: 'btn icon', title: 'Keyboard shortcuts', onclick: () => { D.keysOpen = !D.keysOpen; renderDesignKeys(); } }, '?'),
    revertBtn,
    h('button', { class: 'btn primary', title: 'Save (⌘S). Graphics on air change straight away.', onclick: () => saveScene() }, 'Save'));
  const dirBody = h('div', { class: 'd-dir-body' });
  const dirTime = h('span', { class: 'faint small d-dir-time' });
  const director = h('div', { class: 'd-director' },
    h('div', { class: 'd-dir-head' },
      h('button', { class: 'd-twist', title: 'Show or hide the scene director', onclick: () => { D.dirClosed = !D.dirClosed; director.querySelector('.d-twist').textContent = D.dirClosed ? '▸' : '▾'; renderDirector(); requestAnimationFrame(() => setZoom(D.zoom)); } }, '▾'),
      h('h3', {}, 'Scene director'),
      h('button', { class: 'btn small', title: 'Play the scene going on air', onclick: () => playScene('in') }, '▶ On'),
      h('button', { class: 'btn small', title: 'Play the scene coming off air', onclick: () => playScene('out') }, '▶ Off'),
      dirTime,
      h('span', { class: 'grow' }),
      h('span', { class: 'faint small' }, 'Drag bars to time them · drag the ruler to scrub · double-click to add')),
    dirBody);
  const keysPanel = h('div', { class: 'd-keys', hidden: true });
  page.replaceChildren(h('div', { class: 'design' },
    h('datalist', { id: 'd-fonts' }),
    tools,
    keysPanel,
    h('div', { class: 'd-body' },
      h('div', { class: 'd-left' },
        h('div', { class: 'd-pane-head' }, h('h3', {}, 'Scenes'), h('span', { class: 'grow' }),
          h('button', { class: 'btn small', title: 'A new, empty scene', onclick: () => newScene() }, 'New'),
          h('button', { class: 'btn small', title: 'A copy of this scene to change', onclick: () => duplicateScene() }, 'Duplicate')),
        h('div', { class: 'd-filter' }, sceneType, sceneStyle),
        scenes,
        h('div', { class: 'd-pane-head' }, h('h3', {}, 'Objects'), h('span', { class: 'faint small' }, 'front first')),
        tree),
      viewport,
      insp),
    director));
  const stage = new OGFX.Stage(host, { media: mediaUrl, context: gfxContext });
  D = {
    page, scenes, sceneType, sceneStyle, tree, insp, host, overlay, viewport, status, title, zoomSel, revertBtn,
    stage, graphic: null, serial: 0,
    tplId: null, tpl: null, saved: '', isNew: false,
    sel: [], boxes: new Map(), hover: null,
    undo: [], redo: [], undoTag: null, undoAt: 0,
    zoom: 'fit', backdrop: 'checker', safe: false, showHidden: true,
    origins: {}, clip: null, drag: null, guides: [],
    keysPanel, keysOpen: false,
    director, dirBody, dirTime, dirClosed: false, dirMax: { in: 1000, out: 1000 }, playhead: null, scrub: null, playing: null,
  };
  viewport.dataset.backdrop = 'checker';
  if (window.ResizeObserver) {
    new ResizeObserver(() => drawOverlay()).observe(host);
    new ResizeObserver(() => { if (D.zoom === 'fit') setZoom('fit'); }).observe(viewport);
  }
  overlay.addEventListener('mousedown', canvasDown);
  overlay.addEventListener('mousemove', canvasHover);
  overlay.addEventListener('mouseleave', () => { D.hover = null; drawOverlay(); });
  overlay.addEventListener('dblclick', canvasDouble);
  viewport.addEventListener('wheel', (e) => {
    if (!(e.metaKey || e.ctrlKey)) return;
    e.preventDefault();
    const k = D.zoom === 'fit' ? fitScale() : D.zoom;
    setZoom(Math.max(0.1, Math.min(4, k * (e.deltaY < 0 ? 1.15 : 1 / 1.15))));
  }, { passive: false });
}

let designGame = null;
function updateDesign() {
  if (!D || !D.tpl) return;
  // The live game numbers go straight into the canvas.
  if (designGame !== gfxContext) {
    designGame = gfxContext;
    D.stage.setContext(designContext());
  }
}

// ---- scenes ------------------------------------------------------------------------------------------

function renderScenes() {
  if (!D || !TPL) return;
  const origin = (id) => (D.origins && D.origins[id]) || 'built-in';
  const tag = { 'built-in': '', changed: 'Changed', custom: 'Custom' };
  const all = Object.values(TPL).filter((t) => t.id !== DKEY).sort((a, b) => String(a.name).localeCompare(String(b.name)));
  // The Type and Style menus (each choice says how many scenes it would show, in its tooltip).
  const f = sceneFilter;
  const choices = filterChoices(all, f, SCENE_CATS);
  for (const key of ['type', 'style']) if (!choices[key].some(([v]) => v === f[key])) f[key] = '';
  const fresh = filterChoices(all, f, SCENE_CATS);
  const options = (sel, key, allLabel) => sel.replaceChildren(...fresh[key].map(([v, name, n]) =>
    h('option', { value: v, selected: v === f[key], title: `${n} scene${n === 1 ? '' : 's'}` }, v ? name : allLabel)));
  options(D.sceneType, 'type', 'All types');
  options(D.sceneStyle, 'style', 'All styles');
  const groups = sortTemplates(all, f, SCENE_CATS).map(([label, list]) => [h('div', { class: 'd-cat' }, label), list.map((t) => h('div', {
    class: `d-scene${t.id === D.tplId ? ' sel' : ''}`,
    title: t.description || '',
    onclick: () => { if (t.id !== D.tplId) openScene(t.id); },
  }, h('span', { class: 'grow' }, t.name || t.id), tag[origin(t.id)] && h('span', { class: `d-tag ${origin(t.id)}` }, tag[origin(t.id)])))]);
  if (!groups.length) {
    groups.push(h('div', { class: 'd-none faint small' }, 'No scenes are that type and style. ',
      h('a', { href: '#', onclick: (e) => { e.preventDefault(); f.type = ''; f.style = ''; renderScenes(); } }, 'Show them all')));
  }
  if (D.isNew && D.tpl) groups.unshift([h('div', { class: 'd-cat' }, 'Not saved yet'), h('div', { class: 'd-scene sel' }, h('span', { class: 'grow' }, D.tpl.name))]);
  D.scenes.replaceChildren(...groups.flat(2).filter(Boolean));
  // A scene just opened (or a new one) scrolls into sight; otherwise the list stays where it was scrolled.
  const current = D.isNew ? '(new)' : D.tplId;
  if (D.listed !== current) {
    D.listed = current;
    const sel = D.scenes.querySelector('.d-scene.sel');
    if (sel) {
      sel.scrollIntoView({ block: 'nearest' });
      // The first of its group brings the group's heading with it.
      const head = sel.previousElementSibling;
      const over = head && head.classList.contains('d-cat') ? D.scenes.getBoundingClientRect().top - head.getBoundingClientRect().top : 0;
      if (over > 0) D.scenes.scrollTop -= over;
    }
  }
}

async function confirmDiscard() {
  return !dirty() || ask(`Discard your changes to “${D.tpl.name}”?`, { ok: 'Discard', danger: true });
}

async function openScene(id) {
  if (!(await confirmDiscard())) return;
  const t = TPL[id];
  if (!t) return;
  D.tplId = id;
  D.tpl = clone(t);
  D.tpl.fields = D.tpl.fields || [];
  D.tpl.elements = D.tpl.elements || [];
  D.saved = JSON.stringify(D.tpl);
  D.isNew = false;
  D.sel = [];
  D.undo = [];
  D.redo = [];
  refreshAll();
}

async function newScene() {
  if (!(await confirmDiscard())) return;
  const name = 'New graphic';
  D.tpl = {
    format: 1, id: `${slug(name)}-${rand()}`, name, category: 'lower-third', layer: 'lower-third',
    description: '', size: [W, H], origin: [W / 2, 860], fields: [], elements: [],
  };
  D.tplId = D.tpl.id;
  D.saved = '';
  D.isNew = true;
  D.sel = [];
  D.undo = [];
  D.redo = [];
  refreshAll();
}

async function duplicateScene() {
  if (!D.tpl) return;
  // The copy keeps any changes not saved yet.
  const copy = clone(D.tpl);
  copy.name = `${D.tpl.name} copy`;
  copy.id = `${slug(copy.name)}-${rand()}`;
  D.tpl = copy;
  D.tplId = copy.id;
  D.saved = '';
  D.isNew = true;
  D.sel = [];
  D.undo = [];
  D.redo = [];
  refreshAll();
  toast('A copy to change. Save it to keep it.');
}

function revertScene() {
  if (!D.tpl || !dirty()) return;
  if (D.isNew) return toast('This scene hasn’t been saved yet.');
  pushUndo();
  D.tpl = JSON.parse(D.saved);
  D.sel = D.sel.filter((k) => at(unkey(k)));
  refreshAll();
}

/** Graphics in the show made from a template. */
function usedBy(id) {
  const st = (S && S.show) || {};
  return [st.scorebug, ...(st.rundown || []), ...(st.buttons || [])].filter((g) => g && g.template === id);
}

async function saveScene() {
  if (!D.tpl) return;
  const t = D.tpl;
  if (!String(t.name || '').trim()) return toast('Give the scene a name first (in the scene settings, with nothing selected).', true);
  try {
    const saved = await invoke('save_template', { template: t });
    TPL[saved.id] = saved;
    D.tpl = clone(saved);
    D.tplId = saved.id;
    D.saved = JSON.stringify(D.tpl);
    D.isNew = false;
    const n = usedBy(saved.id).length;
    toast(n ? `Saved. ${n} graphic${n === 1 ? '' : 's'} in the show use${n === 1 ? 's' : ''} it.` : 'Saved.');
    await loadOrigins();
    refreshAll();
  } catch (e) {
    toast(errText(e), true);
  }
}

async function exportScene() {
  if (!D.tpl) return;
  if (D.isNew || dirty()) return toast('Save the scene first, then export it.', true);
  try {
    if (await invoke('export_template', { id: D.tplId })) toast('Exported, with its pictures.');
  } catch (e) {
    toast(errText(e), true);
  }
}

async function importScene() {
  if (!(await confirmDiscard())) return;
  try {
    const t = await invoke('import_template', {});
    if (!t) return;
    TPL[t.id] = t;
    D.saved = '';
    D.tpl = null;
    await loadOrigins();
    openScene(t.id);
    toast(`Imported “${t.name}”.`);
  } catch (e) {
    toast(errText(e), true);
  }
}

const DESIGN_KEYS = [
  ['Click, Shift-click', 'Select, add to the selection'],
  ['Alt-click', 'Select a group'],
  ['Drag', 'Move; Shift keeps it straight, ⌘ turns snapping off, Alt leaves a copy'],
  ['Arrows', 'Nudge 1 px (Shift: 10 px)'],
  ['⌘Z  ⇧⌘Z', 'Undo, redo'],
  ['⌘C  ⌘X  ⌘V  ⌘D', 'Copy, cut, paste, duplicate'],
  ['⌘G  ⇧⌘G', 'Group, ungroup'],
  ['⌘]  ⌘[', 'Bring forward, send back (with Shift: to the front, to the back)'],
  ['Delete', 'Delete'],
  ['Tab  Esc', 'Next object; up to the group, then nothing'],
  ['⌘0  ⌘1  ⌘+  ⌘−', 'Fit, 100%, zoom in, out (or ⌘ and scroll)'],
  ['⌘S', 'Save'],
];

/** ⌘ and ⇧ as Windows says them. */
const keyText = (k) => (IS_WINDOWS ? k.replace(/⇧⌘/g, 'Ctrl+Shift+').replace(/⌘/g, 'Ctrl+').replace(/⇧/g, 'Shift+') : k);

function renderDesignKeys() {
  D.keysPanel.hidden = !D.keysOpen;
  if (!D.keysOpen) return;
  D.keysPanel.replaceChildren(h('div', { class: 'keys-grid' }, DESIGN_KEYS.map(([k, what]) => [h('kbd', {}, keyText(k)), h('span', {}, keyText(what))])));
}

async function deleteScene() {
  const id = D.tplId;
  const origin = D.origins[id];
  const n = usedBy(id).length;
  const what = origin === 'changed'
    ? `Put “${D.tpl.name}” back the way it came with the app? Your changes to it go away.`
    : `Delete “${D.tpl.name}”?${n ? ` ${n} graphic${n === 1 ? '' : 's'} in the show use${n === 1 ? 's' : ''} it and won’t show anything.` : ''}`;
  if (!(await ask(what, { ok: origin === 'changed' ? 'Go back' : 'Delete', danger: true }))) return;
  try {
    await invoke('delete_template', { id });
    await loadTemplates();
    D.saved = '';
    D.tpl = null;
    D.tplId = null;
    await loadOrigins();
    if (TPL[id]) openScene(id);
    else openScene(Object.keys(TPL)[0]);
    toast(origin === 'changed' ? 'Back to the original.' : 'Deleted.');
  } catch (e) {
    toast(errText(e), true);
  }
}

// ---- drawing ---------------------------------------------------------------------------------------

function refreshAll() {
  renderScenes();
  drawCanvas();
  renderTree();
  renderInspector();
  renderStatus();
  renderDirector();
}

function renderStatus() {
  if (!D.tpl) return;
  D.title.textContent = D.tpl.name || 'Untitled';
  D.status.textContent = D.isNew ? 'Not saved yet' : dirty() ? 'Changed, not saved' : '';
  D.revertBtn.disabled = D.isNew || !dirty();
}

/** Sample values for the fields: each field's default. */
function sampleFields() {
  const f = {};
  for (const x of D.tpl.fields || []) if (x.default !== undefined && x.default !== '') f[x.id] = String(x.default);
  return f;
}

/** The game as the designer shows it: live, with samples where it's empty (with All parts on). */
function designContext() {
  if (!D.showHidden) return gfxContext;
  const g = clone((gfxContext && gfxContext.game) || {});
  const team = (t, name) => Object.assign({ name, score: '0', fouls: '0', color: name === 'Home' ? '#3e5fa8' : '#a83e3e' }, t, { name: (t && t.name) || name });
  g.home = team(g.home, 'Home');
  g.away = team(g.away, 'Away');
  g.period = g.period || '1st';
  g.clock = g.clock || '8:00';
  g.shotClock = g.shotClock || '24';
  g.caption = g.caption || 'Caption';
  return Object.assign({}, gfxContext, { game: g });
}

function drawCanvas(play) {
  if (!D || !D.tpl) return;
  if (!play) {
    endScrub();
    D.playhead = null;
  }
  D.serial++;
  D.stage.templates = { [DKEY]: D.tpl };
  D.stage.context = designContext();
  D.stage.setProgram({ layers: ['design'], live: { design: { serial: D.serial, template: DKEY, fields: sampleFields() } } }, { instant: !play, showAll: D.showHidden });
  D.graphic = D.stage.live.get('design') || null;
  if (!play) {
    measure();
    drawOverlay();
  }
}

/** Where every element is, on the 1920x1080 stage, from what was drawn. */
function measure() {
  D.boxes = new Map();
  const g = D.graphic;
  const dom = new Map();
  if (g) {
    const rec = (nodes) => nodes.forEach((n) => {
      dom.set(n.spec, n.el);
      rec(n.kids);
    });
    rec(g.nodes);
  }
  walk((el, path, ox, oy) => {
    const node = dom.get(el);
    let b = null;
    if (node && node.offsetParent) {
      let x = 0;
      let y = 0;
      let e = node;
      while (e && e !== g.inner) {
        x += e.offsetLeft;
        y += e.offsetTop;
        e = e.offsetParent;
      }
      b = { x, y, w: node.offsetWidth, h: node.offsetHeight };
    }
    if (!b || (!b.w && !b.h)) b = { x: ox + num(el.x), y: oy + num(el.y), w: num(el.w), h: num(el.h) };
    D.boxes.set(pkey(path), b);
  });
}

function fitScale() {
  const v = D.viewport;
  return Math.min((v.clientWidth - 24) / W, (v.clientHeight - 24) / H);
}

function setZoom(z) {
  D.zoom = z;
  const canvas = D.host.parentNode;
  // The canvas is the frame itself: 16:9, fitted or at a size.
  const k = z === 'fit' ? Math.max(0.05, fitScale()) : z;
  canvas.style.width = `${Math.round(W * k)}px`;
  canvas.style.height = `${Math.round(H * k)}px`;
  D.viewport.classList.toggle('zoomed', z !== 'fit');
  const opt = [...D.zoomSel.options].find((o) => o.value === String(z));
  D.zoomSel.value = opt ? opt.value : '';
  requestAnimationFrame(() => {
    D.stage.fit();
    drawOverlay();
  });
}

/** The stage's scale and offset inside the canvas box. */
function view() {
  const cw = D.host.clientWidth || W;
  const ch = D.host.clientHeight || H;
  const k = Math.min(cw / W, ch / H);
  return { k, x: (cw - W * k) / 2, y: (ch - H * k) / 2 };
}

function toStage(e) {
  const r = D.host.getBoundingClientRect();
  const v = view();
  return { x: (e.clientX - r.left - v.x) / v.k, y: (e.clientY - r.top - v.y) / v.k };
}

function drawOverlay() {
  if (!D || !D.tpl) return;
  const v = view();
  const o = D.overlay;
  const px = (b) => ({ left: `${v.x + b.x * v.k}px`, top: `${v.y + b.y * v.k}px`, width: `${Math.max(1, b.w * v.k)}px`, height: `${Math.max(1, b.h * v.k)}px` });
  const kids = [h('div', { class: 'd-frame', style: px({ x: 0, y: 0, w: W, h: H }) })];
  if (D.safe) {
    for (const [f, name] of [[0.93, 'action'], [0.9, 'title']]) {
      kids.push(h('div', { class: `d-safe ${name}`, style: px({ x: (W * (1 - f)) / 2, y: (H * (1 - f)) / 2, w: W * f, h: H * f }) }));
    }
  }
  if (D.hover && !D.sel.includes(D.hover) && D.boxes.get(D.hover)) kids.push(h('div', { class: 'd-hover', style: px(D.boxes.get(D.hover)) }));
  for (const k of D.sel) {
    const b = D.boxes.get(k);
    if (b) kids.push(h('div', { class: 'd-sel', style: px(b) }));
  }
  if (D.sel.length === 1 && !D.drag) {
    const k = D.sel[0];
    const el = at(unkey(k));
    const b = D.boxes.get(k);
    if (b && el && sizable(el)) {
      for (const hd of ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']) {
        const hx = b.x + (hd.includes('w') ? 0 : hd.includes('e') ? b.w : b.w / 2);
        const hy = b.y + (hd.includes('n') ? 0 : hd.includes('s') ? b.h : b.h / 2);
        kids.push(h('div', { class: `d-handle ${hd}`, 'data-handle': hd, style: { left: `${v.x + hx * v.k - 5}px`, top: `${v.y + hy * v.k - 5}px` } }));
      }
    }
  }
  for (const g of D.guides) {
    kids.push(g.axis === 'x'
      ? h('div', { class: 'd-guide v', style: { left: `${v.x + g.at * v.k}px`, top: `${v.y}px`, height: `${H * v.k}px` } })
      : h('div', { class: 'd-guide h', style: { top: `${v.y + g.at * v.k}px`, left: `${v.x}px`, width: `${W * v.k}px` } }));
  }
  if (D.drag && D.drag.kind === 'marquee' && D.drag.box) kids.push(h('div', { class: 'd-marquee', style: px(D.drag.box) }));
  o.replaceChildren(...kids);
}

const sizable = (el) => ['x', 'y'].every((k) => el[k] === undefined || typeof el[k] === 'number') && ['w', 'h'].every((k) => el[k] === undefined || typeof el[k] === 'number');

// ---- picking and dragging on the canvas ------------------------------------------------------

/**
 * The front-most object at a stage point. Groups are picked through what's in
 * them (unless they have a fill of their own); with Alt, the group around it.
 */
function pick(pt, group) {
  let found = null;
  walk((el, path) => {
    if (el.locked || el.hidden) return;
    if (isGroup(el) && el.fill === undefined) return;
    const b = D.boxes.get(pkey(path));
    if (b && pt.x >= b.x && pt.x <= b.x + b.w && pt.y >= b.y && pt.y <= b.y + b.h) found = pkey(path);
  });
  if (found && group && unkey(found).length > 1) return pkey(unkey(found).slice(0, -1));
  return found;
}

function canvasHover(e) {
  if (D.drag) return;
  const hit = pick(toStage(e), e.altKey);
  if (hit !== D.hover) {
    D.hover = hit;
    drawOverlay();
  }
}

function canvasDouble(e) {
  const hit = pick(toStage(e), e.altKey);
  if (!hit) return;
  const el = at(unkey(hit));
  if (el && el.type === 'text') {
    const box = D.insp.querySelector('textarea.d-text');
    if (box) {
      box.focus();
      box.select();
    }
  }
}

/**
 * Let go of the box being typed in. Clicks on the canvas and the director
 * don't move the focus by themselves, so without this the keys keep going to
 * the last box (Delete would edit it instead of deleting the object), and
 * what was typed there wouldn't land until later.
 */
function dropFocus() {
  const a = document.activeElement;
  if (a && a !== document.body && D && D.page.contains(a) && a.blur) a.blur();
}

/** Back to the still scene after playing or scrubbing; true if it was moving. */
function settle() {
  if (!D.scrub && !D.playing && !D.playhead) return false;
  drawCanvas();
  renderDirector();
  return true;
}

function canvasDown(e) {
  if (!D.tpl || e.button !== 0) return;
  e.preventDefault();
  dropFocus();
  settle();
  const pt = toStage(e);
  const hd = e.target.dataset && e.target.dataset.handle;
  if (hd && D.sel.length === 1) return startResize(hd, pt);
  const hit = pick(pt, e.altKey);
  if (!hit) {
    if (!e.shiftKey) select([]);
    D.drag = { kind: 'marquee', start: pt, box: null, add: e.shiftKey ? D.sel.slice() : [] };
  } else {
    if (e.shiftKey) {
      select(D.sel.includes(hit) ? D.sel.filter((k) => k !== hit) : D.sel.concat(hit));
      return;
    }
    if (!D.sel.includes(hit)) select([hit]);
    startMove(pt, e.altKey);
  }
  window.addEventListener('mousemove', canvasDrag);
  window.addEventListener('mouseup', canvasUp, { once: true });
}

function startMove(pt, copy) {
  const paths = topSelected().filter((p) => sizable(at(p)));
  if (!paths.length) return;
  D.drag = {
    // Alt-drag leaves a copy behind, once it moves (an Alt-click alone copies nothing).
    kind: 'move', start: pt, moved: false, copy,
    items: topSelected().map((p) => ({ path: p, x: num(at(p).x), y: num(at(p).y) })),
    box: union(topSelected().map((p) => D.boxes.get(pkey(p))).filter(Boolean)),
  };
  window.addEventListener('mousemove', canvasDrag);
  window.addEventListener('mouseup', canvasUp, { once: true });
}

function startResize(hd, pt) {
  const path = unkey(D.sel[0]);
  const el = at(path);
  const b = D.boxes.get(D.sel[0]);
  if (!el || !b) return;
  D.drag = { kind: 'resize', hd, start: pt, path, x: num(el.x), y: num(el.y), w: el.w === undefined ? b.w : num(el.w), h: el.h === undefined ? b.h : num(el.h), box: b, moved: false };
  window.addEventListener('mousemove', canvasDrag);
  window.addEventListener('mouseup', canvasUp, { once: true });
}

function union(boxes) {
  if (!boxes.length) return null;
  const x = Math.min(...boxes.map((b) => b.x));
  const y = Math.min(...boxes.map((b) => b.y));
  return { x, y, w: Math.max(...boxes.map((b) => b.x + b.w)) - x, h: Math.max(...boxes.map((b) => b.y + b.h)) - y };
}

/** Lines things snap to: the frame, its middle, the safe areas and other objects' edges. */
function snapLines(skip) {
  const xs = [0, W / 2, W, W * 0.05, W * 0.95, W * 0.035, W * 0.965];
  const ys = [0, H / 2, H, H * 0.05, H * 0.95, H * 0.035, H * 0.965];
  for (const [k, b] of D.boxes) {
    if (skip.some((s) => k === s || k.startsWith(`${s}.`))) continue;
    if (b.w >= W && b.h >= H) continue;
    xs.push(b.x, b.x + b.w / 2, b.x + b.w);
    ys.push(b.y, b.y + b.h / 2, b.y + b.h);
  }
  return { xs, ys };
}

/** How far to nudge so one of `edges` lands on one of `lines` (within reach), and where. */
function snapTo(edges, lines, reach) {
  let best = null;
  for (const e of edges) {
    for (const l of lines) {
      const d = l - e;
      if (Math.abs(d) <= reach && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, at: l };
    }
  }
  return best;
}

function canvasDrag(e) {
  const d = D.drag;
  if (!d) return;
  const pt = toStage(e);
  const reach = 6 / view().k;
  let dx = pt.x - d.start.x;
  let dy = pt.y - d.start.y;
  D.guides = [];
  if (d.kind === 'marquee') {
    d.box = { x: Math.min(pt.x, d.start.x), y: Math.min(pt.y, d.start.y), w: Math.abs(dx), h: Math.abs(dy) };
    const inside = [];
    walk((el, path) => {
      if (el.locked || el.hidden || (isGroup(el) && el.fill === undefined)) return;
      const b = D.boxes.get(pkey(path));
      if (b && b.x >= d.box.x && b.y >= d.box.y && b.x + b.w <= d.box.x + d.box.w && b.y + b.h <= d.box.y + d.box.h) inside.push(pkey(path));
    });
    D.sel = [...new Set(d.add.concat(inside))];
    drawOverlay();
    return;
  }
  if (!d.moved && Math.hypot(dx, dy) * view().k < 3) return;
  if (!d.moved) {
    pushUndo();
    d.moved = true;
    if (d.copy) {
      duplicateSelection(false);
      d.items = topSelected().map((p) => ({ path: p, x: num(at(p).x), y: num(at(p).y) }));
    }
  }
  const skip = d.kind === 'move' ? d.items.map((i) => pkey(i.path)) : [pkey(d.path)];
  const lines = e.metaKey || e.ctrlKey ? { xs: [], ys: [] } : snapLines(skip); // ⌘ (Ctrl on Windows) turns snapping off
  if (d.kind === 'move') {
    if (e.shiftKey) {
      // Straight across or straight down.
      if (Math.abs(dx) > Math.abs(dy)) dy = 0;
      else dx = 0;
    }
    const b = d.box;
    const sx = snapTo([b.x + dx, b.x + dx + b.w / 2, b.x + dx + b.w], lines.xs, reach);
    const sy = snapTo([b.y + dy, b.y + dy + b.h / 2, b.y + dy + b.h], lines.ys, reach);
    if (sx) {
      dx += sx.d;
      D.guides.push({ axis: 'x', at: sx.at });
    }
    if (sy) {
      dy += sy.d;
      D.guides.push({ axis: 'y', at: sy.at });
    }
    for (const it of d.items) {
      const el = at(it.path);
      el.x = Math.round(it.x + dx);
      el.y = Math.round(it.y + dy);
    }
  } else {
    const hd = d.hd;
    let { x, y, w, h: hh } = d;
    if (hd.includes('e')) {
      const s = snapTo([d.box.x + d.w + dx], lines.xs, reach);
      if (s) { dx += s.d; D.guides.push({ axis: 'x', at: s.at }); }
      w = d.w + dx;
    }
    if (hd.includes('w')) {
      const s = snapTo([d.box.x + dx], lines.xs, reach);
      if (s) { dx += s.d; D.guides.push({ axis: 'x', at: s.at }); }
      x = d.x + dx;
      w = d.w - dx;
    }
    if (hd.includes('s')) {
      const s = snapTo([d.box.y + d.h + dy], lines.ys, reach);
      if (s) { dy += s.d; D.guides.push({ axis: 'y', at: s.at }); }
      hh = d.h + dy;
    }
    if (hd.includes('n')) {
      const s = snapTo([d.box.y + dy], lines.ys, reach);
      if (s) { dy += s.d; D.guides.push({ axis: 'y', at: s.at }); }
      y = d.y + dy;
      hh = d.h - dy;
    }
    if (e.shiftKey && d.w && d.h && hd.length === 2) {
      // Keep the shape.
      const r = d.w / d.h;
      if (w / hh > r) w = hh * r;
      else hh = w / r;
      if (hd.includes('w')) x = d.x + d.w - w;
      if (hd.includes('n')) y = d.y + d.h - hh;
    }
    const el = at(d.path);
    el.x = Math.round(Math.min(x, x + w));
    el.y = Math.round(Math.min(y, y + hh));
    el.w = Math.max(1, Math.round(Math.abs(w)));
    el.h = Math.max(1, Math.round(Math.abs(hh)));
  }
  scheduleDraw();
}

let drawPending = false;
function scheduleDraw() {
  if (drawPending) return;
  drawPending = true;
  requestAnimationFrame(() => {
    drawPending = false;
    drawCanvas();
    renderInspectorGeometry();
  });
}

function canvasUp() {
  window.removeEventListener('mousemove', canvasDrag);
  const d = D.drag;
  D.drag = null;
  D.guides = [];
  if (d && d.kind !== 'marquee' && d.moved) {
    drawCanvas();
    renderInspector();
    renderStatus();
    renderDirector();
  } else if (d && d.kind === 'marquee') {
    select(D.sel);
  } else drawOverlay();
}

// ---- selection and object commands ------------------------------------------------------------

function select(keys) {
  D.sel = keys.filter((k) => at(unkey(k)));
  drawOverlay();
  renderTree();
  renderInspector();
  renderDirector();
}

function changed(tag, opts = {}) {
  pushUndo(tag);
  drawCanvas();
  if (opts.tree !== false) renderTree();
  if (opts.inspector) renderInspector();
  renderStatus();
}

/** Run an edit as one undo step, then redraw everything. */
function edit(fn) {
  pushUndo();
  fn();
  D.undoTag = null;
  D.sel = D.sel.filter((k) => at(unkey(k)));
  drawCanvas();
  renderTree();
  renderInspector();
  renderStatus();
  renderDirector();
}

function newObject(type) {
  // The middle of the part of the frame in sight.
  const r = D.host.getBoundingClientRect();
  const vr = D.viewport.getBoundingClientRect();
  const c = toStage({ clientX: (Math.max(r.left, vr.left) + Math.min(r.right, vr.right)) / 2, clientY: (Math.max(r.top, vr.top) + Math.min(r.bottom, vr.bottom)) / 2 });
  const cx = Math.round(Math.max(100, Math.min(W - 100, c.x)));
  const cy = Math.round(Math.max(60, Math.min(H - 60, c.y)));
  switch (type) {
    case 'text':
      return { type: 'text', x: cx - 300, y: cy - 40, w: 600, h: 80, text: 'Text', size: 56, weight: 800, color: '#ffffff' };
    case 'rect':
      return { type: 'rect', x: cx - 300, y: cy - 50, w: 600, h: 100, fill: '#1d2a44' };
    case 'shape':
      return { type: 'shape', shape: 'circle', x: cx - 50, y: cy - 50, w: 100, h: 100, fill: '#e5484d' };
    case 'image':
      return { type: 'image', x: cx - 150, y: cy - 100, w: 300, h: 200, src: '{game.home.logo}', fit: 'contain' };
    case 'ticker':
      return { type: 'ticker', x: 0, y: 1032, w: W, h: 48, items: 'First item\nSecond item', size: 28, weight: 700, color: '#ffffff', fill: '#111111', speed: 140 };
    case 'rotator':
      return { type: 'rotator', kind: 'image', x: cx - 150, y: cy - 80, w: 300, h: 160, items: '/gfx/samples/sponsor-1.png\n/gfx/samples/sponsor-2.png', seconds: 6, transition: 'fade' };
    case 'timer':
      return { type: 'timer', x: cx - 200, y: cy - 50, w: 400, h: 100, mode: 'down', minutes: 5, done: '0:00', size: 72, weight: 800, tabular: true, color: '#ffffff' };
    default:
      return { type: 'group', x: 0, y: 0, w: W, h: H, children: [] };
  }
}

function addObject(type) {
  if (!type || !D.tpl) return;
  edit(() => {
    const el = newObject(type);
    // Into the selected group, or next to the selection, or on top.
    const sel = D.sel.length === 1 ? unkey(D.sel[0]) : null;
    if (sel && isGroup(at(sel))) {
      const g = at(sel);
      g.children = g.children || [];
      el.x -= num(g.x);
      el.y -= num(g.y);
      g.children.push(el);
      D.sel = [pkey(sel.concat(g.children.length - 1))];
    } else if (sel) {
      const list = siblings(sel);
      list.splice(sel[sel.length - 1] + 1, 0, el);
      D.sel = [pkey(sel.slice(0, -1).concat(sel[sel.length - 1] + 1))];
    } else {
      D.tpl.elements.push(el);
      D.sel = [String(D.tpl.elements.length - 1)];
    }
  });
}

function deleteSelection() {
  if (!D.sel.length) return;
  edit(() => {
    // Back to front from the end, so the paths still to go stay right.
    for (const p of topSelected().sort((a, b) => cmpPath(b, a))) siblings(p).splice(p[p.length - 1], 1);
    D.sel = [];
  });
}

function duplicateSelection(offset = true) {
  const paths = topSelected();
  if (!paths.length) return;
  const run = () => {
    const copies = [];
    for (const p of paths.slice().sort((a, b) => cmpPath(b, a))) {
      const copy = clone(at(p));
      if (copy.id) copy.id = `${copy.id}-copy`;
      if (offset && typeof copy.x === 'number') {
        copy.x += 20;
        copy.y = num(copy.y) + 20;
      }
      siblings(p).splice(p[p.length - 1] + 1, 0, copy);
      copies.push(copy);
    }
    D.sel = keysOf(copies);
  };
  if (offset) edit(run);
  else {
    // Alt-drag: the originals stay put, the selection (now the copies) moves.
    run();
    drawCanvas();
  }
}

function copySelection(cut) {
  const paths = topSelected();
  if (!paths.length) return;
  D.clip = paths.map((p) => {
    const el = clone(at(p));
    // Copied in stage coordinates, so it pastes where it was.
    const b = D.boxes.get(pkey(p));
    if (b && typeof el.x === 'number') {
      el.x = Math.round(b.x);
      el.y = Math.round(b.y);
    }
    return el;
  });
  if (cut) deleteSelection();
}

function pasteClip() {
  if (!D.clip || !D.clip.length) return;
  edit(() => {
    const start = D.tpl.elements.length;
    for (const el of D.clip) D.tpl.elements.push(clone(el));
    D.sel = D.clip.map((_, i) => String(start + i));
  });
}

/** Move the selection forward (front) or back in its list. */
function restack(by) {
  const paths = topSelected();
  if (paths.length !== 1) return;
  const p = paths[0];
  const list = siblings(p);
  const i = p[p.length - 1];
  const j = by === 'front' ? list.length - 1 : by === 'back' ? 0 : Math.max(0, Math.min(list.length - 1, i + by));
  if (i === j) return;
  edit(() => {
    const [el] = list.splice(i, 1);
    list.splice(j, 0, el);
    D.sel = [pkey(p.slice(0, -1).concat(j))];
  });
}

function groupSelection() {
  const paths = topSelected();
  if (!paths.length) return;
  const parent = pkey(paths[0].slice(0, -1));
  if (paths.some((p) => pkey(p.slice(0, -1)) !== parent)) return toast('Group objects that are in the same group.', true);
  edit(() => {
    const list = siblings(paths[0]);
    const idx = paths.map((p) => p[p.length - 1]).sort((a, b) => a - b);
    const box = union(paths.map((p) => {
      const el = at(p);
      const b = D.boxes.get(pkey(p));
      return { x: num(el.x), y: num(el.y), w: b ? b.w : num(el.w), h: b ? b.h : num(el.h) };
    }));
    const kids = idx.map((i) => list[i]);
    for (const i of idx.slice().reverse()) list.splice(i, 1);
    for (const k of kids) {
      if (typeof k.x === 'number') k.x -= box.x;
      if (typeof k.y === 'number') k.y -= box.y;
    }
    const group = { type: 'group', id: 'group', x: Math.round(box.x), y: Math.round(box.y), w: Math.round(box.w), h: Math.round(box.h), children: kids };
    list.splice(idx[0], 0, group);
    D.sel = [pkey(paths[0].slice(0, -1).concat(idx[0]))];
  });
}

function ungroupSelection() {
  const paths = topSelected();
  if (paths.length !== 1 || !isGroup(at(paths[0]))) return;
  const p = paths[0];
  edit(() => {
    const list = siblings(p);
    const g = at(p);
    const kids = (g.children || []).map((k) => {
      if (typeof k.x === 'number') k.x += num(g.x);
      if (typeof k.y === 'number') k.y += num(g.y);
      return k;
    });
    list.splice(p[p.length - 1], 1, ...kids);
    D.sel = kids.map((_, i) => pkey(p.slice(0, -1).concat(p[p.length - 1] + i)));
  });
}

/** Line the selection up: with each other, or with the frame when it's one object. */
function align(how) {
  const paths = topSelected().filter((p) => sizable(at(p)));
  if (!paths.length) return;
  const boxes = paths.map((p) => D.boxes.get(pkey(p)));
  const ref = paths.length === 1 ? { x: 0, y: 0, w: W, h: H } : union(boxes);
  edit(() => {
    paths.forEach((p, i) => {
      const el = at(p);
      const b = boxes[i];
      if (!b) return;
      let dx = 0;
      let dy = 0;
      if (how === 'left') dx = ref.x - b.x;
      if (how === 'center') dx = ref.x + ref.w / 2 - (b.x + b.w / 2);
      if (how === 'right') dx = ref.x + ref.w - (b.x + b.w);
      if (how === 'top') dy = ref.y - b.y;
      if (how === 'middle') dy = ref.y + ref.h / 2 - (b.y + b.h / 2);
      if (how === 'bottom') dy = ref.y + ref.h - (b.y + b.h);
      el.x = Math.round(num(el.x) + dx);
      el.y = Math.round(num(el.y) + dy);
    });
    if (how === 'across' || how === 'down') {
      const across = how === 'across';
      const order = paths.map((p, i) => ({ p, b: boxes[i] })).sort((a, b) => (across ? a.b.x - b.b.x : a.b.y - b.b.y));
      if (order.length < 3) return;
      const total = order.reduce((s, o) => s + (across ? o.b.w : o.b.h), 0);
      const span = across ? ref.w : ref.h;
      const gap = (span - total) / (order.length - 1);
      let pos = across ? ref.x : ref.y;
      for (const o of order) {
        const el = at(o.p);
        if (across) el.x = Math.round(num(el.x) + pos - o.b.x);
        else el.y = Math.round(num(el.y) + pos - o.b.y);
        pos += (across ? o.b.w : o.b.h) + gap;
      }
    }
  });
}

function nudge(dx, dy) {
  const paths = topSelected().filter((p) => sizable(at(p)));
  if (!paths.length) return;
  pushUndo('nudge');
  for (const p of paths) {
    const el = at(p);
    el.x = num(el.x) + dx;
    el.y = num(el.y) + dy;
  }
  drawCanvas();
  renderInspectorGeometry();
  renderStatus();
}

// ---- the objects list ----------------------------------------------------------------------------

function renderTree() {
  if (!D || !D.tpl) return;
  const rows = [];
  const rec = (list, base, depth) => {
    for (let i = list.length - 1; i >= 0; i--) {
      const el = list[i];
      const path = base.concat(i);
      const k = pkey(path);
      const kind = OBJECTS[el.type || 'group'] || OBJECTS.group;
      const open = !D.closed || !D.closed.has(k);
      rows.push(h('div', {
        class: `d-obj${D.sel.includes(k) ? ' sel' : ''}${el.hidden ? ' off' : ''}`,
        style: { paddingLeft: `${6 + depth * 14}px` },
        onclick: (e) => select(e.shiftKey ? (D.sel.includes(k) ? D.sel.filter((x) => x !== k) : D.sel.concat(k)) : [k]),
        ondblclick: () => renameObject(path),
        onmouseenter: () => { D.hover = k; drawOverlay(); },
        onmouseleave: () => { D.hover = null; drawOverlay(); },
      },
      isGroup(el)
        ? h('button', { class: 'd-twist', onclick: (e) => { e.stopPropagation(); D.closed = D.closed || new Set(); if (open) D.closed.add(k); else D.closed.delete(k); renderTree(); } }, open ? '▾' : '▸')
        : h('span', { class: 'd-twist' }),
      h('span', { class: 'd-icon' }, kind.icon),
      h('span', { class: 'd-name' }, objName(el)),
      el.show !== undefined && h('span', { class: 'd-flag', title: `Shown when ${el.show}` }, '◐'),
      h('button', { class: `d-eye${el.hidden ? ' off' : ''}`, title: el.hidden ? 'Hidden: click to show' : 'Click to hide', onclick: (e) => { e.stopPropagation(); edit(() => { if (el.hidden) delete el.hidden; else el.hidden = true; }); } }, el.hidden ? '◌' : '●'),
      h('button', { class: `d-lock${el.locked ? ' on' : ''}`, title: el.locked ? 'Locked on the canvas: click to unlock' : 'Click to lock on the canvas', onclick: (e) => { e.stopPropagation(); edit(() => { if (el.locked) delete el.locked; else el.locked = true; }); } }, el.locked ? '🔒' : '·')));
      if (isGroup(el) && open) rec(el.children || [], path, depth + 1);
    }
  };
  rec(D.tpl.elements, [], 0);
  D.tree.replaceChildren(...(rows.length ? rows : [h('div', { class: 'empty-list small' }, 'Nothing here yet. Add text, shapes and pictures with + Add.')]));
}

async function renameObject(path) {
  const el = at(path);
  const name = await askText('Name this object', el.id || '', { ok: 'Rename' });
  if (name === null) return;
  edit(() => {
    const id = slug(name);
    if (id) el.id = id;
    else delete el.id;
  });
}

// ---- keys ---------------------------------------------------------------------------------------------

document.addEventListener('keydown', (e) => {
  if (tab !== 'design' || !D || !D.tpl) return;
  const t = e.target;
  // Boxes that take typing keep their keys. A menu or a tick box only needs
  // the plain keys, so the ⌘ shortcuts still work while one has the focus.
  const typing = t && t.closest && t.closest('input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=color]), textarea, [contenteditable]');
  const picking = t && t.closest && t.closest('select, input');
  const cmd = e.metaKey || e.ctrlKey;
  const k = e.key.toLowerCase();
  if (cmd && k === 's') {
    e.preventDefault();
    return saveScene();
  }
  if (typing || (picking && !cmd)) return;
  let handled = true;
  if (cmd && k === 'z') undoRedo(e.shiftKey ? D.redo : D.undo, e.shiftKey ? D.undo : D.redo);
  else if (cmd && k === 'y') undoRedo(D.redo, D.undo);
  else if (cmd && k === 'd') duplicateSelection();
  else if (cmd && k === 'c') copySelection(false);
  else if (cmd && k === 'x') copySelection(true);
  else if (cmd && k === 'v') pasteClip();
  else if (cmd && k === 'a') select(D.tpl.elements.map((_, i) => String(i)));
  else if (cmd && k === 'g') (e.shiftKey ? ungroupSelection : groupSelection)();
  else if (cmd && e.key === ']') restack(e.shiftKey ? 'front' : 1);
  else if (cmd && e.key === '[') restack(e.shiftKey ? 'back' : -1);
  else if (cmd && k === '0') setZoom('fit');
  else if (cmd && k === '1') setZoom(1);
  else if (cmd && (e.key === '=' || e.key === '+')) setZoom(Math.min(4, (D.zoom === 'fit' ? fitScale() : D.zoom) * 1.25));
  else if (cmd && e.key === '-') setZoom(Math.max(0.1, (D.zoom === 'fit' ? fitScale() : D.zoom) / 1.25));
  else if (cmd) handled = false;
  else if (e.key === 'Backspace' || e.key === 'Delete') deleteSelection();
  else if (e.key.startsWith('Arrow')) {
    const step = e.shiftKey ? 10 : 1;
    nudge(e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0, e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0);
  } else if (e.key === 'Escape') {
    // Out of a scrub first, then up to the group, then nothing.
    if (settle()) return e.preventDefault();
    if (D.sel.length === 1 && unkey(D.sel[0]).length > 1) select([pkey(unkey(D.sel[0]).slice(0, -1))]);
    else select([]);
  } else if (e.key === 'Tab') {
    const all = [];
    walk((el, path) => all.push(pkey(path)));
    if (!all.length) return;
    const i = all.indexOf(D.sel[0]);
    select([all[(i + (e.shiftKey ? -1 : 1) + all.length) % all.length]]);
  } else handled = false;
  if (handled) e.preventDefault();
});


// ---- the inspector -------------------------------------------------------------------------------------

function row(label, ...controls) {
  return h('div', { class: 'd-row' }, h('label', {}, label), h('div', { class: 'd-ctl' }, ...controls));
}

/** A box and the words that go with it, kept on one line when a row wraps. */
const pair = (...kids) => h('span', { class: 'd-pair' }, ...kids);
const unit = (text) => h('span', { class: 'faint small' }, text);

function section(title, ...rows) {
  return h('div', { class: 'd-sec' }, h('h3', {}, title), ...rows);
}

/** Change a property from a control (one undo step per control while typing). */
function setProp(obj, key, value, tag) {
  pushUndo(tag || `prop:${key}`);
  if (value === undefined || value === null || value === '' || (typeof value === 'number' && !isFinite(value))) delete obj[key];
  else obj[key] = value;
  drawCanvas();
  renderTree();
  renderStatus();
  if (['in', 'out', 'id', 'text', 'shape'].includes(key)) renderDirector();
}

function numBox(obj, key, opts = {}) {
  const v = obj[key];
  if (typeof v === 'string') {
    // Bound to data: edit the binding as text.
    return h('input', { type: 'text', class: 'd-num wide', value: v, oninput: (e) => setProp(obj, key, e.target.value, `num:${key}`) });
  }
  return h('input', {
    type: 'number', class: 'd-num', value: v === undefined ? '' : v, step: opts.step || 1, min: opts.min, max: opts.max, placeholder: opts.placeholder || '',
    title: opts.title || '',
    oninput: (e) => setProp(obj, key, e.target.value === '' ? undefined : Number(e.target.value) * (opts.scale || 1), `num:${key}`),
  });
}

function textBox(obj, key, opts = {}) {
  return h('input', { type: 'text', value: obj[key] ?? '', placeholder: opts.placeholder || '', oninput: (e) => setProp(obj, key, e.target.value === '' && !opts.keepEmpty ? undefined : e.target.value, `text:${key}`) });
}

function pickBox(obj, key, options, opts = {}) {
  let cur = obj[key] === undefined ? (opts.dflt ?? '') : String(obj[key]);
  // A value the runtime treats as the default ("center") shows as the default.
  if (!options.some(([v]) => String(v) === cur) && opts.same && opts.same[cur] !== undefined) cur = opts.same[cur];
  const list = options.some(([v]) => String(v) === cur) ? options : options.concat([[cur, cur]]);
  return h('select', { onchange: (e) => { setProp(obj, key, e.target.value === '' ? undefined : opts.number ? Number(e.target.value) : e.target.value); if (opts.rerender) renderInspector(); } },
    list.map(([v, l]) => h('option', { value: v, selected: String(v) === cur }, l)));
}

function checkBox(obj, key, label, opts = {}) {
  return h('label', { class: 'check small' }, h('input', { type: 'checkbox', checked: !!obj[key], onchange: (e) => { setProp(obj, key, e.target.checked ? true : undefined); if (opts.rerender) renderInspector(); } }), label);
}

/** The values bindings see in this scene (the game, and the fields' sample values). */
function sceneScope() {
  if (D.graphic && D.graphic.scope) return D.graphic.scope();
  return Object.assign({}, gfxContext, sampleFields());
}

const fieldsOf = (type) => (D.tpl.fields || []).filter((f) => !type || (Array.isArray(type) ? type.includes(f.type || 'text') : (f.type || 'text') === type));

// ---- colors: fixed, or linked to a team color (darker or lighter), a field, or an expression

function colorLinks() {
  const out = [['', 'Fixed color'], ['game.home.color', 'Home color'], ['game.away.color', 'Away color']];
  for (const f of fieldsOf('team')) out.push([`${f.id}.color`, `${f.label || f.id} color`]);
  for (const f of fieldsOf('color')) out.push([f.id, `Field: ${f.label || f.id}`]);
  out.push(['game.home.color|ink', 'Readable on home color'], ['game.away.color|ink', 'Readable on away color']);
  for (const f of fieldsOf('team')) out.push([`${f.id}.color|ink`, `Readable on ${f.label || f.id} color`]);
  out.push(['custom', 'Expression…']);
  return out;
}

function parseColorValue(v) {
  const s = String(v ?? '').trim();
  if (!s.startsWith('{')) {
    const rgba = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([0-9.]+)\s*)?\)$/i.exec(s);
    if (rgba) {
      const hex = '#' + rgba.slice(1, 4).map((x) => Number(x).toString(16).padStart(2, '0')).join('');
      return { link: '', hex, alpha: rgba[4] === undefined ? 1 : Number(rgba[4]) };
    }
    const short = /^#([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(s);
    if (short) return { link: '', hex: `#${short[1]}${short[1]}${short[2]}${short[2]}${short[3]}${short[3]}`, alpha: 1 };
    return { link: '', hex: /^#[0-9a-f]{6}$/i.test(s) ? s : '#ffffff', alpha: 1 };
  }
  let m = /^\{\s*([a-zA-Z0-9_.]+)\s*(?:\|\s*mix\s*:\s*(#000000|#000|#ffffff|#fff)\s*:\s*([0-9.]+))?\s*\}$/.exec(s);
  if (m) {
    const p = m[3] === undefined ? 1 : Number(m[3]);
    const dark = m[2] && m[2].startsWith('#000');
    return { link: m[1], shade: m[2] ? Math.round((dark ? -(1 - p) : 1 - p) * 100) : 0 };
  }
  m = /^\{\s*([a-zA-Z0-9_.]+)\s*\|\s*ink\s*\}$/.exec(s);
  if (m) return { link: `${m[1]}|ink`, shade: 0 };
  return { link: 'custom', expr: s };
}

function colorValue(link, shade, hex, alpha) {
  if (!link) {
    if (alpha < 1) {
      const n = parseInt(hex.slice(1), 16);
      return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${Number(alpha.toFixed(2))})`;
    }
    return hex;
  }
  if (link.endsWith('|ink')) return `{${link}}`;
  if (!shade) return `{${link}}`;
  return shade < 0 ? `{${link}|mix:#000:${(1 + shade / 100).toFixed(2)}}` : `{${link}|mix:#fff:${(1 - shade / 100).toFixed(2)}}`;
}

/** A color control: set(value) gets a CSS color or a binding. */
function colorCtl(value, set, opts = {}) {
  const c = parseColorValue(value);
  const wrap = h('span', { class: 'd-color' });
  const draw = () => {
    const resolved = OGFX.fill(value, sceneScope());
    const kids = [];
    if (c.link === '') {
      kids.push(h('input', { type: 'color', value: c.hex, oninput: (e) => { c.hex = e.target.value; value = colorValue('', 0, c.hex, c.alpha); set(value); } }));
      kids.push(h('input', { type: 'number', class: 'd-num tiny', min: 0, max: 100, value: Math.round((c.alpha ?? 1) * 100), title: 'Opacity (%)',
        oninput: (e) => { c.alpha = Math.max(0, Math.min(100, Number(e.target.value) || 0)) / 100; value = colorValue('', 0, c.hex, c.alpha); set(value); } }), h('span', { class: 'faint small' }, '%'));
    } else {
      kids.push(h('span', { class: 'd-chip', style: { background: resolved || 'transparent' }, title: String(resolved || '') }));
    }
    kids.push(h('select', { onchange: (e) => {
      c.link = e.target.value;
      if (c.link === 'custom') c.expr = String(value || '');
      if (c.link === '') c.hex = /^#[0-9a-f]{6}$/i.test(String(resolved)) ? resolved : c.hex || '#ffffff';
      c.alpha = c.alpha ?? 1;
      value = c.link === 'custom' ? c.expr : colorValue(c.link, c.shade || 0, c.hex || '#ffffff', c.alpha);
      set(value);
      draw();
    } }, colorLinks().concat(c.link && !colorLinks().some(([v]) => v === c.link) ? [[c.link, c.link]] : []).map(([v, l]) => h('option', { value: v, selected: v === c.link }, l))));
    if (c.link && c.link !== 'custom' && !c.link.endsWith('|ink')) {
      kids.push(h('input', { type: 'range', min: -100, max: 100, step: 1, value: c.shade || 0, class: 'd-shade', title: 'Darker or lighter',
        oninput: (e) => { c.shade = Number(e.target.value); value = colorValue(c.link, c.shade, '', 1); set(value); const chip = wrap.querySelector('.d-chip'); if (chip) chip.style.background = OGFX.fill(value, sceneScope()) || 'transparent'; } }));
    }
    if (c.link === 'custom') {
      kids.push(h('input', { type: 'text', class: 'd-expr', value: c.expr || '', placeholder: '{game.home.color|mix:#000:0.5}', oninput: (e) => { c.expr = e.target.value; value = c.expr; set(value); } }));
    }
    if (opts.clear) kids.push(h('button', { class: 'btn icon small', title: 'No color', onclick: () => opts.clear() }, '×'));
    wrap.replaceChildren(...kids);
  };
  draw();
  return wrap;
}

function fillSection(el) {
  const kind = el.fill === undefined ? 'none' : typeof el.fill === 'object' ? 'gradient' : 'color';
  const rows = [row('Fill', h('select', { onchange: (e) => {
    const k = e.target.value;
    const now = typeof el.fill === 'string' ? el.fill : '#2a2f37';
    setProp(el, 'fill', k === 'none' ? undefined : k === 'color' ? (typeof el.fill === 'object' ? (el.fill.stops && el.fill.stops[0] && el.fill.stops[0][1]) || '#2a2f37' : now) : { angle: 180, stops: [[0, now], [1, '#000000']] });
    renderInspector();
  } }, [['none', 'None'], ['color', 'Color'], ['gradient', 'Gradient']].map(([v, l]) => h('option', { value: v, selected: v === kind }, l))))];
  if (kind === 'color') rows.push(row('', colorCtl(el.fill, (v) => setProp(el, 'fill', v, 'fill'))));
  if (kind === 'gradient') {
    const g = el.fill;
    g.stops = g.stops || [];
    rows.push(row('Angle', numBox(g, 'angle', { placeholder: '180' }), h('span', { class: 'faint small' }, '° (180 is top to bottom)')));
    g.stops.forEach((stop, i) => {
      rows.push(row(i === 0 ? 'Colors' : '',
        h('input', { type: 'number', class: 'd-num tiny', min: 0, max: 100, value: Math.round(num(stop[0]) * 100), title: 'Where (%)', oninput: (e) => { pushUndo(`stop${i}`); stop[0] = Math.max(0, Math.min(100, Number(e.target.value) || 0)) / 100; drawCanvas(); renderStatus(); } }),
        colorCtl(stop[1], (v) => { pushUndo(`stopc${i}`); stop[1] = v; drawCanvas(); renderStatus(); }),
        g.stops.length > 2 && h('button', { class: 'btn icon small', title: 'Remove this color', onclick: () => edit(() => g.stops.splice(i, 1)) }, '×')));
    });
    rows.push(row('', h('button', { class: 'btn small', onclick: () => edit(() => g.stops.push([1, g.stops.length ? g.stops[g.stops.length - 1][1] : '#ffffff'])) }, '+ Color')));
  }
  rows.push(row('Corners', numBox(el, 'radius', { min: 0, placeholder: '0' }), h('span', { class: 'faint small' }, 'px rounded')));
  const b = el.border || {};
  rows.push(row('Border', h('input', { type: 'number', class: 'd-num tiny', min: 0, value: el.border ? num(b.width, 1) : '', placeholder: '0', title: 'Width (px)',
    oninput: (e) => { const w = Number(e.target.value) || 0; setProp(el, 'border', w ? Object.assign({ color: '#ffffff' }, el.border, { width: w }) : undefined, 'border'); } }),
  el.border && colorCtl(b.color || '#ffffff', (v) => { pushUndo('borderc'); el.border.color = v; drawCanvas(); renderStatus(); })));
  rows.push(shadowRow(el, 'shadow', 'Shadow'));
  return section('Look', ...rows);
}

function shadowRow(el, key, label) {
  const s = el[key];
  const on = !!s && typeof s === 'object';
  const ctl = [h('label', { class: 'check small' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => { setProp(el, key, e.target.checked ? { x: 0, y: 6, blur: 18, color: 'rgba(0,0,0,.45)' } : undefined); renderInspector(); } }), on ? '' : 'Off')];
  if (on) {
    ctl.push(pair(unit('down'), numBox(s, 'y')), pair(unit('blur'), numBox(s, 'blur', { min: 0 })),
      colorCtl(s.color || 'rgba(0,0,0,.45)', (v) => { pushUndo(`${key}c`); s.color = v; drawCanvas(); renderStatus(); }));
  }
  return row(label, ...ctl);
}

// ---- text, pictures and the rest

/** Put text at the cursor in a box (and fire its input). */
function insertAt(box, text) {
  const a = box.selectionStart ?? box.value.length;
  const b = box.selectionEnd ?? box.value.length;
  box.value = box.value.slice(0, a) + text + box.value.slice(b);
  box.selectionStart = box.selectionEnd = a + text.length;
  box.dispatchEvent(new Event('input'));
  box.focus();
}

function insertMenu(box) {
  const groups = [];
  const fields = fieldsOf(['text', 'textarea', 'number', 'select']);
  if (fields.length) groups.push(['Fields', fields.map((f) => [`{${f.id}}`, f.label || f.id])]);
  for (const f of fieldsOf('team')) groups.push([`${f.label || f.id}`, [[`{${f.id}.name}`, 'Name'], [`{${f.id}.score}`, 'Score'], [`{${f.id}.fouls}`, 'Fouls']]]);
  groups.push(['The game', GAME_TEXT]);
  return h('select', { class: 'd-insert', onchange: (e) => { if (e.target.value) insertAt(box, e.target.value); e.target.value = ''; } },
    h('option', { value: '' }, 'Insert…'),
    groups.map(([label, list]) => h('optgroup', { label }, list.map(([v, l]) => h('option', { value: v }, l)))));
}

/** A field this object's value is published as: `{fieldId}`, alone. */
function publishedField(v) {
  const m = /^\{\s*([a-zA-Z0-9_-]+)\s*\}$/.exec(String(v ?? ''));
  return m ? (D.tpl.fields || []).find((f) => f.id === m[1]) : null;
}

/** Make an object's value something the operator fills in (XPression's "publish"). */
async function publish(el, key, type, suggested, options) {
  const label = await askText('What should the operator see this field as on the Show tab?', suggested || '', { ok: 'Publish' });
  if (!label) return;
  let id = slug(label).replace(/-/g, '_') || 'field';
  const taken = new Set((D.tpl.fields || []).map((f) => f.id));
  for (let n = 2; taken.has(id); n++) id = `${slug(label).replace(/-/g, '_')}_${n}`;
  edit(() => {
    const cur = el[key];
    const field = { id, label, type };
    if (options) field.options = options.map((o) => (Array.isArray(o) ? o.slice() : o));
    if (cur !== undefined && !String(cur).includes('{')) field.default = String(cur);
    else if (cur !== undefined) field.default = String(cur);
    D.tpl.fields = (D.tpl.fields || []).concat(field);
    el[key] = `{${id}}`;
  });
}

function unpublish(el, key, f) {
  edit(() => {
    el[key] = f.default !== undefined ? String(f.default) : '';
    // Drop the field when nothing else uses it.
    const used = JSON.stringify(D.tpl.elements).includes(`{${f.id}`);
    if (!used) D.tpl.fields = D.tpl.fields.filter((x) => x !== f);
  });
}

function publishRow(el, key, type, suggested, options) {
  const f = publishedField(el[key]);
  return f
    ? row('Published', h('span', { class: 'd-pub' }, `“${f.label || f.id}”`), h('button', { class: 'btn small', title: 'Make it fixed again', onclick: () => unpublish(el, key, f) }, 'Unpublish'))
    : row('', h('button', { class: 'btn small', title: 'Let the operator fill this in, on the Show tab', onclick: () => publish(el, key, type, suggested, options) }, 'Publish as a field…'));
}

let systemFonts = null;
async function loadFonts() {
  if (systemFonts) return;
  try {
    systemFonts = await invoke('font_families');
  } catch {
    systemFonts = [];
  }
  const list = document.getElementById('d-fonts');
  if (list) list.replaceChildren(...fontNames().map((f) => h('option', { value: f })));
}

const fontNames = () => [...new Set([...BUILT_IN_FONTS, ...FONTS.map(([v]) => v).filter(Boolean), ...(systemFonts || [])])];

/** A font family box: one that comes with the app, or any font on this computer (type to find it). */
function fontBox(el) {
  loadFonts();
  return h('input', {
    type: 'text', list: 'd-fonts', class: 'd-font', value: el.font || '', placeholder: 'Roboto',
    title: `${BUILT_IN_FONTS.join(', ')} come with the app. Any font installed on the ${HOST} running Quiver works too (${HOST_WINDOWS ? 'install it from Settings → Personalization → Fonts' : 'install it with Font Book'})${WEB ? ', and shows here when it’s installed on this computer too' : ''}.`,
    oninput: (e) => setProp(el, 'font', e.target.value.trim() === '' || e.target.value.trim() === 'Roboto' ? undefined : e.target.value.trim(), 'font'),
  });
}

function textSection(el) {
  const box = h('textarea', { class: 'd-text', rows: el.lines ? 4 : 2, value: el.text ?? '', oninput: (e) => setProp(el, 'text', e.target.value, 'text') });
  return section('Text',
    row('Text', h('div', { class: 'd-col' }, box, h('div', { class: 'row' }, insertMenu(box), h('span', { class: 'faint small' }, 'Data in { } fills in on air')))),
    publishRow(el, 'text', el.lines ? 'textarea' : 'text', el.id || 'Text'),
    row('Font', fontBox(el), pickBox(el, 'weight', [[400, 'Regular'], [500, 'Medium'], [600, 'Semibold'], [700, 'Bold'], [800, 'Extra bold'], [900, 'Black']], { dflt: '700', number: true })),
    row('Size', pair(numBox(el, 'size', { min: 4, placeholder: '16' }), unit('px')), pair(unit('spacing'), numBox(el, 'spacing', { step: 0.01, placeholder: '0' }))),
    row('Color', colorCtl(el.color ?? '#ffffff', (v) => setProp(el, 'color', v, 'color'))),
    row('Align', pickBox(el, 'align', [['left', 'Left'], ['', 'Center'], ['right', 'Right']], { same: { center: '' } }), pickBox(el, 'valign', [['top', 'Top'], ['', 'Middle'], ['bottom', 'Bottom']], { same: { middle: '', center: '' } })),
    row('Letters', pickBox(el, 'case', [['', 'As typed'], ['upper', 'UPPERCASE'], ['lower', 'lowercase']]), checkBox(el, 'italic', 'Italic'), checkBox(el, 'tabular', 'Even digits')),
    row('Too long?', pickBox(el, 'fit', [['', 'Squeeze'], ['shrink', 'Shrink'], ['none', 'Let it run over']]), pair(unit('pad'), numBox(el, 'padding', { min: 0, placeholder: '0' }))),
    row('Lines', checkBox(el, 'lines', 'Several lines', { rerender: true }), el.lines && numBox(el, 'leading', { step: 0.05, placeholder: '1' })),
    shadowRow(el, 'textShadow', 'Text shadow'),
    row('On change', pickBox(el, 'change', [['', 'Nothing'], ['pop', 'Pop'], ['flip', 'Flip'], ['fade', 'Fade']], { rerender: true }),
      el.change && checkBox(el, 'changeUp', 'Only going up'), el.change && checkBox(el, 'flash', 'Shine')));
}

function imageLinks() {
  const out = [['', 'A picture'], ['{game.home.logo}', 'Home logo'], ['{game.away.logo}', 'Away logo']];
  for (const f of fieldsOf('team')) out.push([`{${f.id}.logo}`, `${f.label || f.id} logo`]);
  for (const f of fieldsOf(['image', 'images'])) out.push([`{${f.id}}`, `Field: ${f.label || f.id}`]);
  return out;
}

function imageSection(el) {
  const links = imageLinks();
  const linked = links.some(([v]) => v && v === el.src);
  const name = !linked && el.src ? String(el.src).split('/').pop() : '';
  return section('Picture',
    row('Picture', h('select', { onchange: (e) => { setProp(el, 'src', e.target.value || undefined); renderInspector(); } },
      links.map(([v, l]) => h('option', { value: v, selected: linked ? v === el.src : v === '' }, l)))),
    !linked && row('', h('span', { class: 'faint small d-file' }, name || 'None chosen'), h('button', { class: 'btn small', onclick: async () => {
      try {
        const picked = await invoke('pick_media', { multiple: false });
        if (picked.length) {
          setProp(el, 'src', picked[0]);
          renderInspector();
        }
      } catch (e) {
        toast(errText(e), true);
      }
    } }, 'Choose…')),
    publishRow(el, 'src', 'image', el.id || 'Picture'),
    row('Fit', pickBox(el, 'fit', [['', 'Whole picture'], ['cover', 'Fill the box'], ['fill', 'Stretch']], { same: { contain: '' } })));
}

function shapeSection(el) {
  return section('Shape', row('Shape', pickBox(el, 'shape', [['circle', 'Circle'], ['ellipse', 'Oval'], ['triangle-up', 'Triangle up'], ['triangle-down', 'Triangle down'], ['triangle-left', 'Triangle left'], ['triangle-right', 'Triangle right'], ['diamond', 'Diamond'], ['chevron', 'Chevron'], ['slant', 'Slanted bar'], ['football', 'Football'], ['', 'Rectangle']])));
}

/** A clock or countdown: what it counts, then how its text looks. */
function timerSection(el) {
  const mode = el.mode || 'down';
  const choice = TIMER_MODES.some(([v]) => v === mode) ? mode : '';
  return section('Clock',
    row('Shows', h('select', { onchange: (e) => { setProp(el, 'mode', e.target.value || mode); renderInspector(); } },
      TIMER_MODES.map(([v, l]) => h('option', { value: v, selected: v === choice }, l)),
      !choice && h('option', { value: '', selected: true }, `From a field: ${mode}`))),
    publishRow(el, 'mode', 'select', 'Shows', TIMER_MODES),
    (mode === 'down' || !choice) && row('Minutes', numBox(el, 'minutes', { min: 0, step: 0.5, placeholder: '5' }), unit('from when it goes on air')),
    (mode === 'down' || !choice) && publishRow(el, 'minutes', 'number', 'Minutes'),
    (mode === 'until' || !choice) && row('Until', textBox(el, 'to', { placeholder: '7:00 PM' })),
    (mode === 'until' || !choice) && publishRow(el, 'to', 'text', 'Until'),
    mode !== 'clock' && mode !== 'up' && row('At zero', textBox(el, 'done', { placeholder: '0:00' })),
    mode === 'clock' && row('Format', pickBox(el, 'format', [['', '7:42'], ['h:mm a', '7:42 PM'], ['HH:mm', '19:42'], ['h:mm:ss', '7:42:05']])),
    row('Font', fontBox(el), pickBox(el, 'weight', [[400, 'Regular'], [500, 'Medium'], [600, 'Semibold'], [700, 'Bold'], [800, 'Extra bold'], [900, 'Black']], { dflt: '700', number: true })),
    row('Size', pair(numBox(el, 'size', { min: 4, placeholder: '16' }), unit('px')), pair(unit('spacing'), numBox(el, 'spacing', { step: 0.01, placeholder: '0' }))),
    row('Color', colorCtl(el.color ?? '#ffffff', (v) => setProp(el, 'color', v, 'color'))),
    row('Align', pickBox(el, 'align', [['left', 'Left'], ['', 'Center'], ['right', 'Right']], { same: { center: '' } }), checkBox(el, 'tabular', 'Even digits')),
    shadowRow(el, 'textShadow', 'Text shadow'));
}

function tickerSection(el) {
  const box = h('textarea', { rows: 3, value: el.items ?? '', oninput: (e) => setProp(el, 'items', e.target.value, 'items') });
  return section('Ticker',
    row('Items', h('div', { class: 'd-col' }, box, h('span', { class: 'faint small' }, 'One per line, or a field'))),
    publishRow(el, 'items', 'textarea', 'Ticker items'),
    row('Speed', numBox(el, 'speed', { min: 10, placeholder: '140' }), h('span', { class: 'faint small' }, 'px a second')),
    row('Between', textBox(el, 'separator', { placeholder: '•' }), numBox(el, 'gap', { min: 0, placeholder: '36' })),
    row('Font', fontBox(el), pickBox(el, 'weight', [[400, 'Regular'], [700, 'Bold'], [800, 'Extra bold'], [900, 'Black']], { dflt: '700', number: true })),
    row('Size', numBox(el, 'size', { min: 4, placeholder: '16' }), pickBox(el, 'case', [['', 'As typed'], ['upper', 'UPPERCASE']])),
    row('Color', colorCtl(el.color ?? '#ffffff', (v) => setProp(el, 'color', v, 'color'))));
}

function rotatorSection(el) {
  const box = h('textarea', { rows: 3, value: el.items ?? '', oninput: (e) => setProp(el, 'items', e.target.value, 'items') });
  const caps = el.kind === 'text' && h('textarea', { rows: 2, value: el.captions ?? '', placeholder: 'Optional', oninput: (e) => setProp(el, 'captions', e.target.value || undefined, 'captions') });
  return section('Rotator',
    row('Shows', pickBox(el, 'kind', [['', 'Pictures'], ['text', 'Text']], { dflt: 'image', rerender: true })),
    row('Items', h('div', { class: 'd-col' }, box, h('span', { class: 'faint small' }, 'One per line, or a field'))),
    publishRow(el, 'items', el.kind === 'text' ? 'textarea' : 'images', el.kind === 'text' ? 'Lines' : 'Sponsors'),
    caps && row('Captions', h('div', { class: 'd-col' }, caps, h('span', { class: 'faint small' }, 'Small text over each item, one per line in the same order'))),
    row('Each for', numBox(el, 'seconds', { min: 1, placeholder: '6' }), h('span', { class: 'faint small' }, 'seconds')),
    row('Change', pickBox(el, 'transition', PRESETS.filter(([v]) => v), { dflt: 'fade' })),
    el.kind === 'text' && row('Font', fontBox(el), pickBox(el, 'weight', [[400, 'Regular'], [700, 'Bold'], [800, 'Extra bold'], [900, 'Black']], { dflt: '700', number: true })),
    el.kind === 'text' && row('Size', numBox(el, 'size', { min: 4, placeholder: '16' }), pickBox(el, 'case', [['', 'As typed'], ['upper', 'UPPERCASE']])),
    el.kind === 'text' && row('Color', colorCtl(el.color ?? '#ffffff', (v) => setProp(el, 'color', v, 'color'))),
    el.kind === 'text' && row('Align', pickBox(el, 'align', [['left', 'Left'], ['', 'Center'], ['right', 'Right']], { same: { center: '' } })));
}

/** In, out and looping animation. */
function animSection(el, isScene) {
  const animRow = (key, label) => {
    const a = el[key];
    const spec = typeof a === 'string' ? { preset: a } : a || {};
    // From what it is now: a box changed a moment ago (the time, then the wait) has already changed it.
    const set = (patch) => {
      const now = el[key];
      const next = Object.assign({}, typeof now === 'string' ? { preset: now } : now || {}, patch);
      if (!next.preset && !next.keyframes && !next.from) return setProp(el, key, undefined, `anim:${key}`);
      for (const k of Object.keys(next)) if (next[k] === undefined || next[k] === '') delete next[k];
      setProp(el, key, next, `anim:${key}`);
    };
    const custom = spec.keyframes || spec.from || spec.to;
    return row(label,
      custom ? h('span', { class: 'faint small' }, 'Custom') : h('select', { onchange: (e) => { set({ preset: e.target.value || undefined }); renderInspector(); } },
        (key === 'out' ? [['', isScene ? 'The in, backwards' : 'With the scene']].concat(PRESETS.slice(1)) : PRESETS).map(([v, l]) => h('option', { value: v, selected: v === (spec.preset || '') }, l))),
      (spec.preset || custom) && pair(
        h('input', { type: 'number', class: 'd-num tiny', min: 0, step: 50, value: spec.duration ?? '', placeholder: key === 'out' ? '400' : '550', title: 'How long (ms)', oninput: (e) => set({ duration: e.target.value === '' ? undefined : Number(e.target.value) }) }),
        unit('ms,')),
      (spec.preset || custom) && pair(
        unit('after'),
        h('input', { type: 'number', class: 'd-num tiny', min: 0, step: 50, value: spec.delay ?? '', placeholder: '0', title: 'Wait before it starts (ms)', oninput: (e) => set({ delay: e.target.value === '' ? undefined : Number(e.target.value) }) }),
        unit('ms')));
  };
  const rows = [animRow('in', 'On'), animRow('out', 'Off')];
  if (!isScene) {
    const loopKey = Object.keys(LOOPS).find((k) => k && JSON.stringify(LOOPS[k]) === JSON.stringify(el.loop)) || (el.loop ? 'custom' : '');
    rows.push(row('While on', h('select', { onchange: (e) => setProp(el, 'loop', e.target.value ? clone(LOOPS[e.target.value]) : undefined) },
      [['', 'Stays still'], ['pulse', 'Pulses'], ['breathe', 'Breathes'], ['spin', 'Spins']].concat(loopKey === 'custom' ? [['custom', 'Custom']] : []).map(([v, l]) => h('option', { value: v, selected: v === loopKey }, l)))));
  }
  return section(isScene ? 'Scene animation' : 'Animation', ...rows);
}

function showWhenRow(el) {
  const opts = [['', 'Always']];
  for (const f of D.tpl.fields || []) opts.push([`{${f.id}}`, `${f.label || f.id} has something`]);
  opts.push(...SHOW_WHEN);
  const known = opts.some(([v]) => v === (el.show ?? ''));
  return row('Shown', h('select', { onchange: (e) => { setProp(el, 'show', e.target.value === 'custom' ? '{}' : e.target.value || undefined); renderInspector(); } },
    opts.concat([['custom', 'When…']]).map(([v, l]) => h('option', { value: v, selected: known ? v === (el.show ?? '') : v === 'custom' }, l))),
  !known && h('input', { type: 'text', class: 'd-expr', value: el.show ?? '', placeholder: '{field}', oninput: (e) => setProp(el, 'show', e.target.value || undefined, 'show') }));
}

function geometrySection(el) {
  D.geo = {};
  const box = (key, opts) => (D.geo[key] = numBox(el, key, opts));
  return section('Position',
    row('Across, down', box('x'), box('y')),
    row('Width, height', box('w', { min: 1, placeholder: 'auto' }), box('h', { min: 1, placeholder: 'auto' })),
    row('Turn', numBox(el, 'rotate', { placeholder: '0' }), h('span', { class: 'faint small' }, 'degrees')),
    row('Opacity', h('input', {
      type: 'number', class: 'd-num', min: 0, max: 100, value: el.opacity === undefined ? '' : Math.round(num(el.opacity, 1) * 100), placeholder: '100',
      oninput: (e) => setProp(el, 'opacity', e.target.value === '' ? undefined : Math.max(0, Math.min(100, Number(e.target.value))) / 100, 'opacity'),
    }), h('span', { class: 'faint small' }, '%')),
    row('Line up', alignButtons()),
    showWhenRow(el),
    isGroup(el) && row('', checkBox(el, 'clip', 'Hide what’s outside the group')));
}

function alignButtons() {
  return h('span', { class: 'd-align' },
    [['left', '⇤', 'Left'], ['center', '↔', 'Center across'], ['right', '⇥', 'Right'], ['top', '⤒', 'Top'], ['middle', '↕', 'Middle'], ['bottom', '⤓', 'Bottom']]
      .map(([how, icon, title]) => h('button', { class: 'btn icon small', title: D.sel.length > 1 ? `${title} (with each other)` : `${title} of the frame`, onclick: () => align(how) }, icon)),
    D.sel.length > 2 && [h('button', { class: 'btn small', title: 'Even spaces across', onclick: () => align('across') }, '⋯'), h('button', { class: 'btn small', title: 'Even spaces down', onclick: () => align('down') }, '⋮')]);
}

/** Keep the position boxes in step with a drag on the canvas. */
function renderInspectorGeometry() {
  if (!D.geo || D.sel.length !== 1) return;
  const el = at(unkey(D.sel[0]));
  if (!el) return;
  for (const [k, input] of Object.entries(D.geo)) {
    if (document.activeElement !== input && typeof el[k] !== 'string') input.value = el[k] === undefined ? '' : el[k];
  }
}

function sceneSection() {
  const t = D.tpl;
  const o = (D.origins && D.origins[D.tplId]) || 'built-in';
  return [
    section('Scene',
      row('Name', h('input', { type: 'text', value: t.name || '', oninput: (e) => { setProp(t, 'name', e.target.value, 'name'); renderScenes(); D.title.textContent = t.name; } })),
      row('Kind', pickBox(t, 'category', SCENE_CATS, { dflt: 'other' })),
      row('Goes on', pickBox(t, 'layer', ((S && S.show && S.show.layers) || []).map((l) => [l.id, l.name]), { dflt: 'lower-third' })),
      row('About', h('textarea', { rows: 2, value: t.description || '', oninput: (e) => setProp(t, 'description', e.target.value, 'description') })),
      row('Grows from', originBox(0), originBox(1), h('button', { class: 'btn small', title: 'Where the scene grows and shrinks from when a graphic is resized: the middle of its objects', onclick: () => centerOrigin() }, 'Middle of the objects')),
      !D.isNew && row('', o === 'built-in'
        ? h('span', { class: 'faint small' }, 'Comes with the app. Saving keeps your version; you can always go back to the original.')
        : h('button', { class: 'btn danger small', onclick: () => deleteScene() }, o === 'changed' ? 'Go back to the original' : 'Delete this scene'))),
    animSection(t, true),
    fieldsSection(),
  ];
}

function originBox(i) {
  const o = D.tpl.origin || [W / 2, H / 2];
  return h('input', { type: 'number', class: 'd-num', value: o[i], title: i ? 'Down' : 'Across', oninput: (e) => {
    pushUndo('origin');
    const v = (D.tpl.origin = (D.tpl.origin || [W / 2, H / 2]).slice());
    v[i] = Math.round(Number(e.target.value) || 0);
    renderStatus();
  } });
}

function centerOrigin() {
  const b = union([...D.boxes.values()].filter((x) => x.w < W || x.h < H));
  if (!b) return;
  edit(() => { D.tpl.origin = [Math.round(b.x + b.w / 2), Math.round(b.y + b.h / 2)]; });
}

function fieldsSection() {
  const t = D.tpl;
  t.fields = t.fields || [];
  const rows = t.fields.map((f, i) => h('div', { class: 'd-field' },
    h('div', { class: 'row' },
      h('input', { type: 'text', value: f.label || '', placeholder: f.id, title: `Shown to the operator. In the scene: {${f.id}}`, oninput: (e) => { setProp(f, 'label', e.target.value, `flabel${i}`); } }),
      h('select', { onchange: (e) => { setProp(f, 'type', e.target.value === 'text' ? 'text' : e.target.value); renderInspector(); } }, FIELD_TYPES.map(([v, l]) => h('option', { value: v, selected: v === (f.type || 'text') }, l))),
      h('button', { class: 'btn icon small', title: 'Up', disabled: i === 0, onclick: () => edit(() => { t.fields.splice(i - 1, 0, t.fields.splice(i, 1)[0]); }) }, '↑'),
      h('button', { class: 'btn icon small', title: 'Remove', onclick: async () => {
        if (JSON.stringify(t.elements).includes(`{${f.id}`) && !(await ask(`Objects in the scene use “${f.label || f.id}”. Remove it anyway?`, { ok: 'Remove', danger: true }))) return;
        edit(() => t.fields.splice(i, 1));
      } }, '×')),
    h('div', { class: 'row' },
      h('code', { class: 'small', title: 'Use this in text: it fills in on air' }, `{${f.id}}`),
      f.type === 'select'
        ? h('input', { type: 'text', placeholder: 'Choices, with commas', value: (f.options || []).map((o) => (Array.isArray(o) ? o[0] : o)).join(', '), oninput: (e) => setProp(f, 'options', e.target.value.split(',').map((x) => x.trim()).filter(Boolean), `fopt${i}`) })
        : f.type === 'team'
          ? pickBox(f, 'default', [['home', 'Home'], ['away', 'Away']], { dflt: 'home' })
          : f.type === 'color'
            ? colorCtl(f.default || '#ffffff', (v) => setProp(f, 'default', v, `fdef${i}`))
            : f.type === 'toggle'
              ? pickBox(f, 'default', [['true', 'On'], ['', 'Off']])
              : h('input', { type: 'text', placeholder: 'Sample (the default)', value: f.default ?? '', oninput: (e) => setProp(f, 'default', e.target.value === '' ? undefined : e.target.value, `fdef${i}`) }))));
  return section('Published fields',
    h('div', { class: 'faint small', style: { marginBottom: '6px' } }, 'What the operator fills in for each graphic, on the Show tab. The sample is what new graphics start with.'),
    ...rows,
    row('', h('button', { class: 'btn small', onclick: async () => {
      const label = await askText('Name of the field (what the operator sees)', 'Text', { ok: 'Add' });
      if (!label) return;
      let id = slug(label).replace(/-/g, '_') || 'field';
      const taken = new Set(t.fields.map((f) => f.id));
      for (let n = 2; taken.has(id); n++) id = `${slug(label).replace(/-/g, '_')}_${n}`;
      edit(() => t.fields.push({ id, label, type: 'text', default: '' }));
    } }, '+ Field')));
}

function renderInspector() {
  if (!D || !D.tpl) return;
  D.geo = null;
  if (!D.sel.length) {
    D.insp.replaceChildren(...sceneSection());
    return;
  }
  if (D.sel.length > 1) {
    D.insp.replaceChildren(section(`${D.sel.length} objects`,
      row('Line up', alignButtons()),
      row('', h('button', { class: 'btn small', title: '⌘G', onclick: groupSelection }, 'Group'), h('button', { class: 'btn small', title: '⌘D', onclick: () => duplicateSelection() }, 'Duplicate'), h('button', { class: 'btn small danger', title: 'Delete', onclick: deleteSelection }, 'Delete'))));
    return;
  }
  const path = unkey(D.sel[0]);
  const el = at(path);
  if (!el) return;
  const type = el.type || 'group';
  const kind = OBJECTS[type] || OBJECTS.group;
  const head = h('div', { class: 'd-insp-head' },
    h('span', { class: 'd-icon big' }, kind.icon),
    h('input', { type: 'text', class: 'd-objname', value: el.id || '', placeholder: kind.label, title: 'Name (only for you)', oninput: (e) => setProp(el, 'id', slug(e.target.value) || undefined, 'id') }),
    h('button', { class: 'btn icon small', title: 'Bring forward (⌘])', onclick: () => restack(1) }, '↑'),
    h('button', { class: 'btn icon small', title: 'Send back (⌘[)', onclick: () => restack(-1) }, '↓'),
    h('button', { class: 'btn icon small', title: 'Duplicate (⌘D)', onclick: () => duplicateSelection() }, '⧉'),
    isGroup(el) && h('button', { class: 'btn icon small', title: 'Ungroup (⇧⌘G)', onclick: ungroupSelection }, '⊟'),
    h('button', { class: 'btn icon small danger', title: 'Delete', onclick: deleteSelection }, '×'));
  const parts = [head, geometrySection(el)];
  if (type === 'text') parts.push(textSection(el));
  if (type === 'image') parts.push(imageSection(el));
  if (type === 'shape') parts.push(shapeSection(el));
  if (type === 'ticker') parts.push(tickerSection(el));
  if (type === 'rotator') parts.push(rotatorSection(el));
  if (type === 'timer') parts.push(timerSection(el));
  if (type !== 'image' && type !== 'rotator') parts.push(fillSection(el));
  parts.push(animSection(el, false));
  D.insp.replaceChildren(...parts);
}

// ---- the scene director: each object's animation on and off, in time -------------------------------
//
// Like XPression's Scene Director: one row per object, the "on" animations
// on the left, a pause while the graphic is on air, the "off" animations on
// the right. Drag a bar to change when it starts, its ends to change how long
// it takes; double-click an empty spot to add one there; drag along the
// ruler to scrub the canvas through the animation.

const ROW = 24;

/** An animation's timing as the runtime plays it, or null. */
function phaseSpec(obj, phase, isScene) {
  let a = obj[phase];
  let implied = false;
  if (phase === 'out' && !a) {
    if (!isScene || !obj.in) return null;
    a = obj.in; // the scene goes off the way it came on, backwards
    implied = true;
  }
  if (!a) return null;
  if (typeof a === 'string') a = { preset: a };
  if (a.preset === 'none' || (!a.preset && !a.keyframes && !a.from && !a.to)) return null;
  return { delay: num(a.delay), duration: num(a.duration, phase === 'out' ? 400 : 550), preset: a.preset || 'custom', implied };
}

function directorRows() {
  const rows = [{ key: 'scene', label: 'Whole scene', obj: D.tpl, scene: true, depth: 0 }];
  const rec = (list, base, depth) => {
    for (let i = list.length - 1; i >= 0; i--) {
      const el = list[i];
      const path = base.concat(i);
      rows.push({ key: pkey(path), label: objName(el), obj: el, depth, icon: (OBJECTS[el.type || 'group'] || OBJECTS.group).icon });
      if (isGroup(el)) rec(el.children || [], path, depth + 1);
    }
  };
  rec(D.tpl.elements, [], 0);
  return rows;
}

function presetName(p) {
  return (PRESETS.find(([v]) => v === p) || [p, p === 'custom' ? 'Custom' : p])[1];
}

function renderDirector() {
  if (!D || !D.tpl || !D.director) return;
  if (D.dirClosed) {
    D.director.classList.add('closed');
    D.dirBody.replaceChildren();
    return;
  }
  D.director.classList.remove('closed');
  const rows = directorRows();
  const longest = (phase) => Math.max(1000, ...rows.map((r) => {
    const s = phaseSpec(r.obj, phase, r.scene);
    return s ? s.delay + s.duration : 0;
  }));
  // A little room past the last animation, in whole quarter seconds.
  D.dirMax = { in: Math.ceil((longest('in') * 1.2) / 250) * 250, out: Math.ceil((longest('out') * 1.2) / 250) * 250 };
  const ruler = (phase) => {
    const max = D.dirMax[phase];
    const ticks = [];
    for (let t = 0; t <= max; t += 250) {
      ticks.push(h('span', { class: `d-tick${t % 1000 === 0 ? ' major' : ''}`, style: { left: `${(t / max) * 100}%` } }, t % 500 === 0 ? `${(t / 1000).toFixed(1)}s` : ''));
    }
    return h('div', { class: 'd-ruler', title: 'Drag to scrub the canvas through the animation', onmousedown: (e) => rulerDown(e, phase) }, ticks);
  };
  const names = [h('div', { class: 'd-dir-corner' })];
  const lanes = { in: [ruler('in')], out: [ruler('out')] };
  for (const r of rows) {
    const sel = !r.scene && D.sel.includes(r.key);
    names.push(h('div', {
      class: `d-dir-name${sel ? ' sel' : ''}${r.scene ? ' scene' : ''}`,
      style: { paddingLeft: `${6 + r.depth * 12}px` },
      onclick: () => (r.scene ? select([]) : select([r.key])),
    }, r.icon && h('span', { class: 'd-icon' }, r.icon), h('span', { class: 'd-name' }, r.label)));
    for (const phase of ['in', 'out']) {
      const s = phaseSpec(r.obj, phase, r.scene);
      const max = D.dirMax[phase];
      const lane = h('div', {
        class: `d-lane${sel ? ' sel' : ''}${r.scene ? ' scene' : ''}`,
        title: s ? '' : 'Double-click to add an animation here',
        ondblclick: (e) => { if (e.target === lane) laneAdd(e, r, phase); },
      });
      if (s) {
        lane.append(h('div', {
          class: `d-bar ${phase}${s.implied ? ' implied' : ''}`,
          style: { left: `${(s.delay / max) * 100}%`, width: `${Math.max(0.5, (s.duration / max) * 100)}%` },
          title: `${presetName(s.preset)}: ${s.duration} ms${s.delay ? `, after ${s.delay} ms` : ''}${s.implied ? ' (the on animation, backwards)' : ''}`,
          onmousedown: (e) => barDown(e, r, phase),
          ondblclick: () => { if (!r.scene) select([r.key]); else select([]); },
        }, h('span', { class: 'd-bar-label' }, presetName(s.preset)), h('span', { class: 'd-grip l' }), h('span', { class: 'd-grip r' })));
      }
      lanes[phase].push(lane);
    }
  }
  const head = (phase) => D.playhead && D.playhead.phase === phase
    ? h('div', { class: 'd-playhead', style: { left: `${(D.playhead.t / D.dirMax[phase]) * 100}%` } })
    : null;
  D.dirBody.replaceChildren(h('div', { class: 'd-dir-grid' },
    h('div', { class: 'd-dir-names' }, names),
    h('div', { class: 'd-dir-col in' }, lanes.in, head('in')),
    h('div', { class: 'd-dir-pause', title: 'The graphic waits here while it’s on air' }, h('span', {}, 'ON AIR')),
    h('div', { class: 'd-dir-col out' }, lanes.out, head('out'))));
  D.dirTime.textContent = D.playhead ? `${D.playhead.phase === 'in' ? 'On' : 'Off'} ${(D.playhead.t / 1000).toFixed(2)} s` : '';
}

/** Where a mouse x falls in a phase's lanes, in ms. */
function laneTime(phase, clientX) {
  const col = D.dirBody.querySelector(`.d-dir-col.${phase}`);
  const r = col.getBoundingClientRect();
  return Math.max(0, Math.min(1, (clientX - r.left) / r.width)) * D.dirMax[phase];
}

const snapMs = (t, fine) => Math.max(0, Math.round(t / (fine ? 10 : 50)) * (fine ? 10 : 50));

function laneAdd(e, r, phase) {
  dropFocus();
  const t = snapMs(laneTime(phase, e.clientX), e.altKey);
  edit(() => {
    r.obj[phase] = phase === 'in' ? { preset: 'fade', duration: 400, delay: t } : { preset: 'fade', duration: 300, delay: t };
    if (!r.scene) D.sel = [r.key];
  });
}

/** An animation as an object we can change (a preset name becomes { preset }). */
function animObject(obj, phase, scene) {
  let a = obj[phase];
  if (!a && phase === 'out' && scene && obj.in) a = clone(typeof obj.in === 'string' ? { preset: obj.in } : obj.in);
  if (typeof a === 'string') a = { preset: a };
  obj[phase] = a;
  return a;
}

function barDown(e, r, phase) {
  if (e.button !== 0) return;
  e.preventDefault();
  e.stopPropagation();
  dropFocus();
  if (!r.scene && !D.sel.includes(r.key)) select([r.key]);
  const grip = e.target.classList.contains('d-grip') ? (e.target.classList.contains('l') ? 'start' : 'end') : 'move';
  const s = phaseSpec(r.obj, phase, r.scene);
  const col = D.dirBody.querySelector(`.d-dir-col.${phase}`);
  const msPerPx = D.dirMax[phase] / col.getBoundingClientRect().width;
  const start = { x: e.clientX, delay: s.delay, duration: s.duration };
  let moved = false;
  const move = (ev) => {
    const dms = (ev.clientX - start.x) * msPerPx;
    if (!moved && Math.abs(ev.clientX - start.x) < 3) return;
    if (!moved) {
      pushUndo();
      moved = true;
    }
    const a = animObject(r.obj, phase, r.scene);
    const end = start.delay + start.duration;
    if (grip === 'move') a.delay = snapMs(start.delay + dms, ev.altKey);
    else if (grip === 'end') a.duration = Math.max(50, snapMs(start.duration + dms, ev.altKey));
    else {
      const d = Math.min(end - 50, snapMs(start.delay + dms, ev.altKey));
      a.delay = d;
      a.duration = end - d;
    }
    if (!a.delay) delete a.delay;
    renderDirector();
    renderStatus();
  };
  const up = () => {
    window.removeEventListener('mousemove', move);
    window.removeEventListener('mouseup', up);
    if (moved) {
      D.undoTag = null;
      renderInspector();
    }
  };
  window.addEventListener('mousemove', move);
  window.addEventListener('mouseup', up);
}

// ---- scrubbing and playing ------------------------------------------------------------------------

/** Show the scene `t` ms into its on (or off) animation, held still. */
function scrubTo(phase, t) {
  const key = JSON.stringify(D.tpl);
  if (!D.scrub || D.scrub.phase !== phase || D.scrub.key !== key) {
    stopPlaying();
    D.stage.clear();
    const g = new OGFX.Graphic(D.stage, D.stage.layerEls.get('design'), D.tpl, { serial: -1, template: DKEY, fields: sampleFields() }, { showAll: D.showHidden });
    D.stage.live.set('design', g);
    D.graphic = g;
    if (phase === 'in') g.animateIn();
    else g.animateOut();
    const anims = g.root.getAnimations ? g.root.getAnimations({ subtree: true }) : [];
    for (const a of anims) a.pause();
    D.scrub = { phase, key, anims };
    D.overlay.classList.add('playing');
  }
  for (const a of D.scrub.anims) a.currentTime = t;
  D.playhead = { phase, t };
  renderDirector();
}

function endScrub() {
  if (!D.scrub && !D.playing) return;
  stopPlaying();
  D.scrub = null;
  D.overlay.classList.remove('playing');
}

function rulerDown(e, phase) {
  if (e.button !== 0) return;
  e.preventDefault();
  dropFocus();
  const go = (ev) => scrubTo(phase, laneTime(phase, ev.clientX));
  go(e);
  const up = () => {
    window.removeEventListener('mousemove', go);
    window.removeEventListener('mouseup', up);
  };
  window.addEventListener('mousemove', go);
  window.addEventListener('mouseup', up);
}

function stopPlaying() {
  if (D.playing) {
    cancelAnimationFrame(D.playing.raf);
    clearTimeout(D.playing.timer);
    D.playing = null;
  }
}

/** Play the scene's animation on or off, with the playhead following. */
function playScene(phase) {
  if (!D.tpl) return;
  endScrub();
  D.stage.clear();
  const g = new OGFX.Graphic(D.stage, D.stage.layerEls.get('design') || D.host, D.tpl, { serial: -1, template: DKEY, fields: sampleFields() }, { showAll: D.showHidden });
  D.stage.live.set('design', g);
  D.graphic = g;
  D.overlay.classList.add('playing');
  const started = performance.now();
  const total = phase === 'in' ? g.animateIn() : Math.max(...directorRows().map((r) => {
    const s = phaseSpec(r.obj, 'out', r.scene);
    return s ? s.delay + s.duration : 0;
  }), 0);
  if (phase === 'out') g.animateOut();
  const tick = () => {
    const t = performance.now() - started;
    D.playhead = { phase, t: Math.min(t, total) };
    renderDirector();
    if (t < total && D.playing) D.playing.raf = requestAnimationFrame(tick);
  };
  D.playing = { raf: requestAnimationFrame(tick), timer: setTimeout(() => {
    D.playing = null;
    D.overlay.classList.remove('playing');
    D.playhead = null;
    drawCanvas();
    renderDirector();
  }, total + 700) };
}
