/*
 * Quiver's graphics runtime: turns templates (JSON) into animated
 * HTML on a 1920x1080 stage. The same file draws the output (in the page each
 * output captures), the app's preview and program monitors, and template
 * thumbnails, so what you see in the app is what goes out.
 *
 * A template is { id, name, category, layer, size, origin, fields, elements,
 * in, out }. Elements are positioned boxes (group, rect, text, image, shape,
 * ticker, rotator, timer) whose properties may hold bindings:
 * "{game.home.score}", "{name|upper}". Each element can animate in and out (a preset name or
 * keyframes), show and hide with a binding ("show": "{game.showFouls}"), and
 * react when a bound value changes ("change": "pop").
 *
 * Animations use the Web Animations API, which the output page steps frame by
 * frame, so nothing here depends on timers except tickers, rotators and
 * timers (clocks and countdowns, which follow the wall clock).
 */
(function (global) {
  'use strict';

  const EASE = {
    linear: 'linear',
    in: 'cubic-bezier(.42,0,1,1)',
    out: 'cubic-bezier(0,0,.58,1)',
    inout: 'cubic-bezier(.42,0,.58,1)',
    arrive: 'cubic-bezier(.16,1,.3,1)',
    leave: 'cubic-bezier(.7,0,.84,0)',
    pop: 'cubic-bezier(.2,1.6,.4,1)',
    smooth: 'cubic-bezier(.65,0,.35,1)',
    back: 'cubic-bezier(.34,1.56,.64,1)',
  };

  // ---- values and bindings -------------------------------------------------------------

  function getPath(obj, path) {
    let cur = obj;
    for (const part of path.split('.')) {
      if (cur === null || cur === undefined) return undefined;
      const m = /^([^[\]]*)((?:\[\d+\])*)$/.exec(part);
      if (!m) return undefined;
      if (m[1] !== '') cur = cur[m[1]];
      for (const idx of m[2].match(/\d+/g) || []) {
        if (cur === null || cur === undefined) return undefined;
        cur = cur[Number(idx)];
      }
    }
    return cur;
  }

  function truthy(v) {
    if (Array.isArray(v)) return v.length > 0;
    if (v === null || v === undefined || v === false || v === 0) return false;
    const s = String(v).trim().toLowerCase();
    return !(s === '' || s === '0' || s === 'false' || s === 'no' || s === 'off');
  }

  function toList(v) {
    if (Array.isArray(v)) return v.map((x) => (x && typeof x === 'object' ? x : String(x))).filter((x) => x !== '');
    if (v === null || v === undefined) return [];
    return String(v)
      .split(/\n|\|/)
      .map((s) => s.trim())
      .filter(Boolean);
  }

  /** The lines of a long text, without the empty ones. */
  function lines(v) {
    if (Array.isArray(v)) return v.map(String);
    return String(v ?? '')
      .split('\n')
      .map((s) => s.trim())
      .filter(Boolean);
  }

  // ---- clocks and countdowns ---------------------------------------------------------------

  /** 4:59, or 1:04:59 over an hour. */
  function duration(ms, up) {
    const total = Math.max(0, up ? Math.floor(ms / 1000) : Math.ceil(ms / 1000));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const sec = String(total % 60).padStart(2, '0');
    return h ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
  }

  /** The time of day: "7:42" (12-hour), with "a" "7:42 PM", with "H" "19:42", with "ss" seconds too. */
  function timeOfDay(now, format) {
    const f = String(format || 'h:mm');
    const d = new Date(now);
    const h24 = d.getHours();
    const h = /H/.test(f) ? String(h24).padStart(2, '0') : String(h24 % 12 || 12);
    let t = `${h}:${String(d.getMinutes()).padStart(2, '0')}`;
    if (/ss/.test(f)) t += `:${String(d.getSeconds()).padStart(2, '0')}`;
    if (/a/i.test(f) && !/H/.test(f)) t += h24 < 12 ? ' AM' : ' PM';
    return t;
  }

  /**
   * Today's time for "7:00 PM", "7pm", "19:00" or "7:30". Without AM or PM,
   * the next of the two (7:00 at 6:30 in the evening is 7:00 PM).
   */
  function timeToday(text, now) {
    const m = /^\s*(\d{1,2})(?::(\d{2}))?\s*([ap])?\.?\s*m?\.?\s*$/i.exec(String(text || ''));
    if (!m) return null;
    let h = parseInt(m[1], 10);
    const min = parseInt(m[2] || '0', 10);
    if (h > 23 || min > 59) return null;
    const at = (hour) => {
      const d = new Date(now);
      d.setHours(hour, min, 0, 0);
      return d.getTime();
    };
    if (m[3]) {
      if (h > 12) return null;
      h = (h % 12) + (m[3].toLowerCase() === 'p' ? 12 : 0);
      return at(h);
    }
    if (h >= 12) return at(h);
    const morning = at(h);
    return morning > now - 60000 ? morning : at(h + 12);
  }

  function parseColor(c) {
    const s = String(c || '').trim();
    let m = /^#([0-9a-f]{3})$/i.exec(s);
    if (m) return m[1].split('').map((x) => parseInt(x + x, 16));
    m = /^#([0-9a-f]{6})$/i.exec(s);
    if (m) return [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16));
    m = /^rgba?\(([^)]+)\)$/i.exec(s);
    if (m) return m[1].split(',').slice(0, 3).map((x) => Math.round(parseFloat(x)));
    return null;
  }

  const hex = (rgb) => '#' + rgb.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');

  /** `p` of color `a`, the rest of `b` (like the scorebug's shades). */
  function mix(a, b, p) {
    const x = parseColor(a);
    const y = parseColor(b);
    if (!x || !y) return a;
    return hex(x.map((v, i) => v * p + y[i] * (1 - p)));
  }

  /** White text on dark colors, near-black on light ones. */
  function ink(c) {
    const rgb = parseColor(c);
    if (!rgb) return '#ffffff';
    const lin = (v) => {
      const x = v / 255;
      return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
    };
    const l = 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
    return l > 0.45 ? '#111111' : '#ffffff';
  }

  function ordinal(v) {
    const n = parseInt(v, 10);
    if (isNaN(n)) return v;
    const s = ['th', 'st', 'nd', 'rd'];
    const r = n % 100;
    return n + (s[(r - 20) % 10] || s[r] || s[0]);
  }

  const FILTERS = {
    upper: (v) => (v == null ? v : String(v).toUpperCase()),
    lower: (v) => (v == null ? v : String(v).toLowerCase()),
    trim: (v) => (v == null ? v : String(v).trim()),
    default: (v, a) => (truthy(v) ? v : a.join(':')),
    if: (v, a) => (truthy(v) ? a[0] || '' : a[1] || ''),
    not: (v) => !truthy(v),
    eq: (v, a) => String(v) === a.join(':'),
    ne: (v, a) => String(v) !== a.join(':'),
    gt: (v, a) => parseFloat(v) > parseFloat(a[0]),
    lt: (v, a) => parseFloat(v) < parseFloat(a[0]),
    lte: (v, a) => parseFloat(v) <= parseFloat(a[0]),
    mix: (v, a) => mix(v, a[0] || '#000', a[1] === undefined ? 0.5 : parseFloat(a[1])),
    ink: (v) => ink(v),
    alpha: (v, a) => {
      const rgb = parseColor(v);
      return rgb ? `rgba(${rgb.join(',')},${parseFloat(a[0])})` : v;
    },
    pad: (v, a) => String(v ?? '').padStart(parseInt(a[0], 10) || 2, a[1] || '0'),
    add: (v, a) => {
      const n = parseFloat(v);
      return isNaN(n) ? v : n + parseFloat(a[0] || 0);
    },
    ordinal: (v) => ordinal(v),
    first: (v) => toList(v)[0],
    count: (v) => toList(v).length,
    // One of a list: nth counts items (lines or | separated), line counts
    // lines only, so a line can hold parts ("23, Jordan Smith, Guard").
    nth: (v, a) => toList(v)[parseInt(a[0], 10) || 0] ?? '',
    line: (v, a) => lines(v)[parseInt(a[0], 10) || 0] ?? '',
    part: (v, a) => String(v ?? '').split(a.length > 1 ? a.slice(1).join(':') : ',').map((x) => x.trim())[parseInt(a[0], 10) || 0] ?? '',
    // The same part of every line, as a list (for a rotator: "{accounts|col:1}").
    col: (v, a) => lines(v).map((l) => l.split(a.length > 1 ? a.slice(1).join(':') : ',').map((x) => x.trim())[parseInt(a[0], 10) || 0] ?? ''),
    mul: (v, a) => {
      const n = parseFloat(v);
      return isNaN(n) ? v : n * parseFloat(a[0] ?? 1);
    },
    // No less than, no more than: {logos|count|min:6}.
    max: (v, a) => {
      const n = parseFloat(v);
      return isNaN(n) ? v : Math.max(n, parseFloat(a[0] ?? 0));
    },
    min: (v, a) => {
      const n = parseFloat(v);
      return isNaN(n) ? v : Math.min(n, parseFloat(a[0] ?? 0));
    },
    join: (v, a) => toList(v).join(a.length ? a.join(':') : ', '),
    initial: (v) => String(v ?? '').trim().charAt(0).toUpperCase(),
  };

  function evalExpr(expr, scope) {
    const parts = expr.split('|').map((s) => s.trim());
    const head = parts.shift();
    let v;
    const lit = /^(['"])(.*)\1$/.exec(head);
    if (lit) v = lit[2];
    else if (/^-?\d+(\.\d+)?$/.test(head)) v = parseFloat(head);
    else v = getPath(scope, head);
    for (const f of parts) {
      const [name, ...args] = f.split(':');
      const fn = FILTERS[name.trim()];
      if (fn) v = fn(v, args.map((x) => x.trim()));
    }
    return v;
  }

  const WHOLE = /^\{([^{}]+)\}$/;
  const BIND = /\{([^{}]+)\}/g;

  /** Fill a value's bindings. A value that is one binding keeps its type. */
  function fill(value, scope) {
    if (typeof value !== 'string' || value.indexOf('{') < 0) return value;
    const whole = WHOLE.exec(value);
    if (whole) return evalExpr(whole[1], scope);
    return value.replace(BIND, (_, e) => {
      const v = evalExpr(e, scope);
      return v === null || v === undefined ? '' : String(v);
    });
  }

  const bound = (v) => typeof v === 'string' && v.indexOf('{') >= 0;

  // ---- animation ------------------------------------------------------------------------

  function presetFrames(name, o) {
    const d = o.distance ?? 60;
    switch (name) {
      case 'fade':
        return [{ opacity: 0 }, { opacity: 1 }];
      case 'slide-left':
        return [{ translate: `${d}px 0`, opacity: 0 }, { translate: '0 0', opacity: 1 }];
      case 'slide-right':
        return [{ translate: `${-d}px 0`, opacity: 0 }, { translate: '0 0', opacity: 1 }];
      case 'slide-up':
        return [{ translate: `0 ${d}px`, opacity: 0 }, { translate: '0 0', opacity: 1 }];
      case 'slide-down':
        return [{ translate: `0 ${-d}px`, opacity: 0 }, { translate: '0 0', opacity: 1 }];
      case 'push-up':
        return [{ translate: '0 100%' }, { translate: '0 0' }];
      case 'push-down':
        return [{ translate: '0 -100%' }, { translate: '0 0' }];
      case 'push-left':
        return [{ translate: '100% 0' }, { translate: '0 0' }];
      case 'push-right':
        return [{ translate: '-100% 0' }, { translate: '0 0' }];
      case 'wipe-right':
        return [{ clipPath: 'inset(0 100% 0 0)' }, { clipPath: 'inset(0 0% 0 0)' }];
      case 'wipe-left':
        return [{ clipPath: 'inset(0 0 0 100%)' }, { clipPath: 'inset(0 0 0 0%)' }];
      case 'wipe-down':
        return [{ clipPath: 'inset(0 0 100% 0)' }, { clipPath: 'inset(0 0 0% 0)' }];
      case 'wipe-up':
        return [{ clipPath: 'inset(100% 0 0 0)' }, { clipPath: 'inset(0% 0 0 0)' }];
      case 'wipe-center':
        return [{ clipPath: 'inset(0 50% 0 50%)' }, { clipPath: 'inset(0 0% 0 0%)' }];
      case 'wipe-middle':
        return [{ clipPath: 'inset(50% 0 50% 0)' }, { clipPath: 'inset(0% 0 0% 0)' }];
      case 'grow-x':
        return [{ scale: '0 1' }, { scale: '1 1' }];
      case 'grow-y':
        return [{ scale: '1 0' }, { scale: '1 1' }];
      case 'zoom':
        return [{ scale: '0.6', opacity: 0 }, { scale: '1', opacity: 1 }];
      case 'pop':
        return [{ scale: '0.4', opacity: 0 }, { scale: '1', opacity: 1 }];
      case 'flip':
        return [{ rotate: 'x 90deg', opacity: 0 }, { rotate: 'x 0deg', opacity: 1 }];
      case 'blur':
        return [{ filter: 'blur(12px)', opacity: 0 }, { filter: 'blur(0px)', opacity: 1 }];
      default:
        return null;
    }
  }

  const PRESET_EASE = { pop: 'pop', flip: 'arrive', 'grow-x': 'arrive', 'grow-y': 'arrive' };

  /** A normalized animation: { frames, duration, delay, easing, origin } or null. */
  function animSpec(spec, phase) {
    if (!spec) return null;
    if (typeof spec === 'string') spec = { preset: spec };
    if (spec.preset === 'none') return null;
    let frames = spec.keyframes || null;
    if (!frames && (spec.from || spec.to)) frames = [cssFrame(spec.from || {}), cssFrame(spec.to || {})];
    if (!frames && spec.preset) frames = presetFrames(spec.preset, spec);
    if (!frames) return null;
    const out = phase === 'out';
    const ease = spec.ease || (out ? 'leave' : PRESET_EASE[spec.preset] || 'arrive');
    return {
      frames: out ? frames.slice().reverse() : frames,
      duration: spec.duration ?? (out ? 400 : 550),
      delay: spec.delay || 0,
      easing: EASE[ease] || ease,
      origin: spec.origin || null,
    };
  }

  /** Friendly keyframe names (translateX, scale, clip...) to CSS. */
  function cssFrame(f) {
    const o = {};
    const tx = f.translateX ?? f.x;
    const ty = f.translateY ?? f.y;
    if (tx !== undefined || ty !== undefined) o.translate = `${px(tx || 0)} ${px(ty || 0)}`;
    if (f.scale !== undefined || f.scaleX !== undefined || f.scaleY !== undefined) {
      o.scale = `${f.scaleX ?? f.scale ?? 1} ${f.scaleY ?? f.scale ?? 1}`;
    }
    if (f.rotate !== undefined) o.rotate = `${f.rotate}deg`;
    if (f.opacity !== undefined) o.opacity = f.opacity;
    if (f.clip !== undefined) o.clipPath = f.clip;
    if (f.blur !== undefined) o.filter = `blur(${f.blur}px)`;
    return o;
  }

  const px = (v) => (typeof v === 'number' ? `${v}px` : String(v));

  function play(el, a, fillMode) {
    if (!a || !el.animate) return null;
    if (a.origin) el.style.transformOrigin = a.origin;
    return el.animate(a.frames, { duration: a.duration, delay: a.delay, easing: a.easing, fill: fillMode || 'both' });
  }

  const endOf = (a) => (a ? a.delay + a.duration : 0);

  function stopAnims(el) {
    for (const a of el.getAnimations ? el.getAnimations() : []) if (!a.__ogLoop) a.cancel();
  }

  // ---- element styles ---------------------------------------------------------------------

  function gradient(g, scope) {
    if (!g || typeof g !== 'object') return fill(g, scope) || 'transparent';
    const stops = (g.stops || []).map(([pos, color]) => `${fill(color, scope)} ${pos * 100}%`).join(', ');
    return `linear-gradient(${g.angle ?? 180}deg, ${stops})`;
  }

  function shadowCss(s, scope) {
    if (!s) return '';
    if (typeof s === 'string') return fill(s, scope);
    return `${s.x || 0}px ${s.y || 0}px ${s.blur || 0}px ${s.spread || 0}px ${fill(s.color || 'rgba(0,0,0,.35)', scope)}`;
  }

  const SHAPES = {
    'triangle-left': 'polygon(100% 0, 0 50%, 100% 100%)',
    'triangle-right': 'polygon(0 0, 100% 50%, 0 100%)',
    'triangle-up': 'polygon(50% 0, 100% 100%, 0 100%)',
    'triangle-down': 'polygon(0 0, 100% 0, 50% 100%)',
    diamond: 'polygon(50% 0, 100% 50%, 50% 100%, 0 50%)',
    chevron: 'polygon(0 0, 70% 0, 100% 50%, 70% 100%, 0 100%, 30% 50%)',
    slant: 'polygon(12% 0, 100% 0, 88% 100%, 0 100%)',
    ellipse: 'ellipse(50% 50% at 50% 50%)',
    football: 'polygon(0 50%, 8% 30%, 20% 14%, 35% 4%, 50% 0, 65% 4%, 80% 14%, 92% 30%, 100% 50%, 92% 70%, 80% 86%, 65% 96%, 50% 100%, 35% 96%, 20% 86%, 8% 70%)',
  };

  // ---- one graphic on air ------------------------------------------------------------------

  let uid = 0;

  class Graphic {
    constructor(stage, layerEl, tpl, item, opts) {
      this.stage = stage;
      this.tpl = tpl;
      this.item = item;
      this.instant = !!(opts && opts.instant);
      // The designer shows every part, whatever its "show" binding says.
      this.showAll = !!(opts && opts.showAll);
      this.binders = [];
      this.timers = [];
      this.nodes = [];
      this.gone = false;
      this.id = ++uid;
      // When it was drawn: timers count from here when the app doesn't say
      // when it went on air.
      this.born = Date.now();
      this.root = document.createElement('div');
      this.root.className = 'og-item';
      this.root.dataset.template = tpl.id || '';
      this.inner = document.createElement('div');
      this.inner.className = 'og-inner';
      this.root.appendChild(this.inner);
      for (const spec of tpl.elements || []) this.nodes.push(this.build(spec, this.inner));
      layerEl.appendChild(this.root);
      this.place();
      this.refresh(true);
    }

    /** What bindings see: the stage's data, the template's fields, team shortcuts. */
    scope() {
      const ctx = this.stage.context || {};
      const s = Object.assign({}, ctx);
      const given = (this.item && this.item.fields) || {};
      const fields = {};
      // A field left empty shows the template's sample, except in a graphic
      // linked to a roster: there an empty cell in the spreadsheet stays empty.
      const linked = !!given.roster;
      for (const f of this.tpl.fields || []) {
        let v = given[f.id];
        if (v === undefined || v === null || (v === '' && !(linked && f.id in given))) v = f.default ?? '';
        fields[f.id] = fill(v, ctx);
      }
      for (const [k, v] of Object.entries(given)) if (!(k in fields)) fields[k] = v;
      Object.assign(s, fields);
      s.fields = fields;
      for (const f of this.tpl.fields || []) {
        if (f.type === 'team') s[f.id] = (ctx.game && ctx.game[fields[f.id] === 'away' ? 'away' : 'home']) || {};
      }
      return s;
    }

    place() {
      const it = this.item || {};
      const k = (it.scale || 100) / 100;
      const origin = this.tpl.origin || [960, 540];
      this.inner.style.transformOrigin = `${origin[0]}px ${origin[1]}px`;
      const t = `translate(${it.x || 0}px, ${it.y || 0}px) scale(${k})`;
      if (this.inner.style.transform !== t) this.inner.style.transform = t;
    }

    update(item) {
      this.item = item;
      this.place();
      this.refresh(false);
    }

    refresh(initial) {
      if (this.gone) return;
      const scope = this.scope();
      for (const b of this.binders) b(scope, initial);
    }

    // Build an element (and its children) and register its bindings.
    build(spec, parent) {
      const el = document.createElement('div');
      el.className = `og-el og-${spec.type || 'group'}`;
      if (spec.id) el.dataset.id = spec.id;
      const node = { spec, el, kids: [], shown: true, inAnim: animSpec(spec.in, 'in'), outAnim: animSpec(spec.out || spec.in, 'out') };
      const geo = ['x', 'y', 'w', 'h'];
      const setGeo = (scope) => {
        const v = geo.map((k) => fill(spec[k], scope));
        if (v[0] !== undefined) el.style.left = px(v[0]);
        if (v[1] !== undefined) el.style.top = px(v[1]);
        if (v[2] !== undefined) el.style.width = px(v[2]);
        if (v[3] !== undefined) el.style.height = px(v[3]);
      };
      if (geo.some((k) => bound(spec[k]))) this.binders.push((s) => setGeo(s));
      else setGeo({});
      if (spec.rotate) el.style.rotate = `${spec.rotate}deg`;
      if (spec.origin) el.style.transformOrigin = spec.origin;
      if (spec.clip) el.style.overflow = 'hidden';
      if (spec.opacity !== undefined) this.bindStyle(el, 'opacity', spec.opacity);
      if (spec.shadow) this.binders.push((s) => (el.style.boxShadow = shadowCss(spec.shadow, s)));
      if (spec.blend) el.style.mixBlendMode = spec.blend;
      if (spec.style) for (const [k, v] of Object.entries(spec.style)) this.bindStyle(el, k, v);

      // Any element can have a fill, rounded corners and a border.
      if (spec.fill !== undefined) {
        if (bound(spec.fill) || (spec.fill && typeof spec.fill === 'object')) this.binders.push((s) => (el.style.background = gradient(spec.fill, s)));
        else el.style.background = spec.fill;
      }
      if (spec.radius !== undefined) this.bindStyle(el, 'borderRadius', spec.radius, px);
      if (spec.border) this.binders.push((s) => (el.style.border = `${spec.border.width || 1}px solid ${fill(spec.border.color || '#fff', s)}`));
      switch (spec.type) {
        case 'rect':
          break;
        case 'shape':
          el.style.clipPath = SHAPES[spec.shape] || (spec.shape === 'circle' ? 'circle(50%)' : 'none');
          break;
        case 'text':
          this.buildText(node);
          break;
        case 'image':
          this.buildImage(node);
          break;
        case 'ticker':
          this.buildTicker(node);
          break;
        case 'rotator':
          this.buildRotator(node);
          break;
        case 'timer':
          this.buildTimer(node);
          break;
        default:
          for (const k of spec.children || []) node.kids.push(this.build(k, el));
      }
      if (spec.hidden) {
        // Turned off in the designer: never shown.
        el.style.display = 'none';
        node.shown = false;
      } else if (spec.show !== undefined) this.bindShow(node);
      if (spec.react) this.bindReact(node);
      if (spec.loop && !this.instant) {
        const a = animSpec(spec.loop, 'in');
        if (a) {
          const anim = el.animate(a.frames, { duration: a.duration, delay: a.delay, easing: a.easing, iterations: Infinity, direction: spec.loop.alternate ? 'alternate' : 'normal' });
          anim.__ogLoop = true;
        }
      }
      parent.appendChild(el);
      return node;
    }

    bindStyle(el, prop, value, fmt) {
      const set = (s) => {
        const v = fill(value, s);
        el.style[prop] = fmt ? fmt(v) : v;
      };
      if (bound(value)) this.binders.push(set);
      else set({});
    }

    textStyle(t, spec) {
      // A font that isn't on this computer falls back to Roboto, not the browser's serif.
      if (spec.font) t.style.fontFamily = `"${String(spec.font).replace(/["\\]/g, '')}", Roboto, "Helvetica Neue", sans-serif`;
      if (spec.weight) t.style.fontWeight = spec.weight;
      if (spec.size) t.style.fontSize = px(spec.size);
      if (spec.spacing !== undefined) t.style.letterSpacing = `${spec.spacing}em`;
      if (spec.italic) t.style.fontStyle = 'italic';
      if (spec.tabular) t.style.fontVariantNumeric = 'tabular-nums';
      if (spec.case === 'upper') t.style.textTransform = 'uppercase';
      if (spec.case === 'lower') t.style.textTransform = 'lowercase';
      if (spec.textShadow) t.style.textShadow = typeof spec.textShadow === 'string' ? spec.textShadow : `${spec.textShadow.x || 0}px ${spec.textShadow.y || 0}px ${spec.textShadow.blur || 0}px ${spec.textShadow.color || 'rgba(0,0,0,.4)'}`;
    }

    buildText(node, textOf) {
      const { spec, el } = node;
      el.style.justifyContent = { left: 'flex-start', right: 'flex-end' }[spec.align] || 'center';
      el.style.alignItems = { top: 'flex-start', bottom: 'flex-end' }[spec.valign] || 'center';
      const pad = Array.isArray(spec.padding) ? spec.padding : [spec.padding || 0, spec.padding || 0];
      if (pad[0] || pad[1]) el.style.padding = `0 ${pad[1]}px 0 ${pad[0]}px`;
      const t = document.createElement('span');
      t.className = 'og-t';
      t.style.transformOrigin = { left: '0 50%', right: '100% 50%' }[spec.align] || '50% 50%';
      if (spec.lines) {
        t.style.whiteSpace = 'pre-line';
        t.style.textAlign = spec.align || 'center';
        if (spec.leading) t.style.lineHeight = spec.leading;
      }
      this.textStyle(t, spec);
      el.appendChild(t);
      node.t = t;
      if (bound(spec.color)) this.binders.push((s) => (t.style.color = fill(spec.color, s)));
      else if (spec.color) t.style.color = spec.color;
      let last = null;
      let scope = null;
      const textFor = textOf || ((s) => fill(spec.text ?? '', s));
      const run = (s, initial) => {
        scope = s;
        const v = textFor(s);
        const text = v === null || v === undefined ? '' : String(v);
        if (text === last) return;
        const before = last;
        last = text;
        t.textContent = text;
        this.fitText(node);
        if (!initial && before !== null && spec.change && !this.instant) {
          const up = parseFloat(text) > parseFloat(before);
          if (!spec.changeUp || up) {
            const a = animSpec(spec.change, 'in');
            if (a) {
              stopAnims(t);
              play(t, Object.assign({}, a, { duration: spec.changeDuration || a.duration }), 'none');
            }
            if (spec.flash) this.flash(node);
          }
        }
      };
      this.binders.push(run);
      // A timer redraws its text from the last data it was given.
      node.retext = () => scope && run(scope, false);
    }

    /**
     * A clock or countdown: text that follows the wall clock. "mode" is
     * "down" (count down "minutes" from when it went on air), "until" (count
     * down to the time of day in "to"), "up" (count up from when it went on
     * air) or "clock" (the time of day, as "format" says). At zero it shows
     * "done" (or 0:00).
     */
    buildTimer(node) {
      const spec = node.spec;
      this.buildText(node, (s) => this.timerText(spec, s));
      if (this.instant) return;
      const id = setInterval(() => node.retext && node.retext(), 200);
      this.timers.push(() => clearInterval(id));
    }

    timerText(spec, s) {
      const mode = String(fill(spec.mode ?? 'down', s) || 'down').toLowerCase();
      const now = this.instant ? this.born : Date.now();
      if (mode === 'clock') return timeOfDay(now, fill(spec.format, s));
      const since = Number(this.item && this.item.since) || this.born;
      let ms;
      if (mode === 'up') return duration(now - since, true);
      if (mode === 'until') {
        const target = timeToday(fill(spec.to, s), this.born);
        ms = target === null ? 0 : target - now;
      } else {
        const minutes = parseFloat(fill(spec.minutes ?? 5, s)) || 0;
        ms = minutes * 60000 - (this.instant ? 0 : now - since);
      }
      if (ms > 0) return duration(ms, false);
      const done = fill(spec.done ?? '', s);
      return done === null || done === undefined || done === '' ? '0:00' : String(done);
    }

    /** Squeeze (narrow) or shrink text that doesn't fit its box. */
    fitText(node) {
      const { spec, el, t } = node;
      const fit = spec.fit || 'squeeze';
      if (fit === 'none' || spec.lines) return;
      t.style.transform = '';
      if (fit === 'shrink' && spec.size) t.style.fontSize = px(spec.size);
      const pad = Array.isArray(spec.padding) ? spec.padding[0] + spec.padding[1] : 2 * (spec.padding || 0);
      const avail = (parseFloat(el.style.width) || el.clientWidth) - pad;
      if (!avail) return;
      const need = t.offsetWidth;
      if (!need || need <= avail) return;
      if (fit === 'shrink' && spec.size) {
        t.style.fontSize = px(Math.max(8, (spec.size * avail) / need));
      } else {
        t.style.transform = `scaleX(${avail / need})`;
      }
    }

    /** A sheen across the element (a point scored). */
    flash(node) {
      const sheen = document.createElement('div');
      sheen.className = 'og-sheen';
      node.el.appendChild(sheen);
      const a = sheen.animate([{ translate: '-120% 0' }, { translate: '120% 0' }], { duration: 700, easing: EASE.out, fill: 'both' });
      a.onfinish = () => sheen.remove();
    }

    buildImage(node) {
      const { spec, el } = node;
      const img = document.createElement('img');
      img.alt = '';
      img.draggable = false;
      img.style.objectFit = spec.fit || 'contain';
      if (spec.align) img.style.objectPosition = spec.align;
      if (spec.dropShadow) img.style.filter = `drop-shadow(${spec.dropShadow})`;
      el.appendChild(img);
      let last = null;
      this.binders.push((s) => {
        const src = String(fill(spec.src ?? '', s) ?? '');
        if (src === last) return;
        last = src;
        img.style.visibility = src ? '' : 'hidden';
        if (src) img.src = this.stage.media(src);
        else img.removeAttribute('src');
      });
    }

    buildTicker(node) {
      const { spec, el } = node;
      el.style.overflow = 'hidden';
      const strip = document.createElement('div');
      strip.className = 'og-ticker-strip';
      el.appendChild(strip);
      let last = null;
      node.retick = () => (last = null);
      this.binders.push((s) => {
        const items = toList(fill(spec.items ?? '', s)).map((x) => (typeof x === 'object' ? x.text || Object.values(x)[0] : x));
        const key = items.join('\u0001');
        if (key === last) return;
        last = key;
        this.runTicker(node, strip, items);
      });
    }

    runTicker(node, strip, items) {
      const { spec, el } = node;
      for (const a of strip.getAnimations ? strip.getAnimations() : []) a.cancel();
      strip.textContent = '';
      if (!items.length) return;
      const copy = () => {
        const c = document.createElement('div');
        c.className = 'og-ticker-copy';
        for (const it of items) {
          const span = document.createElement('span');
          span.className = 'og-ticker-item';
          span.textContent = it;
          this.textStyle(span, spec);
          if (spec.color) span.style.color = spec.color;
          c.appendChild(span);
          const sep = document.createElement('span');
          sep.className = 'og-ticker-sep';
          sep.textContent = spec.separator ?? '•';
          this.textStyle(sep, spec);
          sep.style.color = spec.separatorColor || spec.color || '';
          sep.style.padding = `0 ${spec.gap ?? 36}px`;
          c.appendChild(sep);
        }
        return c;
      };
      const first = copy();
      strip.appendChild(first);
      const box = parseFloat(el.style.width) || el.clientWidth || 1920;
      const one = first.offsetWidth || 1;
      const n = Math.ceil(box / one) + 1;
      for (let i = 0; i < n; i++) strip.appendChild(copy());
      if (this.instant && spec.still !== false) return;
      const speed = spec.speed || 140;
      // Enter from the right edge, then loop seamlessly one copy at a time.
      const enter = strip.animate([{ translate: `${box}px 0` }, { translate: '0 0' }], { duration: (box / speed) * 1000, easing: 'linear' });
      enter.onfinish = () => {
        if (this.gone) return;
        strip.animate([{ translate: '0 0' }, { translate: `${-one}px 0` }], { duration: (one / speed) * 1000, iterations: Infinity, easing: 'linear' });
      };
    }

    buildRotator(node) {
      const { spec, el } = node;
      let last = null;
      let slides = [];
      let index = 0;
      let timer = null;
      const kind = spec.kind || 'image';
      // Text slides can have a small caption over them ("captions": a second list).
      let captions = [];
      let captionColor = '';
      const make = (item, i) => {
        const d = document.createElement('div');
        d.className = 'og-slide';
        if (kind === 'image') {
          const img = document.createElement('img');
          img.alt = '';
          img.style.objectFit = spec.fit || 'contain';
          img.src = this.stage.media(typeof item === 'object' ? item.image || item.logo || '' : item);
          d.appendChild(img);
        } else {
          const side = { left: 'flex-start', right: 'flex-end' }[spec.align] || 'center';
          d.style.justifyContent = side;
          const t = document.createElement('span');
          t.className = 'og-t';
          t.textContent = typeof item === 'object' ? item.text || item.name || '' : item;
          this.textStyle(t, spec);
          if (spec.color) t.style.color = fill(spec.color, {});
          const cap = captions[i];
          if (cap) {
            const pair = document.createElement('div');
            pair.className = 'og-slide-pair';
            pair.style.alignItems = side;
            const c = document.createElement('span');
            c.className = 'og-t';
            c.textContent = cap;
            this.textStyle(c, spec);
            c.style.fontSize = px(spec.captionSize || Math.round((spec.size || 30) * 0.5));
            c.style.letterSpacing = `${spec.captionSpacing ?? 0.1}em`;
            c.style.textTransform = 'uppercase';
            c.style.color = captionColor || t.style.color;
            pair.append(c, t);
            d.appendChild(pair);
          } else {
            d.appendChild(t);
          }
        }
        return d;
      };
      const show = (i, animate) => {
        slides.forEach((d, j) => {
          stopAnims(d);
          if (j === i) {
            d.style.opacity = '1';
            if (animate) play(d, animSpec(spec.transition || 'fade', 'in'));
          } else if (d.style.opacity === '1' && animate) {
            const a = play(d, animSpec(spec.transition || 'fade', 'out'));
            if (a) a.onfinish = () => (d.style.opacity = '0');
            else d.style.opacity = '0';
          } else {
            d.style.opacity = '0';
          }
        });
      };
      let secs = 6;
      const schedule = () => {
        clearTimeout(timer);
        if (slides.length < 2 || this.instant || this.gone) return;
        timer = setTimeout(() => {
          index = (index + 1) % slides.length;
          show(index, true);
          schedule();
        }, secs * 1000);
      };
      this.timers.push(() => clearTimeout(timer));
      this.binders.push((s) => {
        secs = Math.max(1, parseFloat(fill(spec.seconds ?? 6, s)) || 6);
        const items = toList(fill(spec.items ?? '', s));
        captions = spec.captions ? toList(fill(spec.captions, s)).map(String) : [];
        captionColor = spec.captionColor ? String(fill(spec.captionColor, s) || '') : '';
        const key = JSON.stringify([items, captions, captionColor]);
        if (key === last) return;
        last = key;
        el.textContent = '';
        slides = items.map(make);
        for (const d of slides) el.appendChild(d);
        index = 0;
        show(0, false);
        schedule();
      });
    }

    bindShow(node) {
      const { spec, el } = node;
      this.binders.push((s, initial) => {
        const on = this.showAll || truthy(fill(spec.show, s));
        if (on === node.shown && !initial) return;
        const was = node.shown;
        node.shown = on;
        if (initial || this.instant) {
          el.style.display = on ? '' : 'none';
          return;
        }
        if (on && !was) {
          stopAnims(el);
          el.style.display = '';
          play(el, node.inAnim || animSpec('fade', 'in'));
          this.refitTexts(node);
        } else if (!on && was) {
          stopAnims(el);
          const a = play(el, node.outAnim || animSpec('fade', 'out'));
          if (a) a.onfinish = () => { if (!node.shown) el.style.display = 'none'; };
          else el.style.display = 'none';
        }
      });
    }

    refitTexts(node) {
      if (node.t) this.fitText(node);
      for (const k of node.kids) this.refitTexts(k);
    }

    /** Measure again (web fonts finished loading). */
    refit() {
      const walk = (n) => {
        if (n.retick) n.retick();
        for (const k of n.kids) walk(k);
      };
      this.nodes.forEach(walk);
      this.refresh(false);
      this.nodes.forEach((n) => this.refitTexts(n));
    }

    /** Play an animation when a bound value changes ("react": { "on": "{x}", "up": true, "anim": ... }). */
    bindReact(node) {
      const r = node.spec.react;
      let last;
      this.binders.push((s, initial) => {
        const v = fill(r.on, s);
        const before = last;
        last = v;
        if (initial || before === undefined || String(v) === String(before) || this.instant) return;
        if (r.up && !(parseFloat(v) > parseFloat(before))) return;
        const a = animSpec(r.anim || 'pop', 'in');
        stopAnims(node.el);
        play(node.el, a);
      });
    }

    /** Animate on: the template's own entrance, then each visible element's. */
    animateIn() {
      if (this.instant) return 0;
      let end = 0;
      const t = animSpec(this.tpl.in, 'in');
      if (t) {
        play(this.inner, t);
        end = endOf(t);
      }
      const walk = (n) => {
        if (!n.shown) return;
        if (n.inAnim) {
          play(n.el, n.inAnim);
          end = Math.max(end, endOf(n.inAnim));
        }
        for (const k of n.kids) walk(k);
      };
      this.nodes.forEach(walk);
      return end;
    }

    /** Animate off, then remove. Resolves when it's gone. */
    animateOut() {
      return new Promise((resolve) => {
        if (this.gone) return resolve();
        let end = 0;
        if (!this.instant) {
          const walk = (n) => {
            if (!n.shown) return;
            if (n.spec.out) {
              stopAnims(n.el);
              play(n.el, n.outAnim);
              end = Math.max(end, endOf(n.outAnim));
            }
            for (const k of n.kids) walk(k);
          };
          this.nodes.forEach(walk);
          const t = animSpec(this.tpl.out || this.tpl.in, 'out');
          if (t) {
            const shifted = Object.assign({}, t, { delay: t.delay + (this.tpl.out && this.tpl.out.after === 'elements' ? end : 0) });
            stopAnims(this.inner);
            const a = play(this.inner, shifted);
            end = Math.max(end, endOf(shifted));
            if (a) {
              a.onfinish = () => this.remove(resolve);
              return;
            }
          }
        }
        if (end > 0) {
          const probe = this.root.animate([{ opacity: 1 }, { opacity: 1 }], { duration: end });
          probe.onfinish = () => this.remove(resolve);
        } else {
          this.remove(resolve);
        }
      });
    }

    remove(done) {
      this.gone = true;
      for (const stop of this.timers) stop();
      this.root.remove();
      if (done) done();
    }
  }

  // ---- the stage --------------------------------------------------------------------------

  class Stage {
    constructor(container, opts) {
      opts = opts || {};
      this.container = container;
      this.width = opts.width || 1920;
      this.height = opts.height || 1080;
      this.only = opts.layers && opts.layers.length ? new Set(opts.layers) : null;
      // Which of the program's channels this stage shows (CG 1 unless told).
      this.channel = Number(opts.channel) || 1;
      this.program = null;
      this.mediaUrl = opts.media || ((n) => n);
      this.context = opts.context || {};
      this.templates = {};
      this.layerEls = new Map();
      this.live = new Map();
      this.order = [];
      this.el = document.createElement('div');
      this.el.className = 'og-stage';
      this.el.style.width = `${this.width}px`;
      this.el.style.height = `${this.height}px`;
      container.appendChild(this.el);
      this.fit();
      if (global.ResizeObserver) {
        // Text drawn while the stage was hidden (a tab not showing) couldn't be
        // measured, so it isn't squeezed to fit: measure it again once it shows.
        this.hidden = !this.container.clientWidth;
        this.ro = new ResizeObserver(() => {
          this.fit();
          const hidden = !this.container.clientWidth;
          if (this.hidden && !hidden) for (const g of this.live.values()) g.refit();
          this.hidden = hidden;
        });
        this.ro.observe(container);
      }
      if (global.document && document.fonts && document.fonts.addEventListener) {
        this.onFonts = () => {
          for (const g of this.live.values()) g.refit();
        };
        document.fonts.addEventListener('loadingdone', this.onFonts);
      }
    }

    media(src) {
      if (/^(https?:|data:|blob:|\/)/.test(src)) return src;
      return this.mediaUrl(src);
    }

    /** Fit the stage inside its container, centered. */
    fit() {
      const cw = this.container.clientWidth || this.width;
      const ch = this.container.clientHeight || this.height;
      const k = Math.min(cw / this.width, ch / this.height);
      const x = (cw - this.width * k) / 2;
      const y = (ch - this.height * k) / 2;
      this.el.style.transform = `translate(${x}px, ${y}px) scale(${k})`;
    }

    setLayers(layers) {
      const ids = layers.map((l) => (typeof l === 'string' ? l : l.id));
      if (ids.join() === this.order.join()) return;
      this.order = ids;
      for (const id of ids) {
        let el = this.layerEls.get(id);
        if (!el) {
          el = document.createElement('div');
          el.className = 'og-layer';
          el.dataset.layer = id;
          this.layerEls.set(id, el);
        }
        this.el.appendChild(el);
      }
    }

    setContext(ctx) {
      this.context = ctx || {};
      for (const g of this.live.values()) g.refresh(false);
    }

    /**
     * Show what's live: { layers: [...], live: { layerId: { serial, template,
     * fields, x, y, scale } } }, or the app's whole program with each
     * channel's graphics, { layers, channels: { 1: { layerId: ... }, ... } },
     * of which this stage shows its channel. A new serial on a layer takes
     * the old graphic off and the new one on; the same serial updates in place.
     */
    setProgram(program, opts) {
      opts = opts || {};
      this.program = program;
      if (program.layers) this.setLayers(program.layers);
      const live = (program.channels ? program.channels[this.channel] : program.live) || {};
      for (const id of this.order) {
        if (this.only && !this.only.has(id)) continue;
        const want = live[id];
        const cur = this.live.get(id);
        const tpl = want && this.templates[want.template];
        if (!want || !tpl) {
          if (cur) {
            this.live.delete(id);
            cur.animateOut();
          }
          continue;
        }
        if (cur && cur.serial === want.serial && cur.tpl === tpl) {
          cur.update(want);
          continue;
        }
        if (cur && cur.serial === want.serial) {
          // Its template was saved in the designer: swap the new look in, no animation.
          this.live.set(id, this.restyle(cur, tpl, want, opts));
          continue;
        }
        if (cur) {
          this.live.delete(id);
          cur.animateOut();
        }
        const g = new Graphic(this, this.layerEls.get(id), tpl, want, { instant: opts.instant, showAll: opts.showAll });
        g.serial = want.serial;
        this.live.set(id, g);
        g.animateIn();
      }
    }

    /** Show another channel of the program: its graphics straight away, without animating. */
    setChannel(channel) {
      channel = Number(channel) || 1;
      if (channel === this.channel) return;
      this.channel = channel;
      this.clear();
      if (this.program) this.setProgram(this.program, { instant: true });
    }

    /** The same graphic, drawn from a changed template, in place of `cur`. */
    restyle(cur, tpl, item, opts) {
      const g = new Graphic(this, cur.root.parentNode, tpl, item || cur.item, { instant: cur.instant || (opts && opts.instant), showAll: cur.showAll });
      g.serial = cur.serial;
      cur.remove();
      return g;
    }

    /** Apply a message from the app: any of templates, context, program. */
    apply(msg, opts) {
      // Templates arrive whole: every one there is.
      if (msg.templates) this.templates = Object.assign({}, msg.templates);
      if (msg.context) this.context = msg.context;
      if (msg.program) this.setProgram(msg.program, opts);
      else if (msg.templates) {
        for (const [layer, g] of this.live) {
          const tpl = this.templates[g.item && g.item.template];
          if (tpl && tpl !== g.tpl) this.live.set(layer, this.restyle(g, tpl));
        }
      }
      if (msg.context) for (const g of this.live.values()) g.refresh(false);
    }

    clear() {
      for (const g of this.live.values()) g.remove();
      this.live.clear();
    }

    destroy() {
      this.clear();
      if (this.ro) this.ro.disconnect();
      if (this.onFonts) document.fonts.removeEventListener('loadingdone', this.onFonts);
      this.el.remove();
    }
  }

  /** Follow the app's live program over server-sent events. */
  function connect(url, stage, onMessage) {
    const es = new EventSource(url);
    es.onmessage = (e) => {
      let msg;
      try {
        msg = JSON.parse(e.data);
      } catch (err) {
        return;
      }
      stage.apply(msg);
      if (onMessage) onMessage(msg);
    };
    return es;
  }

  /** One graphic, shown as it looks once on (for previews and thumbnails). */
  function still(container, template, item, context, opts) {
    const stage = new Stage(container, Object.assign({ context }, opts || {}));
    const layer = 'still';
    stage.templates[template.id || 'still'] = template;
    stage.setProgram({ layers: [layer], live: { [layer]: Object.assign({ serial: 1 }, item, { template: template.id || 'still' }) } }, { instant: true });
    return stage;
  }

  global.OGFX = { Stage, Graphic, connect, still, fill, truthy, toList, mix, ink, EASE, duration, timeOfDay, timeToday };
})(typeof window !== 'undefined' ? window : globalThis);
