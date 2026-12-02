'use strict';

/* global relay */

const $ = (sel, root = document) => root.querySelector(sel);

const RESOLUTIONS = [
  { label: '1920 × 1080', w: 1920, h: 1080 },
  { label: '1280 × 720', w: 1280, h: 720 },
  { label: '3840 × 2160', w: 3840, h: 2160 },
  { label: '1080 × 1920 vertical', w: 1080, h: 1920 },
];
const FPS = ['23.976', '24', '25', '29.97', '30', '50', '59.94', '60'];
const BITRATES = [0, 3000, 4500, 6000, 8000, 12000, 20000, 35000];
const SRT_LATENCIES = [80, 120, 200, 300, 500, 1000, 2000];

let state = null;
let view = sessionStorage.getItem('view') === 'scoreboard' ? 'scoreboard' : 'outputs';
const previews = new Map();
const tiles = new Map();
let menuFor = null;
let editing = null;
let dismissedUpdate = null;

if (navigator.userAgent.includes('Macintosh')) document.body.classList.add('mac');

// ---- formatting ------------------------------------------------------------
function formatLabel(o) {
  const fps = o.fps;
  if (o.width * 9 === o.height * 16 && [720, 1080, 1440, 2160].includes(o.height)) return `${o.height}p${fps}`;
  return `${o.width}×${o.height} p${fps}`;
}
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
const mbps = (kbps) => `${(kbps / 1000).toFixed(kbps >= 10000 ? 0 : 1)} Mbps`;

function rtmpUrl(key) {
  if (!state) return '';
  const host = (state.rtmp.addresses && state.rtmp.addresses[0]) || 'localhost';
  return `rtmp://${host}:${state.settings.rtmpPort}/live/${key}`;
}

function srtUrl(port) {
  const host = (state && state.rtmp.addresses && state.rtmp.addresses[0]) || 'localhost';
  return `srt://${host}:${port}`;
}

function nextSrtPort(exceptId) {
  const used = new Set((state ? state.outputs : []).filter((o) => o.id !== exceptId && o.srt).map((o) => o.srtPort));
  let p = 9000;
  while (used.has(p)) p++;
  return p;
}

function slugify(s) {
  return String(s || '').toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 48);
}

// ---- rendering ---------------------------------------------------------------
function render() {
  if (!state) return;
  renderToolbar();
  renderBanner();
  renderWall();
  renderScoreboardView();
  if ($('#settings').open) renderSettings();
}

// ---- views: outputs and scoreboard -------------------------------------------------
function setView(next) {
  view = next === 'scoreboard' ? 'scoreboard' : 'outputs';
  sessionStorage.setItem('view', view);
  for (const tab of document.querySelectorAll('.view-tab')) tab.setAttribute('aria-selected', String(tab.dataset.view === view));
  document.body.dataset.view = view;
  closeMenu();
  if (state) render();
}

function scoreboardControlUrl() {
  const sb = state.scoreboard;
  return `${sb.local}/control?key=${encodeURIComponent(sb.key)}`;
}

function renderScoreboardView() {
  const sb = state.scoreboard;
  $('#sb-air-dot').hidden = !sb.onAir;
  const showing = view === 'scoreboard';
  $('#sb-view').hidden = !showing;
  $('#add-output').hidden = showing;
  if (showing) {
    $('#wall').hidden = true;
    $('#empty').hidden = true;
  }
  $('#sb-down').hidden = sb.listening;
  $('#sb-frame').hidden = !sb.listening;
  if (!sb.listening) {
    $('#sb-down-text').textContent = sb.error || 'It is starting…';
    return;
  }
  // Load the control panel the first time it's shown, and again if its address changes.
  const url = scoreboardControlUrl();
  const frame = $('#sb-frame');
  if (showing && frame.dataset.url !== url) {
    frame.dataset.url = url;
    frame.src = url;
  }
}

// Messages from the control panel inside the Scoreboard tab.
window.addEventListener('message', (e) => {
  if (!state || e.origin !== state.scoreboard.local || !e.data || e.data.type !== 'or-scoreboard') return;
  const msg = e.data;
  if (msg.action === 'copy' && typeof msg.text === 'string') {
    relay.copyText(msg.text);
  } else if (msg.action === 'new-output') {
    let name = 'Scorebug';
    for (let i = 2; state.outputs.some((o) => o.name.toLowerCase() === name.toLowerCase()); i++) name = `Scorebug ${i}`;
    openEditor(null, { name, url: state.scoreboard.scorebug, ndi: true });
  }
});


function renderToolbar() {
  const ndiBtn = $('#ndi-indicator');
  const ndiLamp = $('.lamp', ndiBtn);
  if (state.ndi.ok) {
    ndiLamp.className = 'lamp ok';
    $('.indicator-text', ndiBtn).textContent = `NDI ${state.ndi.version}`;
  } else {
    ndiLamp.className = 'lamp warn';
    $('.indicator-text', ndiBtn).textContent = 'NDI runtime not found';
  }

  const rtmpBtn = $('#rtmp-indicator');
  rtmpBtn.hidden = !state.rtmp.inUse;
  const rtmpLamp = $('.lamp', rtmpBtn);
  if (state.rtmp.listening) {
    rtmpLamp.className = 'lamp ok';
    $('.indicator-text', rtmpBtn).textContent = `RTMP server on ${state.rtmp.port}`;
  } else {
    rtmpLamp.className = 'lamp warn';
    $('.indicator-text', rtmpBtn).textContent = state.rtmp.error ? `RTMP port ${state.rtmp.port} unavailable` : 'RTMP server off';
  }
}

function renderBanner() {
  const u = state.update;
  const banner = $('#update-banner');
  const text = $('#update-text');
  const actions = $('#update-actions');
  const progress = $('#update-progress');
  const v = u.latest && u.latest.version;
  let show = false;
  banner.classList.remove('error');
  progress.hidden = true;
  actions.replaceChildren();

  const button = (label, cls, fn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = `btn ${cls || ''}`;
    b.textContent = label;
    b.addEventListener('click', fn);
    actions.append(b);
  };

  if (u.status === 'available' && dismissedUpdate !== v) {
    show = true;
    text.textContent = `Overlay Studio ${v} is available. You have ${u.current}.`;
    button('What’s new', 'quiet', () => relay.openReleasePage());
    button('Not now', 'quiet', () => { dismissedUpdate = v; renderBanner(); });
    button('Install and relaunch', 'primary', () => relay.installUpdate());
  } else if (u.status === 'available-manual' && dismissedUpdate !== v) {
    show = true;
    text.textContent = `Overlay Studio ${v} is out, but it has no download for this Mac.`;
    button('Not now', 'quiet', () => { dismissedUpdate = v; renderBanner(); });
    button('Open on GitHub', '', () => relay.openReleasePage());
  } else if (u.status === 'downloading') {
    show = true;
    text.textContent = `Downloading Overlay Studio ${v}…`;
    progress.hidden = false;
    $('span', progress).style.width = `${Math.round((u.progress || 0) * 100)}%`;
  } else if (u.status === 'installing') {
    show = true;
    text.textContent = `Installing Overlay Studio ${v}…`;
  } else if (u.status === 'relaunching') {
    show = true;
    text.textContent = 'Relaunching…';
  } else if (u.status === 'error' && u.latest) {
    show = true;
    banner.classList.add('error');
    text.textContent = `Update failed: ${u.error}`;
    button('Open on GitHub', 'quiet', () => relay.openReleasePage());
    button('Try again', '', () => relay.installUpdate());
  }
  banner.hidden = !show;
}

function renderWall() {
  const wall = $('#wall');
  const outputs = state.outputs;
  $('#empty').hidden = outputs.length > 0 || view !== 'outputs';
  wall.hidden = outputs.length === 0 || view !== 'outputs';

  const seen = new Set();
  outputs.forEach((o, index) => {
    seen.add(o.id);
    let t = tiles.get(o.id);
    if (!t) {
      t = createTile(o.id);
      tiles.set(o.id, t);
    }
    if (wall.children[index] !== t.el) wall.insertBefore(t.el, wall.children[index] || null);
    updateTile(t, o, state.runtime[o.id] || { status: 'stopped' });
  });
  for (const [id, t] of tiles) {
    if (!seen.has(id)) {
      t.el.remove();
      tiles.delete(id);
      previews.delete(id);
    }
  }
}

function createTile(id) {
  const el = $('#tile-template').content.firstElementChild.cloneNode(true);
  const t = {
    id,
    el,
    canvas: $('.canvas', el),
    img: $('.preview', el),
    overlay: $('.overlay-text', el),
    name: $('.umd-name', el),
    format: $('.umd-format', el),
    state: $('.state-text', el),
    ndi: $('.dest-ndi', el),
    rtmp: $('.dest-rtmp', el),
    srt: $('.dest-srt', el),
    go: $('.btn.go', el),
    more: $('.more', el),
    url: $('.url', el),
    message: $('.message', el),
  };
  t.go.addEventListener('click', () => {
    const rt = state.runtime[id] || {};
    if (rt.status === 'stopped' || !rt.status) relay.startOutput(id);
    else relay.stopOutput(id);
  });
  t.more.addEventListener('click', (e) => openMenu(id, e.currentTarget));
  el.addEventListener('dblclick', (e) => {
    if (!e.target.closest('button')) openEditor(state.outputs.find((o) => o.id === id));
  });
  return t;
}

function updateTile(t, o, rt) {
  const status = rt.status || 'stopped';
  t.el.dataset.status = status;
  const live = status === 'live';
  const tally = live && rt.ndi ? (rt.ndi.program ? 'pgm' : rt.ndi.preview ? 'pvw' : '') : '';
  if (tally) t.el.dataset.tally = tally;
  else delete t.el.dataset.tally;

  t.name.textContent = o.name;
  t.format.textContent = formatLabel(o);
  const wide = o.width / o.height >= 16 / 9;
  t.canvas.classList.toggle('wide', wide);
  t.canvas.classList.toggle('tall', !wide);
  t.canvas.style.aspectRatio = `${o.width} / ${o.height}`;

  // picture
  const preview = previews.get(o.id);
  if (live && state.settings.previews && preview) {
    if (t.img.getAttribute('src') !== preview) t.img.src = preview;
  } else if (!live || !state.settings.previews) {
    t.img.removeAttribute('src');
  }
  let overlay = '';
  if (status === 'stopped') overlay = 'Stopped';
  else if (status === 'starting') overlay = 'Starting…';
  else if (status === 'stopping') overlay = 'Stopping…';
  else if (status === 'error') overlay = 'Stopped with an error';
  else if (live && !state.settings.previews) overlay = 'Preview off';
  else if (live && rt.page && rt.page.state === 'loading' && !preview) overlay = 'Loading page…';
  t.overlay.textContent = overlay;

  // status
  let stateText = { stopped: 'Stopped', starting: 'Starting', stopping: 'Stopping', live: 'Live', error: 'Error' }[status] || status;
  if (status === 'error' && rt.retryAt) {
    const s = Math.max(1, Math.round((rt.retryAt - Date.now()) / 1000));
    stateText = `Retrying in ${s}s`;
  }
  t.state.textContent = stateText;

  t.ndi.hidden = !o.ndi;
  if (o.ndi) {
    const span = $('span', t.ndi);
    if (live && rt.ndi && rt.ndi.unavailable) span.textContent = 'Unavailable';
    else if (live && rt.ndi) span.textContent = rt.ndi.connections ? plural(rt.ndi.connections, 'receiver', 'receivers') : 'No receivers';
    else span.textContent = '';
    t.ndi.classList.toggle('idle', !live);
  }
  t.rtmp.hidden = !o.rtmp;
  if (o.rtmp) {
    const span = $('span', t.rtmp);
    if (live && rt.rtmp) span.textContent = rt.rtmp.players ? `${plural(rt.rtmp.players, 'viewer', 'viewers')}, ${mbps(rt.rtmp.kbps || 0)}` : 'No viewers';
    else span.textContent = '';
    t.rtmp.classList.toggle('idle', !live);
  }
  t.srt.hidden = !o.srt;
  if (o.srt) {
    const span = $('span', t.srt);
    const srt = rt.srt;
    if (live && srt && !srt.listening) span.textContent = 'Unavailable';
    else if (live && srt) span.textContent = srt.receivers ? `${plural(srt.receivers, 'receiver', 'receivers')}, ${mbps(srt.kbps || 0)}` : `No receivers on :${srt.port}`;
    else span.textContent = '';
    t.srt.classList.toggle('idle', !live);
  }

  t.go.textContent = status === 'stopped' ? 'Start' : 'Stop';
  t.go.classList.toggle('primary', status === 'stopped');
  t.go.disabled = status === 'stopping';

  t.url.textContent = o.url.replace(/^https?:\/\//, '');
  t.url.title = o.url;

  let message = '';
  if (rt.message) message = rt.message;
  else if (live && rt.srt && rt.srt.rejected && Date.now() - rt.srt.rejected.at < 60000) {
    message = `SRT refused ${rt.srt.rejected.address}: ${rt.srt.rejected.why}.`;
  } else if (live && rt.page && ['error', 'retrying', 'crashed'].includes(rt.page.state)) {
    message = rt.page.state === 'crashed' ? 'The page crashed and is reloading.' : `The page didn’t load${rt.page.detail ? ` (${rt.page.detail})` : ''}. Retrying.`;
  }
  t.message.textContent = message;
}

// ---- tile menu -----------------------------------------------------------------
function openMenu(id, anchor) {
  const menu = $('#tile-menu');
  const o = state.outputs.find((x) => x.id === id);
  const rt = state.runtime[id] || {};
  menuFor = id;
  $('[data-act="reload"]', menu).disabled = rt.status !== 'live';
  $('[data-act="copy-rtmp"]', menu).hidden = !o.rtmp;
  $('[data-act="copy-srt"]', menu).hidden = !o.srt;
  $('[data-act="open"]', menu).hidden = !/^https?:/i.test(o.url);
  menu.hidden = false;
  const r = anchor.getBoundingClientRect();
  const mw = menu.offsetWidth;
  const mh = menu.offsetHeight;
  menu.style.left = `${Math.max(8, Math.min(window.innerWidth - mw - 8, r.right - mw))}px`;
  menu.style.top = `${r.bottom + mh + 6 > window.innerHeight ? r.top - mh - 6 : r.bottom + 6}px`;
  $('button:not([disabled]):not([hidden])', menu).focus();
}

function closeMenu() {
  $('#tile-menu').hidden = true;
  menuFor = null;
}

$('#tile-menu').addEventListener('click', async (e) => {
  const btn = e.target.closest('button[data-act]');
  if (!btn || !menuFor) return;
  const id = menuFor;
  const o = state.outputs.find((x) => x.id === id);
  closeMenu();
  switch (btn.dataset.act) {
    case 'edit': openEditor(o); break;
    case 'reload': relay.reloadOutput(id); toast('Reloaded the page.'); break;
    case 'open': relay.openExternal(o.url); break;
    case 'copy-rtmp': await relay.copyText(rtmpUrl(o.rtmpKey)); toast('Copied the RTMP URL.'); break;
    case 'copy-srt': await relay.copyText(srtUrl(o.srtPort)); toast('Copied the SRT URL.'); break;
    case 'duplicate': await relay.duplicateOutput(id); break;
    case 'delete':
      if (window.confirm(`Delete “${o.name}”? It stops if it’s running.`)) await relay.deleteOutput(id);
      break;
    default: break;
  }
});
document.addEventListener('mousedown', (e) => {
  if (!$('#tile-menu').hidden && !e.target.closest('#tile-menu') && !e.target.closest('.more')) closeMenu();
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !$('#tile-menu').hidden) closeMenu();
});
window.addEventListener('blur', closeMenu);
window.addEventListener('resize', closeMenu);

// ---- output editor ----------------------------------------------------------------
const form = $('#editor-form');

function fillSelects() {
  const res = $('#f-res');
  res.replaceChildren(...RESOLUTIONS.map((r, i) => new Option(r.label, String(i))), new Option('Custom size', 'custom'));
  $('#f-fps').replaceChildren(...FPS.map((f) => new Option(`${f} fps`, f)));
  $('#f-srt-latency').replaceChildren(...SRT_LATENCIES.map((ms) => new Option(`${ms} ms${ms === 120 ? ' (default)' : ''}`, String(ms))));
}
fillSelects();

function bitrateOptions(o) {
  const auto = autoBitrate(o.width, o.height, o.fps);
  const sel = $('#f-bitrate');
  const current = Number(sel.value || o.bitrate || 0);
  const values = BITRATES.includes(Number(o.bitrate)) ? BITRATES : [...BITRATES, Number(o.bitrate)].sort((a, b) => a - b);
  sel.replaceChildren(...values.map((v) => new Option(v ? mbps(v) : `Auto (${mbps(auto)})`, String(v))));
  sel.value = String(current && values.includes(current) ? current : o.bitrate || 0);
}

function autoBitrate(w, h, fps) {
  const kbps = (w * h * Number(fps) * 0.1) / 1000;
  return Math.max(1500, Math.min(50000, Math.round(kbps / 100) * 100));
}

function currentSize() {
  const v = $('#f-res').value;
  if (v === 'custom') return { w: Number($('#f-width').value) || 1920, h: Number($('#f-height').value) || 1080 };
  const r = RESOLUTIONS[Number(v)];
  return { w: r.w, h: r.h };
}

function syncEditor() {
  $('#custom-size').hidden = $('#f-res').value !== 'custom';
  for (const name of ['ndi', 'rtmp', 'srt']) {
    form.elements[name].closest('.group').classList.toggle('off', !form.elements[name].checked);
  }
  const ndiOn = form.elements.ndi.checked;
  const rtmpOn = form.elements.rtmp.checked;
  const srtOn = form.elements.srt.checked;
  const encoded = rtmpOn || srtOn;
  $('#encode-settings').hidden = !encoded;
  $('#background-field').hidden = !ndiOn && !encoded;
  $('#bg-ndi-row').hidden = !ndiOn;
  const feeds = rtmpOn && srtOn ? 'RTMP and SRT' : rtmpOn ? 'RTMP' : 'SRT';
  $('#bg-hint').textContent = ndiOn && form.elements.ndiBackground.checked
    ? 'Shown behind the graphics on every feed, NDI included, so nothing is transparent.'
    : encoded
      ? `Shown behind the graphics on ${feeds}, which can’t carry transparency.${ndiOn ? ' NDI stays transparent.' : ''}`
      : 'NDI stays transparent unless you use this color on NDI too.';
  const color = form.elements.background.value.toLowerCase();
  for (const b of form.querySelectorAll('.swatch')) b.setAttribute('aria-pressed', String(b.dataset.color === color));
  const key = form.elements.rtmpKey.value.trim() || slugify(form.elements.name.value) || 'stream-key';
  $('#rtmp-url-preview').textContent = `Players connect to ${rtmpUrl(slugify(key))}`;
  const port = Number(form.elements.srtPort.value) || 9000;
  $('#srt-url-preview').textContent = `Receivers connect as callers to ${srtUrl(port)}${form.elements.srtPassphrase.value ? ' with the passphrase' : ''}. Use a latency at least this high on the receiver.`;
  const { w, h } = currentSize();
  bitrateOptions({ width: w, height: h, fps: $('#f-fps').value, bitrate: Number($('#f-bitrate').value || 0) });
}

let keyTouched = false;
form.addEventListener('input', (e) => {
  if (e.target.name === 'rtmpKey') keyTouched = true;
  if (e.target.name === 'name' && !keyTouched) form.elements.rtmpKey.value = slugify(e.target.value);
  if (e.target.getAttribute('aria-invalid')) e.target.removeAttribute('aria-invalid');
  syncEditor();
});
form.addEventListener('change', syncEditor);
for (const b of form.querySelectorAll('.swatch')) {
  b.addEventListener('click', () => { form.elements.background.value = b.dataset.color; syncEditor(); });
}

function openEditor(o, preset) {
  editing = o || null;
  keyTouched = !!(o && o.rtmpKey && o.rtmpKey !== slugify(o.name));
  const v = o || { name: '', url: '', width: 1920, height: 1080, fps: '29.97', gpu: true, ndi: true, groups: '', rtmp: false, rtmpKey: '', srt: false, srtPort: nextSrtPort(null), srtLatency: 120, srtPassphrase: '', background: '#000000', ndiBackground: false, bitrate: 0, autostart: false, ...(preset || {}) };
  $('#editor-title').textContent = o ? `Edit ${o.name}` : 'New output';
  $('#editor-save').textContent = o ? 'Save' : 'Add output';
  form.elements.name.value = v.name;
  form.elements.url.value = v.url;
  const idx = RESOLUTIONS.findIndex((r) => r.w === v.width && r.h === v.height);
  $('#f-res').value = idx >= 0 ? String(idx) : 'custom';
  $('#f-width').value = v.width;
  $('#f-height').value = v.height;
  $('#f-fps').value = FPS.includes(String(v.fps)) ? String(v.fps) : '29.97';
  form.elements.gpu.checked = v.gpu;
  form.elements.ndi.checked = v.ndi;
  form.elements.groups.value = v.groups;
  form.elements.rtmp.checked = v.rtmp;
  form.elements.rtmpKey.value = v.rtmpKey || slugify(v.name);
  form.elements.srt.checked = !!v.srt;
  form.elements.srtPort.value = v.srt ? v.srtPort : (v.srtPort && v.srtPort !== 9000 ? v.srtPort : nextSrtPort(o ? o.id : null));
  form.elements.srtLatency.value = String(SRT_LATENCIES.includes(Number(v.srtLatency)) ? v.srtLatency : 120);
  form.elements.srtPassphrase.value = v.srtPassphrase || '';
  form.elements.background.value = v.background;
  form.elements.ndiBackground.checked = !!v.ndiBackground;
  $('#f-bitrate').value = String(v.bitrate || 0);
  form.elements.autostart.checked = v.autostart;
  for (const el of form.querySelectorAll('.error')) el.textContent = '';
  for (const el of form.querySelectorAll('[aria-invalid]')) el.removeAttribute('aria-invalid');
  syncEditor();
  $('#f-bitrate').value = String(v.bitrate || 0);
  $('#editor').showModal();
  form.elements.name.focus();
}

form.addEventListener('submit', async (e) => {
  e.preventDefault();
  const { w, h } = currentSize();
  const payload = {
    id: editing ? editing.id : undefined,
    name: form.elements.name.value,
    url: form.elements.url.value,
    width: w,
    height: h,
    fps: $('#f-fps').value,
    gpu: form.elements.gpu.checked,
    ndi: form.elements.ndi.checked,
    groups: form.elements.groups.value,
    rtmp: form.elements.rtmp.checked,
    rtmpKey: slugify(form.elements.rtmpKey.value),
    srt: form.elements.srt.checked,
    srtPort: Number(form.elements.srtPort.value),
    srtLatency: Number(form.elements.srtLatency.value),
    srtPassphrase: form.elements.srtPassphrase.value,
    background: form.elements.background.value,
    ndiBackground: form.elements.ndiBackground.checked,
    bitrate: Number($('#f-bitrate').value || 0),
    autostart: form.elements.autostart.checked,
  };
  const res = await relay.saveOutput(payload);
  for (const el of form.querySelectorAll('.error')) el.textContent = '';
  if (!res.ok) {
    for (const [field, msg] of Object.entries(res.errors || {})) {
      const el = form.querySelector(`.error[data-for="${field}"]`);
      if (el) el.textContent = msg;
      const input = form.elements[field];
      if (input && input.setAttribute) input.setAttribute('aria-invalid', 'true');
    }
    const first = form.querySelector('[aria-invalid="true"]');
    if (first) first.focus();
    return;
  }
  $('#editor').close();
  if (!editing) toast(`Added ${res.output.name}. Press Start to go live.`);
});
$('#editor-cancel').addEventListener('click', () => $('#editor').close());

// ---- settings -------------------------------------------------------------------------
function openSettings(section) {
  renderSettings(true);
  $('#settings').showModal();
  if (section) {
    const el = $(`#s-${section}`);
    if (el) el.scrollIntoView({ block: 'start' });
  }
}

function renderSettings(initial) {
  const s = state.settings;
  // NDI
  const ndi = state.ndi;
  $('#s-ndi-status').innerHTML = '';
  const lamp = document.createElement('span');
  lamp.className = `lamp ${ndi.ok ? 'ok' : 'warn'}`;
  $('#s-ndi-status').append(lamp, document.createTextNode(ndi.ok
    ? `NDI ${ndi.version}, loaded from ${ndi.path}`
    : ndi.path
      ? `Found ${ndi.path}, but it couldn’t be loaded: ${ndi.error}`
      : 'The NDI runtime isn’t installed. Install NDI Tools, or locate libndi.dylib yourself.'));
  $('#s-ndi-auto').hidden = !s.ndiLibPath;

  // RTMP
  const r = state.rtmp;
  const rl = document.createElement('span');
  rl.className = `lamp ${r.listening ? 'ok' : r.error ? 'warn' : ''}`;
  $('#s-rtmp-status').replaceChildren(rl, document.createTextNode(r.listening
    ? `Listening on port ${r.port}.`
    : r.error ? r.error : 'Off. It starts when an output has RTMP turned on.'));
  if (initial) $('#s-rtmp-port').value = s.rtmpPort;
  const keys = state.outputs.filter((o) => o.rtmp).map((o) => o.rtmpKey);
  const hosts = [...(r.addresses || []), 'localhost'];
  $('#s-rtmp-urls').replaceChildren(...(keys.length ? keys : ['<stream key>']).flatMap((k) => hosts.slice(0, 2).map((h) => {
    const li = document.createElement('li');
    li.textContent = `rtmp://${h}:${s.rtmpPort}/live/${k}`;
    return li;
  })));

  // scoreboard
  const sb = state.scoreboard;
  const sl = document.createElement('span');
  sl.className = `lamp ${sb.listening ? 'ok' : sb.error ? 'warn' : ''}`;
  $('#s-sb-status').replaceChildren(sl, document.createTextNode(sb.listening
    ? `Serving the scorebug and its control panel on port ${sb.port}${sb.lan ? '' : ', on this Mac only'}.`
    : sb.error || 'Starting…'));
  if (initial) $('#s-sb-port').value = sb.port;
  $('#s-sb-lan').checked = sb.lan;
  const sbUrls = sb.listening ? [`${sb.scorebug}`, ...(sb.lanUrls || []).map((u) => `${u}/scorebug`)] : [];
  $('#s-sb-urls').replaceChildren(...sbUrls.map((u) => {
    const li = document.createElement('li');
    li.textContent = u;
    return li;
  }));

  // general
  $('#s-previews').checked = s.previews;
  $('#s-login').checked = s.openAtLogin;

  // updates
  const u = state.update;
  const when = u.checkedAt ? new Date(u.checkedAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }) : null;
  const statusText = {
    idle: `You have version ${u.current}.`,
    checking: 'Checking GitHub…',
    'up-to-date': `Version ${u.current} is the latest${when ? ` (checked at ${when})` : ''}.`,
    available: `Version ${u.latest && u.latest.version} is available. You have ${u.current}.`,
    'available-manual': `Version ${u.latest && u.latest.version} is out, but it has no download for this Mac.`,
    downloading: `Downloading ${u.latest && u.latest.version}… ${Math.round((u.progress || 0) * 100)}%`,
    installing: 'Installing…',
    relaunching: 'Relaunching…',
    error: `You have version ${u.current}.`,
  }[u.status] || '';
  $('#s-update-status').textContent = statusText;
  $('#s-update-error').textContent = u.status === 'error' ? u.error : '';
  $('#s-update-install').hidden = u.status !== 'available';
  $('#s-update-check').disabled = ['checking', 'downloading', 'installing', 'relaunching'].includes(u.status);
  if (initial) {
    $('#s-repo').value = s.updates.repo;
    $('#s-token').value = '';
    $('#s-token').placeholder = s.updates.hasToken ? 'Saved. Type a new one to replace it' : 'Only for private repositories';
  }
  $('#s-auto').checked = s.updates.auto;
  $('#s-pre').checked = s.updates.prerelease;
  $('#s-version').textContent = `Overlay Studio ${state.appVersion}`;
}

async function saveSettings(patch, errorEl) {
  const res = await relay.saveSettings(patch);
  if (errorEl) errorEl.textContent = res.ok ? '' : res.error;
  return res.ok;
}

$('#settings-close').addEventListener('click', () => $('#settings').close());
$('#s-ndi-locate').addEventListener('click', async () => {
  const res = await relay.chooseNdiLibrary();
  if (!res.ok && !res.canceled) toast(res.error, 'error');
});
$('#s-ndi-auto').addEventListener('click', () => relay.resetNdiLibrary());
$('#s-ndi-get').addEventListener('click', () => relay.openExternal('https://ndi.video/tools/'));
$('#s-rtmp-apply').addEventListener('click', () => saveSettings({ rtmpPort: $('#s-rtmp-port').value }, $('#s-rtmp-error')));
$('#s-sb-apply').addEventListener('click', () => saveSettings({ scoreboard: { port: $('#s-sb-port').value } }, $('#s-sb-error')));
$('#s-sb-lan').addEventListener('change', (e) => saveSettings({ scoreboard: { lan: e.target.checked } }, $('#s-sb-error')));
$('#sb-down-settings').addEventListener('click', () => openSettings('scoreboard'));
$('#s-previews').addEventListener('change', (e) => saveSettings({ previews: e.target.checked }));
$('#s-login').addEventListener('change', (e) => saveSettings({ openAtLogin: e.target.checked }));
$('#s-auto').addEventListener('change', (e) => saveSettings({ updates: { auto: e.target.checked } }));
$('#s-pre').addEventListener('change', (e) => saveSettings({ updates: { prerelease: e.target.checked } }));
$('#s-repo-save').addEventListener('click', async () => {
  if (await saveSettings({ updates: { repo: $('#s-repo').value } }, $('#s-update-error'))) relay.checkForUpdates();
});
$('#s-token-save').addEventListener('click', async () => {
  if (await saveSettings({ updates: { token: $('#s-token').value } }, $('#s-update-error'))) {
    $('#s-token').value = '';
    toast('Saved the access token.');
    relay.checkForUpdates();
  }
});
$('#s-update-check').addEventListener('click', () => relay.checkForUpdates());
$('#s-update-install').addEventListener('click', () => relay.installUpdate());

// ---- toolbar, toasts, commands ---------------------------------------------------------
$('#add-output').addEventListener('click', () => openEditor(null));
for (const tab of document.querySelectorAll('.view-tab')) tab.addEventListener('click', () => setView(tab.dataset.view));
$('#empty-add').addEventListener('click', () => openEditor(null));
$('#open-settings').addEventListener('click', () => openSettings());
$('#ndi-indicator').addEventListener('click', () => openSettings('ndi'));
$('#rtmp-indicator').addEventListener('click', () => openSettings('rtmp'));

let toastTimer = null;
function toast(text, kind = 'info', ms = 3500) {
  const el = $('#toast');
  el.textContent = text;
  el.className = `toast show ${kind}`;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.className = 'toast'; }, ms);
}

relay.onToast((t) => toast(t.text, t.kind, t.ms));
relay.onCommand((cmd) => {
  if (cmd === 'settings') openSettings();
  else if (cmd === 'updates') openSettings('updates');
  else if (cmd === 'new-output') { setView('outputs'); openEditor(null); }
  else if (cmd === 'view-outputs') setView('outputs');
  else if (cmd === 'view-scoreboard') setView('scoreboard');
});
relay.onState((s) => {
  state = s;
  render();
});
relay.onPreview((id, data) => {
  previews.set(id, data);
  const t = tiles.get(id);
  const rt = state && state.runtime[id];
  if (t && rt && rt.status === 'live' && state.settings.previews) {
    t.img.src = data;
    if (t.overlay.textContent === 'Loading page…') t.overlay.textContent = '';
  }
});

// Keep "Retrying in Ns" counting down between state pushes.
setInterval(() => {
  if (state && Object.values(state.runtime).some((r) => r.retryAt)) renderWall();
}, 1000);

setView(view);
relay.getState().then((s) => {
  state = s;
  render();
  // Deep links used by tests and the menu: #new, #edit, #settings, #updates, #scoreboard
  const hash = location.hash.slice(1);
  if (hash === 'scoreboard') setView('scoreboard');
  else if (hash === 'new') openEditor(null);
  else if (hash === 'edit' && state.outputs[0]) openEditor(state.outputs[0]);
  else if (hash === 'settings') openSettings();
  else if (hash === 'updates') openSettings('updates');
});
