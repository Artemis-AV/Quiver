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

const CATEGORIES = [
  ['scorebug', 'Scorebugs'],
  ['lower-third', 'Lower thirds'],
  ['fullscreen', 'Full screens'],
  ['ticker', 'Tickers'],
  ['bug', 'Corner bugs'],
];

async function loadTemplates() {
  try {
    TPL = await invoke('graphics');
  } catch (e) {
    TPL = TPL || {};
  }
}

const showState = () => (S && S.show) || { rundown: [], buttons: [], live: {}, layers: [], cue: '' };
const tplName = (id) => (TPL && TPL[id] && TPL[id].name) || id;
const layerName = (id) => (showState().layers.find((l) => l.id === id) || {}).name || id;
const layerIds = () => showState().layers.map((l) => l.id);
const showAct = (action) => call('show', { action }).catch(() => {});
const newId = () => Array.from(crypto.getRandomValues(new Uint8Array(6)), (b) => b.toString(16).padStart(2, '0')).join('');

function mediaUrl(name) {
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

const allItems = () => [showState().scorebug, ...showState().rundown, ...showState().buttons].filter(Boolean);
const findItem = (id) => allItems().find((g) => g.id === id);
const liveOn = (id) => Object.entries(showState().live).find(([, l]) => l.id === id)?.[0];

// ---- the tab ----------------------------------------------------------------------------

function buildShow() {
  const page = document.getElementById('tab-show');
  const pvwBox = h('div', { class: 'monitor' });
  const pgmBox = h('div', { class: 'monitor' });
  const pvwLabel = h('div', { class: 'mon-label' });
  const take = h('button', { class: 'btn take', title: 'Put the next graphic on air (Space)', onclick: () => showAct({ type: 'take' }) }, 'Take');
  const strip = h('div', { class: 'onair-strip' });
  const rundown = h('div', { class: 'rundown' });
  const buttons = h('div', { class: 'gbuttons' });
  page.replaceChildren(
    h('div', { class: 'show' },
      h('div', { class: 'monitors' },
        h('div', { class: 'mon' }, h('div', { class: 'mon-head' }, h('span', { class: 'mon-tag pvw' }, 'Preview'), pvwLabel), pvwBox),
        h('div', { class: 'mon' }, h('div', { class: 'mon-head' }, h('span', { class: 'mon-tag pgm' }, 'Program'), h('span', { class: 'faint small' }, 'What the outputs show')), pgmBox)),
      h('div', { class: 'show-bar' }, take,
        h('button', { class: 'btn', title: 'Take every graphic off air', onclick: () => showAct({ type: 'clear-all' }) }, 'Clear all'),
        strip),
      h('div', { class: 'show-lists' },
        h('div', { class: 'card' },
          h('div', { class: 'row', style: { marginBottom: '8px' } }, h('h2', { style: { margin: 0 } }, 'Rundown'), h('span', { class: 'faint small' }, 'Take puts the highlighted one on air, then moves down.'), h('span', { class: 'grow' }),
            h('button', { class: 'btn', onclick: () => openEditor(null, 'rundown') }, '+ Add')),
          rundown),
        h('div', { class: 'card' },
          h('div', { class: 'row', style: { marginBottom: '8px' } }, h('h2', { style: { margin: 0 } }, 'Buttons'), h('span', { class: 'faint small' }, 'On and off with a click.'), h('span', { class: 'grow' }),
            h('button', { class: 'btn', onclick: () => openEditor(null, 'buttons') }, '+ Add')),
          buttons))));
  const pgm = new OGFX.Stage(pgmBox, { media: mediaUrl });
  const pvw = new OGFX.Stage(pvwBox, { media: mediaUrl });
  SH = { pvwBox, pgmBox, pvwLabel, take, strip, rundown, buttons, pgm, pvw };
  SHOW_SIG = {};
  if (gfxEvents) {
    gfxEvents.close();
    gfxEvents = null;
  }
}

/** Follow the graphics for the program monitor (and the game's numbers). */
function followGraphics() {
  const g = S && S.graphics;
  if (!g || !SH) return;
  const url = `${g.base}/gfx/events?t=${g.token}`;
  if (gfxEvents && gfxEvents.url === url && gfxEvents.readyState !== 2) return;
  if (gfxEvents) gfxEvents.close();
  gfxEvents = OGFX.connect(url, SH.pgm, (msg) => {
    if (msg.context) {
      gfxContext = msg.context;
      if (SH) SH.pvw.setContext(gfxContext);
      if (editor) editor.preview.setContext(gfxContext);
    }
    if (msg.templates) TPL = Object.assign(TPL || {}, msg.templates);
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
  if (sig('preview', [st.cue, st.rundown.find((g) => g.id === st.cue)])) renderPreview();
  if (sig('rundown', [st.rundown, st.cue, st.live])) renderRundown();
  if (sig('buttons', [st.scorebug, st.buttons, st.live])) renderButtons();
  if (sig('strip', [st.live, st.layers])) renderStrip();
  SH.take.disabled = !st.cue;
}

function renderPreview() {
  const st = showState();
  const g = st.rundown.find((x) => x.id === st.cue);
  SH.pvw.templates = TPL;
  SH.pvw.context = gfxContext;
  SH.pvwLabel.replaceChildren(g ? h('span', { class: 'small' }, `Next: ${itemLabel(g)}`) : h('span', { class: 'faint small' }, 'The rundown is empty'));
  SH.pvw.setProgram({ layers: layerIds(), live: g ? { [g.layer]: Object.assign({}, g, { serial: `${g.id}:${g.template}:${g.layer}` }) } : {} }, { instant: true });
}

function renderRundown() {
  const st = showState();
  const rows = st.rundown.map((g, i) => {
    const on = liveOn(g.id);
    return h('div', {
      class: `rrow${g.id === st.cue ? ' cue' : ''}${on ? ' live' : ''}`,
      onclick: () => showAct({ type: 'cue', item: g.id }),
      ondblclick: () => showAct({ type: 'take', item: g.id }),
      title: 'Click to put it next; double-click to take it now',
    },
    h('span', { class: 'rnum' }, String(i + 1)),
    h('span', { class: 'rname' }, itemLabel(g), h('span', { class: 'faint small' }, ` ${tplName(g.template)}`)),
    on ? h('span', { class: 'badge live' }, 'ON AIR') : h('span', { class: 'faint small' }, layerName(g.layer)),
    h('span', { class: 'ractions' },
      h('button', { class: 'btn icon', title: 'Up', disabled: i === 0, onclick: (e) => { e.stopPropagation(); showAct({ type: 'move', item: g.id, to: i - 1 }); } }, '↑'),
      h('button', { class: 'btn icon', title: 'Down', disabled: i === st.rundown.length - 1, onclick: (e) => { e.stopPropagation(); showAct({ type: 'move', item: g.id, to: i + 1 }); } }, '↓'),
      h('button', { class: 'btn icon', title: 'Edit', onclick: (e) => { e.stopPropagation(); openEditor(g, 'rundown'); } }, '✎'),
      on
        ? h('button', { class: 'btn', onclick: (e) => { e.stopPropagation(); showAct({ type: 'clear', layer: on }); } }, 'Clear')
        : h('button', { class: 'btn', onclick: (e) => { e.stopPropagation(); showAct({ type: 'take', item: g.id }); } }, 'Take')));
  });
  SH.rundown.replaceChildren(...(rows.length ? rows : [h('div', { class: 'empty-list' }, 'Add lower thirds, score cards and anything else you’ll take during the game, in order.')]));
}

function renderButtons() {
  const st = showState();
  const button = (g, editable) => {
    const on = !!liveOn(g.id);
    return h('div', { class: `gbutton${on ? ' on' : ''}` },
      h('button', { class: 'gmain', onclick: () => showAct({ type: 'toggle', item: g.id }), title: on ? 'On air: click to take it off' : 'Click to put it on air' },
        h('span', { class: 'glabel' }, itemLabel(g)),
        h('span', { class: 'gsub' }, on ? 'On air' : tplName(g.template))),
      editable
        ? h('button', { class: 'gedit', title: 'Edit', onclick: () => openEditor(g, 'buttons') }, '✎')
        : h('button', { class: 'gedit', title: 'Its look and position are on the Game tab', onclick: () => showTab('game') }, '⚙'));
  };
  SH.buttons.replaceChildren(button(st.scorebug, false), ...st.buttons.map((g) => button(g, true)));
}

function renderStrip() {
  const st = showState();
  SH.strip.replaceChildren(...st.layers.map((l) => {
    const live = st.live[l.id];
    const g = live && findItem(live.id);
    return h('span', { class: `lchip${live ? ' on' : ''}`, title: live ? `${l.name}: ${g ? itemLabel(g) : tplName(live.template)}` : `${l.name}: nothing on air` },
      h('span', { class: `dot ${live ? 'live' : ''}` }),
      h('span', {}, l.name),
      live && h('button', { class: 'x', title: `Clear the ${l.name.toLowerCase()}`, onclick: () => showAct({ type: 'clear', layer: l.id }) }, '×'));
  }));
}

// Space takes the next graphic, whatever button has focus (but not while typing).
document.addEventListener('keydown', (e) => {
  if (e.code !== 'Space' || tab !== 'show' || editor) return;
  const t = e.target;
  if (t && t.closest && t.closest('input, textarea, select, [contenteditable]')) return;
  e.preventDefault();
  if (!e.repeat && showState().cue) showAct({ type: 'take' });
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
  const g = item ? structuredClone(item) : { id: newId(), name: '', template: '', layer: 'lower-third', fields: {}, hold: 0, x: 0, y: 0, scale: 100 };
  const overlay = h('div', { class: 'modal', onclick: (e) => { if (e.target === overlay) closeEditor(); } });
  const box = h('div', { class: 'modal-box editor' });
  overlay.append(box);
  document.body.append(overlay);
  const previewBox = h('div', { class: 'monitor' });
  const preview = new OGFX.Stage(previewBox, { media: mediaUrl, context: gfxContext });
  editor = { g, list, isNew, overlay, box, preview, previewBox, picking: isNew, thumbs: [] };
  renderEditor();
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
  if (ed.picking) return renderPicker();
  const t = TPL[g.template];
  const save = async (andTake) => {
    try {
      await invoke('show', { action: { type: 'save', item: g, list: ed.list } });
      if (andTake) await invoke('show', { action: { type: 'take', item: g.id } });
      closeEditor();
      refresh();
    } catch (e) {
      toast(errText(e), true);
    }
  };
  const changed = () => renderEditorPreview();
  const form = h('div', { class: 'form' },
    h('div', { class: 'field' }, h('label', {}, 'Name'),
      h('input', { type: 'text', value: g.name, placeholder: itemLabel(Object.assign({}, g, { name: '' })), oninput: (e) => { g.name = e.target.value; } })),
    ...(t.fields || []).map((f) => fieldInput(f, g, changed)),
    h('h3', {}, 'On air'),
    h('div', { class: 'field' }, h('label', {}, 'Layer'),
      h('select', { onchange: (e) => { g.layer = e.target.value; changed(); } }, showState().layers.map((l) => h('option', { value: l.id, selected: l.id === g.layer }, l.name)))),
    h('div', { class: 'field' }, h('label', {}, 'Clears itself after'),
      h('span', { class: 'row' }, h('input', { type: 'number', min: 0, max: 3600, value: g.hold || 0, onchange: (e) => { g.hold = Math.max(0, Number(e.target.value) || 0); } }), h('span', { class: 'faint small' }, 'seconds (0 stays on until you clear it)'))),
    h('div', { class: 'field' }, h('label', {}, 'Position'),
      h('span', { class: 'row' },
        'Across', h('input', { type: 'number', value: g.x || 0, step: 10, onchange: (e) => { g.x = Number(e.target.value) || 0; changed(); } }),
        'Down', h('input', { type: 'number', value: g.y || 0, step: 10, onchange: (e) => { g.y = Number(e.target.value) || 0; changed(); } }),
        'Size', h('input', { type: 'number', value: g.scale || 100, min: 10, max: 400, step: 5, onchange: (e) => { g.scale = Number(e.target.value) || 100; changed(); } }), '%')));
  ed.box.replaceChildren(
    h('div', { class: 'modal-head' },
      h('h2', { style: { margin: 0 } }, ed.isNew ? `New ${ed.list === 'buttons' ? 'button' : 'graphic'}: ${t.name}` : `Edit: ${itemLabel(g)}`),
      h('span', { class: 'grow' }),
      h('button', { class: 'btn', onclick: () => { ed.picking = true; renderEditor(); } }, 'Change template')),
    h('div', { class: 'editor-body' },
      h('div', {}, ed.previewBox, h('div', { class: 'faint small', style: { marginTop: '6px' } }, t.description || '')),
      form),
    h('div', { class: 'modal-foot' },
      !ed.isNew && h('button', { class: 'btn danger', onclick: async () => {
        if (!confirm(`Remove “${itemLabel(g)}”?`)) return;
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
      h('button', { class: 'btn', onclick: () => save(true) }, liveOn(g.id) ? 'Save (updates on air)' : 'Save and take'),
      h('button', { class: 'btn primary', onclick: () => save(false) }, ed.isNew ? 'Add' : 'Save')));
  renderEditorPreview();
}

function renderPicker() {
  const ed = editor;
  const cards = [];
  const groups = CATEGORIES.map(([cat, label]) => {
    const list = Object.values(TPL).filter((t) => (t.category || 'other') === cat);
    if (!list.length) return null;
    return h('div', {},
      h('h3', {}, label),
      h('div', { class: 'tpl-grid' }, list.map((t) => {
        const thumb = h('div', { class: 'tpl-thumb' });
        cards.push([thumb, t]);
        return h('button', { class: 'tpl-card', onclick: () => {
          const keep = ed.g.template === t.id;
          ed.g.template = t.id;
          ed.g.layer = t.layer || 'lower-third';
          if (!keep) ed.g.fields = defaultsFor(t);
          ed.picking = false;
          renderEditor();
        } }, thumb, h('div', { class: 'tpl-name' }, t.name), h('div', { class: 'faint small' }, t.description || ''));
      })));
  }).filter(Boolean);
  ed.box.replaceChildren(
    h('div', { class: 'modal-head' }, h('h2', { style: { margin: 0 } }, 'Pick a template'), h('span', { class: 'grow' }), h('button', { class: 'btn', onclick: closeEditor }, 'Cancel')),
    h('div', { class: 'picker' }, groups));
  // Each card shows its template as it looks once on, with its sample text.
  for (const [thumb, t] of cards) ed.thumbs.push(OGFX.still(thumb, t, { fields: defaultsFor(t) }, gfxContext, { media: mediaUrl }));
}

/** A form control for one of a template's fields. */
function fieldInput(f, g, changed) {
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
  return h('div', { class: 'field' }, h('label', {}, f.label || f.id), control);
}

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && editor) closeEditor();
});
