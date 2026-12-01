'use strict';

// Keeps the scorebug in step with the scoreboard: the server pushes the whole
// display state on every change (server-sent events), and this applies it.
// If the connection drops, the last state stays on screen while the browser
// reconnects, so nothing ever flashes off air.

(() => {
  const $ = (sel, root = document) => root.querySelector(sel);
  const stage = $('#stage');
  const bug = $('#bug');
  const teams = {};
  for (const side of ['home', 'away']) {
    const el = $(`.team[data-side="${side}"]`);
    teams[side] = {
      el,
      logoBox: $('.logo', el),
      logo: $('.logo img', el),
      monogram: $('.monogram', el),
      name: $('.name span', el),
      nameBox: $('.name', el),
      score: $('.score', el),
      scoreText: $('.score span', el),
      fouls: $('.strip .fouls b', el),
    };
  }
  const period = $('.period span');
  const periodBox = $('.period');
  const clock = $('.clock span');
  const shot = $('.shot');
  const shotText = $('.shot span');
  const caption = $('#caption');

  // In the control panel's preview, match the panel's dark scheme: Chromium puts an
  // opaque backdrop behind a frame whose color scheme differs from its parent's.
  if (new URLSearchParams(location.search).has('preview')) document.documentElement.style.colorScheme = 'dark';

  // Scale the 1920x1080 stage to the page (720p outputs, the control panel preview).
  function fit() {
    const s = Math.min(window.innerWidth / 1920, window.innerHeight / 1080) || 1;
    stage.style.transform = `scale(${s})`;
    stage.style.left = `${(window.innerWidth - 1920 * s) / 2}px`;
    stage.style.top = `${(window.innerHeight - 1080 * s) / 2}px`;
  }
  window.addEventListener('resize', fit);
  fit();

  // Squeeze text that doesn't fit, the way broadcast graphics condense names.
  function squeeze(span, box, padding) {
    span.style.transform = '';
    const room = box.clientWidth - padding;
    const need = span.scrollWidth;
    if (need > room && need > 0) span.style.transform = `scaleX(${Math.max(0.5, room / need)})`;
  }

  const setText = (el, text) => {
    const t = String(text == null ? '' : text);
    if (el.textContent !== t) el.textContent = t;
  };

  let last = null;

  function render(d) {
    for (const side of ['home', 'away']) {
      const t = teams[side];
      const s = d[side];
      const prev = last && last[side];
      t.el.style.setProperty('--c', s.color);
      t.el.style.setProperty('--ink', inkFor(s.color));
      if (!prev || prev.name !== s.name) {
        setText(t.name, s.name);
        setText(t.monogram, (s.name || '').trim().charAt(0).toUpperCase());
      }
      if (s.logo) {
        if (t.logo.getAttribute('src') !== s.logo) t.logo.src = s.logo;
      } else if (t.logo.hasAttribute('src')) {
        t.logo.removeAttribute('src');
      }
      t.logoBox.classList.toggle('has-logo', !!s.logo);
      setText(t.scoreText, s.score);
      t.score.classList.toggle('big', String(s.score).length >= 3);
      if (prev && Number(s.score) > Number(prev.score)) flash(t.score);
      setText(t.fouls, s.fouls);
      t.el.classList.toggle('bonus', !!s.bonus);
    }
    setText(period, d.period);
    setText(clock, d.clock);
    const shotOn = d.shotClock !== '' && d.shotClock != null;
    if (shotOn) setText(shotText, d.shotClock);
    shot.classList.toggle('on', shotOn);
    shot.classList.toggle('low', shotOn && Number(d.shotClock) <= 5);
    setText(caption, d.caption);

    bug.dataset.position = d.layout.position;
    bug.style.setProperty('--scale', d.layout.scale / 100);
    bug.style.setProperty('--x', `${d.layout.offsetX}px`);
    bug.style.setProperty('--y', `${d.layout.offsetY}px`);
    bug.classList.toggle('caption-on', !!d.show.caption);
    bug.classList.toggle('fouls-on', !!d.show.fouls);

    // Fit text once the font is in.
    for (const side of ['home', 'away']) squeeze(teams[side].name, teams[side].nameBox, 28);
    squeeze(period, periodBox, 16);

    if (bug.classList.contains('on') !== !!d.show.bug) {
      // Let the first frame paint before animating in.
      requestAnimationFrame(() => bug.classList.toggle('on', !!d.show.bug));
    }
    last = d;
  }

  function flash(el) {
    el.classList.remove('flash');
    void el.offsetWidth; // restart the animation
    el.classList.add('flash');
  }

  // White text on dark team colors, near-black on light ones.
  function inkFor(hex) {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex || '');
    if (!m) return '#fff';
    const n = parseInt(m[1], 16);
    const lin = (v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
    const L = 0.2126 * lin(n >> 16) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
    return L > 0.45 ? '#111' : '#fff';
  }

  // Measure and show text only once its font is in (team names can pull in
  // more of the font at any time), and never drop the newest state meanwhile.
  let pending = null;
  const apply = (d) => {
    pending = d;
    if (document.fonts && document.fonts.status !== 'loaded') {
      document.fonts.ready.then(() => {
        if (!pending) return;
        const next = pending;
        pending = null;
        render(next);
      });
      return;
    }
    pending = null;
    render(d);
  };

  const events = new EventSource('/events');
  events.addEventListener('display', (e) => {
    try { apply(JSON.parse(e.data)); } catch { /* keep what's on screen */ }
  });
})();
