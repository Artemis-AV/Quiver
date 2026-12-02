'use strict';

// Scoreboard control panel. State arrives from the server as server-sent
// events; every change is a small POST, and the server pushes the result
// back to every open panel (the app window, phones, tablets).

(() => {
  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
  const params = new URLSearchParams(location.search);
  const key = params.get('key') || '';
  const embedded = window.parent !== window;
  document.body.classList.toggle('embedded', embedded);

  let state = null;
  const FORMAT_NAMES = { scoresight: 'ScoreSight', xml: 'XML feed', json: 'JSON feed' };

  function blocked() {
    $('#blocked').hidden = false;
    $('#main').hidden = true;
    $('#air').hidden = true;
    $('#feed-chip').hidden = true;
  }
  if (!key) {
    blocked();
    return;
  }

  // ---- talking to Overlay Studio ----------------------------------------------------

  async function api(path, body, { method = 'POST', query = {} } = {}) {
    const qs = new URLSearchParams({ ...query, key }).toString();
    const isBlob = typeof Blob !== 'undefined' && body instanceof Blob;
    try {
      const res = await fetch(`/api/${path}?${qs}`, {
        method,
        headers: { 'Content-Type': isBlob ? (body.type || 'application/octet-stream') : 'application/json' },
        body: method === 'DELETE' ? undefined : isBlob ? body : JSON.stringify(body || {}),
      });
      const data = await res.json().catch(() => ({}));
      if (res.status === 401) blocked();
      else if (!data.ok && data.error) toast(data.error, 'error');
      return data;
    } catch {
      toast('Lost contact with Overlay Studio.', 'error');
      return { ok: false };
    }
  }
  const update = (patch) => api('update', patch);
  const act = (action) => api('action', action);

  function tellApp(message) {
    if (embedded) window.parent.postMessage({ type: 'or-scoreboard', ...message }, '*');
  }

  // ---- little helpers ------------------------------------------------------------------

  const setText = (el, text) => {
    const t = String(text == null ? '' : text);
    if (el.textContent !== t) el.textContent = t;
  };
  // Never overwrite a field while someone is typing in it.
  const setValue = (input, value) => {
    const v = String(value == null ? '' : value);
    if (document.activeElement !== input && input.value !== v) input.value = v;
  };
  const debounce = (fn, ms) => {
    let t = null;
    return (...args) => {
      clearTimeout(t);
      t = setTimeout(() => fn(...args), ms);
    };
  };
  const throttle = (fn, ms) => {
    let last = 0;
    let t = null;
    return (...args) => {
      const wait = last + ms - Date.now();
      clearTimeout(t);
      if (wait <= 0) {
        last = Date.now();
        fn(...args);
      } else {
        t = setTimeout(() => { last = Date.now(); fn(...args); }, wait);
      }
    };
  };

  let toastTimer = null;
  function toast(text, kind = 'info') {
    const el = $('#toast');
    el.textContent = text;
    el.className = `toast show ${kind}`;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { el.className = 'toast'; }, 3200);
  }

  async function copy(text, what) {
    if (embedded) {
      tellApp({ action: 'copy', text });
    } else {
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        const ta = document.createElement('textarea');
        ta.value = text;
        document.body.append(ta);
        ta.select();
        document.execCommand('copy');
        ta.remove();
      }
    }
    toast(`Copied the ${what}.`);
  }

  // Two taps for things that can't be undone.
  function confirmTap(btn, label, fn) {
    if (btn.dataset.armed) {
      delete btn.dataset.armed;
      btn.textContent = label;
      fn();
      return;
    }
    btn.dataset.armed = '1';
    btn.textContent = 'Tap again to confirm';
    setTimeout(() => {
      if (btn.dataset.armed) {
        delete btn.dataset.armed;
        btn.textContent = label;
      }
    }, 3000);
  }

  // ---- rendering -------------------------------------------------------------------------

  const sourceBadge = (field) => {
    const fmt = FORMAT_NAMES[state.source.format || state.feed.format] || 'Feed';
    if (field.source === 'feed') return { text: fmt, cls: 'feed' };
    if (field.source === 'manual') return { text: 'Manual', cls: 'manual' };
    return { text: state.source.state === 'ok' ? 'Manual · not in feed' : 'Manual', cls: 'fallback' };
  };

  function renderStat(el, field) {
    const badge = $('.badge', el);
    const b = sourceBadge(field);
    setText(badge, b.text);
    badge.className = `badge ${b.cls}`;
    setText($('.stat-value', el), field.value === '' ? '—' : field.value);
    el.classList.toggle('is-manual', field.source !== 'feed');
  }

  function render() {
    if (!state) return;
    const c = state.config;
    const f = state.fields;
    const src = state.source;

    // on air
    const air = $('#air');
    air.setAttribute('aria-pressed', String(c.show.bug));
    setText($('#air-text'), c.show.bug ? 'On air' : 'Off air');

    // feed chip
    const lamp = $('#feed-chip .lamp');
    lamp.className = `lamp ${src.state === 'ok' ? 'ok' : src.state === 'error' ? 'warn' : ''}`;
    const fmt = FORMAT_NAMES[src.format] || 'Feed';
    setText($('#feed-chip-text'), {
      ok: `${fmt} live`, connecting: 'Connecting…', error: 'Feed offline', off: 'Feed off',
    }[src.state] || 'Feed');

    // graphics toggles and caption
    for (const input of $$('[data-show]')) input.checked = !!c.show[input.dataset.show];
    setValue($('#caption'), c.caption);

    // teams
    for (const side of ['home', 'away']) {
      const root = $(`.team[data-side="${side}"]`);
      const t = c.teams[side];
      root.style.setProperty('--team', t.color);
      setValue($('.team-name', root), t.name);
      setValue($('.team-color', root), t.color);
      const img = $('.logo-drop img', root);
      const logoUrl = t.logo ? `/logos/${t.logo}` : '';
      if (logoUrl && img.getAttribute('src') !== logoUrl) img.src = logoUrl;
      img.hidden = !logoUrl;
      $('.logo-empty', root).hidden = !!logoUrl;
      $('.logo-remove', root).hidden = !logoUrl;
      renderStat($(`[data-field="${side}Score"]`, root), f[`${side}Score`]);
      renderStat($(`[data-field="${side}Fouls"]`, root), f[`${side}Fouls`]);
    }

    // clock, period, shot clock
    const clockEl = $('[data-field="clock"]');
    renderStat(clockEl, f.clock);
    const go = $('#clock-go');
    setText(go, state.clockRunning ? 'Stop' : 'Start');
    go.classList.toggle('stop', state.clockRunning);
    renderStat($('.clock-card [data-field="period"]'), f.period);
    renderStat($('.clock-card [data-field="shotClock"]'), f.shotClock);
    $('#clock-reset').textContent = `Reset to ${c.periodLength}`;
    setText($('#clock-hint'), f.clock.source === 'feed'
      ? ''
      : 'The game clock is kept here. Space bar starts and stops it while this panel has focus.');

    // feed
    $('#feed-on').checked = c.source.enabled;
    setValue($('#feed-url'), c.source.url);
    setValue($('#stable'), c.source.stableReads);
    setValue($('#interval'), c.source.intervalMs);
    renderFeedStatus();
    renderMapping();

    // position and rules
    for (const b of $$('#position button')) b.setAttribute('aria-pressed', String(b.dataset.value === c.layout.position));
    setValue($('#scale'), c.layout.scale);
    setText($('#scale-out'), `${c.layout.scale}%`);
    setValue($('#offx'), c.layout.offsetX);
    setText($('#offx-out'), `${c.layout.offsetX > 0 ? '+' : ''}${c.layout.offsetX}px`);
    setValue($('#offy'), c.layout.offsetY);
    setText($('#offy-out'), `${c.layout.offsetY > 0 ? '+' : ''}${c.layout.offsetY}px`);
    setValue($('#bonus-at'), c.bonusAt);
    setValue($('#period-length'), c.periodLength);

    // links
    const s = state.server;
    const lan = s.lan && s.lan[0];
    setText($('#scorebug-url'), `${lan || s.local}/scorebug`);
    $('#phone-row').hidden = !lan;
    if (lan) setText($('#phone-url'), `${lan}/control?key=${key}`);
  }

  function renderFeedStatus() {
    const el = $('#feed-status');
    const src = state.source;
    el.classList.toggle('error', src.state === 'error');
    const lamp = document.createElement('span');
    lamp.className = `lamp ${src.state === 'ok' ? 'ok' : src.state === 'error' ? 'warn' : ''}`;
    let text;
    if (src.state === 'ok') {
      const n = state.feed.keys.length;
      text = `Connected to ${FORMAT_NAMES[src.format] || 'the feed'}: ${n} ${n === 1 ? 'box' : 'boxes'}, ${src.latencyMs || 0} ms per reading.`;
    } else if (src.state === 'connecting') text = 'Connecting…';
    else if (src.state === 'error') text = src.error || 'The feed is not answering.';
    else text = 'Not reading a feed. Every field uses the values set here.';
    el.replaceChildren(lamp, document.createTextNode(text));
  }

  let mapSignature = '';
  function renderMapping() {
    const body = $('#map-body');
    const keys = state.feed.keys;
    const ids = Object.keys(state.fields);
    const sig = JSON.stringify([keys, ids.map((id) => state.fields[id].feedKey)]);
    if (sig !== mapSignature) {
      mapSignature = sig;
      body.replaceChildren(...ids.map((id) => {
        const field = state.fields[id];
        const tr = document.createElement('tr');
        tr.dataset.field = id;
        const name = document.createElement('td');
        name.textContent = field.label;
        const pick = document.createElement('td');
        const sel = document.createElement('select');
        sel.setAttribute('aria-label', `Feed box for ${field.label}`);
        sel.append(new Option('Not used', ''));
        for (const k of keys) sel.append(new Option(k, k));
        if (field.feedKey && !keys.includes(field.feedKey)) sel.append(new Option(`${field.feedKey} (not in feed)`, field.feedKey));
        sel.value = field.feedKey || '';
        sel.addEventListener('change', () => update({ map: { [id]: sel.value } }));
        pick.append(sel);
        const reading = document.createElement('td');
        reading.className = 'reading';
        const mode = document.createElement('td');
        const seg = document.createElement('div');
        seg.className = 'segmented';
        for (const [value, label] of [['auto', 'Feed'], ['manual', 'Manual']]) {
          const b = document.createElement('button');
          b.type = 'button';
          b.dataset.value = value;
          b.textContent = label;
          b.addEventListener('click', () => update({ mode: { [id]: value } }));
          seg.append(b);
        }
        mode.append(seg);
        tr.append(name, pick, reading, mode);
        return tr;
      }));
    }
    for (const tr of $$('tr', body)) {
      const field = state.fields[tr.dataset.field];
      const reading = $('.reading', tr);
      const bad = field.raw !== null && /fail/i.test(field.rawState || '');
      setText(reading, field.raw === null ? '—' : `${field.raw === '' ? '(blank)' : field.raw}${field.ignored ? ` · ${field.ignored} skipped` : ''}`);
      reading.classList.toggle('bad', bad);
      for (const b of $$('.segmented button', tr)) b.setAttribute('aria-pressed', String(b.dataset.value === field.mode));
    }
  }

  // ---- wiring ---------------------------------------------------------------------------------

  $('#air').addEventListener('click', () => update({ show: { bug: !state.config.show.bug } }));
  $('#feed-chip').addEventListener('click', () => $('#feed-card').scrollIntoView({ behavior: 'smooth', block: 'start' }));
  for (const input of $$('[data-show]')) {
    input.addEventListener('change', () => update({ show: { [input.dataset.show]: input.checked } }));
  }
  $('#caption').addEventListener('input', debounce((e) => update({ caption: e.target.value }), 300));

  for (const side of ['home', 'away']) {
    const root = $(`.team[data-side="${side}"]`);
    $('.team-name', root).addEventListener('input', debounce((e) => update({ teams: { [side]: { name: e.target.value } } }), 300));
    $('.team-color', root).addEventListener('input', throttle((e) => update({ teams: { [side]: { color: e.target.value } } }), 120));
    const fileInput = $('.logo-drop input', root);
    const upload = async (file) => {
      if (!file) return;
      const res = await api('logo', file, { query: { team: side } });
      if (res.ok) toast('Logo updated.');
    };
    fileInput.addEventListener('change', () => {
      upload(fileInput.files[0]);
      fileInput.value = '';
    });
    const drop = $('.logo-drop', root);
    drop.addEventListener('dragover', (e) => { e.preventDefault(); drop.classList.add('drag'); });
    drop.addEventListener('dragleave', () => drop.classList.remove('drag'));
    drop.addEventListener('drop', (e) => {
      e.preventDefault();
      drop.classList.remove('drag');
      upload(e.dataTransfer.files[0]);
    });
    $('.logo-remove', root).addEventListener('click', () => api('logo', null, { method: 'DELETE', query: { team: side } }));
    for (const b of $$(`[data-field="${side}Score"] .step`, root)) {
      b.addEventListener('click', () => act({ type: 'score', team: side, delta: Number(b.dataset.delta) }));
    }
    for (const b of $$(`[data-field="${side}Fouls"] .step`, root)) {
      b.addEventListener('click', () => act({ type: 'fouls', team: side, delta: Number(b.dataset.delta) }));
    }
  }
  $('#swap').addEventListener('click', () => act({ type: 'swap-teams' }));

  $('#clock-go').addEventListener('click', () => act({ type: 'clock', op: 'toggle' }));
  for (const b of $$('[data-adjust]')) b.addEventListener('click', () => act({ type: 'clock', op: 'adjust', seconds: Number(b.dataset.adjust) }));
  $('#clock-set').addEventListener('submit', async (e) => {
    e.preventDefault();
    const input = $('input', e.target);
    const res = await act({ type: 'clock', op: 'set', value: input.value });
    if (res.ok) input.value = '';
  });
  $('#clock-reset').addEventListener('click', () => act({ type: 'clock', op: 'reset' }));
  for (const b of $$('.clock-card [data-field="period"] .step')) b.addEventListener('click', () => act({ type: 'period', delta: Number(b.dataset.delta) }));
  $('#shot-set').addEventListener('submit', async (e) => {
    e.preventDefault();
    const input = $('input', e.target);
    await update({ manual: { shotClock: input.value } });
    input.value = '';
  });
  $('#shot-clear').addEventListener('click', () => update({ manual: { shotClock: '' } }));
  document.addEventListener('keydown', (e) => {
    if (e.code !== 'Space' || !state || state.fields.clock.source === 'feed') return;
    if (e.target.closest('input, select, textarea, button')) return;
    e.preventDefault();
    act({ type: 'clock', op: 'toggle' });
  });

  $('#feed-on').addEventListener('change', (e) => update({ source: { enabled: e.target.checked } }));
  $('#feed-form').addEventListener('submit', (e) => {
    e.preventDefault();
    update({ source: { url: $('#feed-url').value.trim(), enabled: true } });
  });
  $('#stable').addEventListener('change', (e) => update({ source: { stableReads: Number(e.target.value) } }));
  $('#interval').addEventListener('change', (e) => update({ source: { intervalMs: Number(e.target.value) } }));

  for (const b of $$('#position button')) b.addEventListener('click', () => update({ layout: { position: b.dataset.value } }));
  const slider = (id, keyName, out, fmt) => {
    const el = $(id);
    const send = throttle((v) => update({ layout: { [keyName]: v } }), 80);
    el.addEventListener('input', () => {
      setText($(out), fmt(Number(el.value)));
      send(Number(el.value));
    });
    el.addEventListener('dblclick', () => update({ layout: { [keyName]: keyName === 'scale' ? 100 : 0 } }));
  };
  slider('#scale', 'scale', '#scale-out', (v) => `${v}%`);
  slider('#offx', 'offsetX', '#offx-out', (v) => `${v > 0 ? '+' : ''}${v}px`);
  slider('#offy', 'offsetY', '#offy-out', (v) => `${v > 0 ? '+' : ''}${v}px`);

  const bonus = $('#bonus-at');
  bonus.append(new Option('Off', '0'));
  for (let n = 3; n <= 12; n++) bonus.append(new Option(`${n}${n === 3 ? 'rd' : 'th'} foul${n === 5 ? ' (NFHS quarters)' : n === 7 ? ' (1-and-1 halves)' : ''}`, String(n)));
  bonus.addEventListener('change', () => update({ bonusAt: Number(bonus.value) }));
  $('#period-length').addEventListener('change', (e) => update({ periodLength: e.target.value }));

  $('#add-output').addEventListener('click', () => tellApp({ action: 'new-output', url: state.server.scorebug, name: 'Scorebug' }));
  for (const b of $$('[data-copy]')) {
    b.addEventListener('click', () => copy($(`#${b.dataset.copy}`).textContent, b.dataset.copy === 'phone-url' ? 'phone link' : 'scorebug URL'));
  }
  $('#new-game').addEventListener('click', (e) => confirmTap(e.currentTarget, 'New game…', () => act({ type: 'new-game' })));

  // ---- live updates -------------------------------------------------------------------------------

  $('#preview-frame').src = '/scorebug?preview=1';
  const events = new EventSource(`/events?key=${encodeURIComponent(key)}`);
  events.addEventListener('control', (e) => {
    try {
      state = JSON.parse(e.data);
    } catch {
      return;
    }
    render();
  });
  events.addEventListener('error', () => {
    if (events.readyState !== EventSource.OPEN) {
      $('#feed-chip .lamp').className = 'lamp warn';
      setText($('#feed-chip-text'), 'Reconnecting to Overlay Studio…');
    }
  });
  // The server only sends control state with a valid key: check once.
  fetch(`/api/state?key=${encodeURIComponent(key)}`).then((r) => { if (r.status === 401) blocked(); }).catch(() => {});
})();
