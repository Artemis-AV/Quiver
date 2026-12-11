'use strict';
// Quiver in a web browser on another computer (web control). The window's
// commands go to the computer running Quiver, and its file dialogs become
// uploads from this computer, and downloads to it.

(() => {
  const info = window.QUIVER_WEB || {};
  const host = info.host === 'windows' ? 'PC' : 'Mac';

  // Shown while Quiver can't be reached.
  let away = null;
  function lost(on) {
    if (on && !away) {
      away = document.createElement('div');
      away.className = 'web-away';
      away.textContent = `Can't reach Quiver on the ${host}. Trying again…`;
      document.body.append(away);
    } else if (!on && away) {
      away.remove();
      away = null;
    }
  }

  async function send(path, body, type) {
    const headers = { 'X-Quiver': '1' };
    if (type) headers['Content-Type'] = type;
    let r;
    try {
      r = await fetch(path, { method: 'POST', headers, body, credentials: 'same-origin', cache: 'no-store' });
    } catch {
      throw `Can't reach Quiver on the ${host}. Check that it's open and on the same network.`;
    }
    if (r.status === 401) {
      // Signed out: a new link was made, or web control was turned off.
      location.replace('/app/');
      throw 'Signed out of web control.';
    }
    const text = await r.text();
    let v = null;
    try {
      v = text ? JSON.parse(text) : null;
    } catch {
      v = text;
    }
    if (!r.ok) throw (v && v.ok === false && v.error) || v || `Quiver answered ${r.status}.`;
    return v;
  }

  const api = (cmd, args) => send(`/app/api/${cmd}`, JSON.stringify(args || {}), 'application/json');

  // The window asks for the state a few times a second: a few misses in a
  // row means Quiver can't be reached.
  let misses = 0;
  async function state() {
    try {
      const v = await api('state');
      misses = 0;
      lost(false);
      return v;
    } catch (e) {
      if (++misses >= 4) lost(true);
      throw e;
    }
  }

  /** Files chosen with this browser's own dialog (none when it's cancelled). */
  function choose(accept, multiple) {
    return new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = accept;
      input.multiple = !!multiple;
      input.hidden = true;
      document.body.append(input);
      const done = (files) => {
        input.remove();
        resolve(files);
      };
      input.addEventListener('change', () => done([...input.files]), { once: true });
      input.addEventListener('cancel', () => done([]), { once: true });
      input.click();
    });
  }

  const upload = (kind, file, query) => send(`/app/upload/${kind}?${new URLSearchParams({ name: file.name, ...(query || {}) })}`, file, 'application/octet-stream');

  function download(path) {
    const a = document.createElement('a');
    a.href = path;
    a.download = '';
    a.hidden = true;
    document.body.append(a);
    a.click();
    a.remove();
  }

  const say = (text) => {
    if (typeof toast === 'function') toast(text);
  };

  const IMAGES = 'image/png,image/jpeg,image/gif,image/webp';

  // The commands done here, in the browser.
  const here = {
    state,
    async pick_logo({ team }) {
      const [f] = await choose(IMAGES);
      if (!f) return false;
      await upload('logo', f, { team });
      return true;
    },
    async pick_roster({ team }) {
      const [f] = await choose('.xlsx,.xlsm,.xls,.ods,.csv,.txt');
      if (!f) return false;
      await upload('roster', f, { team });
      return true;
    },
    async pick_media({ multiple }) {
      const files = await choose(`${IMAGES},image/svg+xml,.svg`, multiple);
      const names = [];
      for (const f of files) names.push(await upload('media', f));
      return names;
    },
    async import_template() {
      const [f] = await choose('.json,application/json');
      return f ? upload('scene', f) : null;
    },
    async export_template({ id }) {
      download(`/app/download/scene/${encodeURIComponent(id)}`);
      return true;
    },
    async pick_video_file() {
      const [f] = await choose('video/mp4,video/quicktime,.mp4,.mov,.m4v,.wmv,.avi,.mkv');
      if (!f) return null;
      say(`Sending ${f.name} to the ${host}…`);
      const path = await upload('video', f);
      say(`${f.name} is on the ${host}.`);
      return path;
    },
    async open_roster({ team }) {
      download(`/app/download/roster/${encodeURIComponent(team)}`);
    },
    async open_external({ url }) {
      if (/^https:\/\//.test(url)) window.open(url, '_blank', 'noopener');
    },
    async show_data_folder() {
      throw `The settings folder is on the ${host}. Open it from Quiver there.`;
    },
    async install_update() {
      throw `Install the update on the ${host} running Quiver.`;
    },
    async web_sign_out() {
      await send('/app/sign-out');
      location.replace('/app/');
    },
  };

  window.__TAURI__ = { core: { invoke: (cmd, args) => (here[cmd] ? here[cmd](args || {}) : api(cmd, args)) } };
  window.QUIVER_WEB = { ...info, hostName: host };
})();
