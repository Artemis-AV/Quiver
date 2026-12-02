'use strict';

// The control app: window, settings, output list, RTMP server, scoreboard
// and updater.

const { app, BrowserWindow, Menu, ipcMain, dialog, shell, clipboard } = require('electron');
const path = require('path');
const fs = require('fs');
const { ConfigStore, normalizeOutput, validateOutput, slugify } = require('./config');
const { EngineManager } = require('./engine-manager');
const { RtmpServer, lanAddresses } = require('./rtmp/server');
const { Updater } = require('./updater');
const ndi = require('./ndi');
const ffmpeg = require('./ffmpeg');
const { Scoreboard } = require('./scoreboard/model');
const { ScoreboardServer } = require('./scoreboard/server');
const { DataSource } = require('./scoreboard/source');

function runUI(opts) {
  if (!app.requestSingleInstanceLock()) {
    app.quit();
    return;
  }

  const store = new ConfigStore(app.getPath('userData'));
  let config = store.load();
  let win = null;
  let ndiInfo = { ok: false, path: null, error: 'not-checked' };
  let rtmpServer = null;
  let rtmpStatus = { listening: false, port: config.settings.rtmpPort, error: null };
  let quitting = false;

  const settings = () => config.settings;
  const findOutput = (id) => config.outputs.find((o) => o.id === id) || null;
  const save = () => { try { store.save(); } catch (err) { console.error('config save failed', err); } };

  const manager = new EngineManager({
    app,
    getSettings: settings,
    getServer: () => rtmpServer,
    lookupOutput: findOutput,
  });

  // ---- scoreboard ------------------------------------------------------------------
  // The scorebug page, its control panel and the data feed reader all live in
  // this process; outputs render http://127.0.0.1:<port>/scorebug like any page.
  const hadKey = !!(config.scoreboard && config.scoreboard.key);
  const scoreboard = new Scoreboard(config.scoreboard);
  config.scoreboard = scoreboard.toConfig();
  if (!hadKey) save(); // keep the new control key, so phone links survive a restart
  const feed = new DataSource();
  feed.on('data', (doc) => scoreboard.applyFeed(doc));
  feed.on('status', (status) => scoreboard.setSourceStatus(status));
  const sbServer = new ScoreboardServer({
    model: scoreboard,
    webDir: path.join(__dirname, '..', 'web'),
    fontDirs: [path.join(__dirname, '..', 'web', 'fonts'), path.join(__dirname, '..', 'ui', 'fonts')],
    logoDir: path.join(app.getPath('userData'), 'scoreboard', 'logos'),
    log: (m) => console.log(m),
  });
  let sbStatus = { listening: false, port: scoreboard.cfg.port, error: null };
  let sbSaveTimer = null;
  let sbSummary = '';
  scoreboard.on('save', () => {
    feed.configure(scoreboard.cfg.source);
    clearTimeout(sbSaveTimer);
    sbSaveTimer = setTimeout(() => {
      config.scoreboard = scoreboard.toConfig();
      save();
    }, 400);
  });
  // The window only needs to hear about what its toolbar shows.
  scoreboard.on('control', () => {
    const summary = `${scoreboard.cfg.show.bug}|${scoreboard.sourceStatus.state}`;
    if (summary !== sbSummary) {
      sbSummary = summary;
      push();
    }
  });

  async function startScoreboardServer() {
    sbServer.close();
    const { port, lan } = scoreboard.cfg;
    try {
      await sbServer.listen(port, lan ? '0.0.0.0' : '127.0.0.1');
      sbStatus = { listening: true, port, error: null };
    } catch (err) {
      sbStatus = {
        listening: false,
        port,
        error: err.code === 'EADDRINUSE' ? `Port ${port} is already in use by another app.` : `Couldn't open port ${port}: ${err.message}`,
      };
    }
    push();
  }

  const scorebugUrl = (port) => `http://127.0.0.1:${port}/scorebug`;

  const updater = new Updater({
    getSettings: settings,
    beforeRelaunch: async () => {
      config.resume = manager.runningIds();
      save();
    },
  });

  // ---- state pushed to the window ------------------------------------------
  function snapshot() {
    const runtime = {};
    for (const o of config.outputs) {
      const s = manager.state(o.id);
      delete s.preview;
      if (s.rtmp && rtmpServer) {
        const st = rtmpServer.lookup(o.rtmpKey);
        if (st) Object.assign(s.rtmp, { players: st.players.size, kbps: st.kbps });
      }
      if (s.status === 'error' && manager.runs.get(o.id) && manager.runs.get(o.id).retryAt) {
        s.retryAt = manager.runs.get(o.id).retryAt;
      }
      runtime[o.id] = s;
    }
    const { token, ...updates } = config.settings.updates;
    return {
      appVersion: app.getVersion(),
      platform: process.platform,
      outputs: config.outputs,
      runtime,
      settings: { ...config.settings, updates: { ...updates, hasToken: !!token } },
      ndi: ndiInfo,
      ffmpeg: !!ffmpeg.findFfmpeg(),
      rtmp: { ...rtmpStatus, addresses: lanAddresses(), inUse: config.outputs.some((o) => o.rtmp) },
      scoreboard: {
        ...sbStatus,
        key: scoreboard.cfg.key,
        lan: scoreboard.cfg.lan,
        local: `http://127.0.0.1:${sbStatus.port}`,
        scorebug: scorebugUrl(sbStatus.port),
        lanUrls: sbServer.listening ? sbServer.urls().lan : [],
        onAir: scoreboard.cfg.show.bug,
        feed: scoreboard.sourceStatus.state,
      },
      update: updater.state,
    };
  }

  let pushTimer = null;
  function push() {
    if (pushTimer) return;
    pushTimer = setTimeout(() => {
      pushTimer = null;
      if (win && !win.isDestroyed()) win.webContents.send('state', snapshot());
    }, 50);
  }

  manager.on('change', push);
  manager.on('preview', (id, data) => {
    if (win && !win.isDestroyed() && win.isVisible()) win.webContents.send('preview', id, data);
  });
  updater.on('state', push);

  function toast(text, kind = 'info', ms = 3500) {
    if (win && !win.isDestroyed()) win.webContents.send('toast', { text, kind, ms });
  }

  // ---- NDI runtime -----------------------------------------------------------
  function probeNdi() {
    ndiInfo = ndi.probe(config.settings.ndiLibPath || null);
    push();
  }

  // ---- RTMP server ------------------------------------------------------------
  async function syncRtmpServer() {
    const users = config.outputs.filter((o) => o.rtmp);
    const port = config.settings.rtmpPort;
    if (!users.length) {
      if (rtmpServer) rtmpServer.close();
      rtmpServer = null;
      rtmpStatus = { listening: false, port, error: null };
      push();
      return;
    }
    if (rtmpServer && rtmpServer.port !== port) {
      rtmpServer.close();
      rtmpServer = null;
      // Running RTMP outputs were attached to the old server: restart them.
      for (const o of users) if (manager.isRunning(o.id)) manager.restart(o);
    }
    if (!rtmpServer) {
      const server = new RtmpServer({ port, log: (m) => console.log(m) });
      try {
        await server.listen();
        rtmpServer = server;
        rtmpStatus = { listening: true, port, error: null };
        server.on('stats', push);
        server.on('change', push);
        server.on('error', (err) => { rtmpStatus.error = err.message; push(); });
      } catch (err) {
        rtmpStatus = {
          listening: false,
          port,
          error: err.code === 'EADDRINUSE' ? `Port ${port} is already in use by another app.` : `Couldn't open port ${port}: ${err.message}`,
        };
      }
    }
    if (rtmpServer) {
      const keys = new Set(users.map((o) => o.rtmpKey));
      for (const o of users) rtmpServer.register(o.rtmpKey, o.name);
      for (const k of [...rtmpServer.streams.keys()]) if (!keys.has(k)) rtmpServer.unregister(k);
    }
    push();
  }

  // ---- window -----------------------------------------------------------------
  function createWindow() {
    win = new BrowserWindow({
      width: 1120,
      height: 760,
      minWidth: 640,
      minHeight: 460,
      show: false,
      title: 'Overlay Studio',
      backgroundColor: '#1e2226',
      titleBarStyle: process.platform === 'darwin' ? 'hiddenInset' : 'default',
      trafficLightPosition: { x: 16, y: 18 },
      webPreferences: {
        preload: path.join(__dirname, 'preload.js'),
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: true,
        spellcheck: false,
      },
    });
    win.loadFile(path.join(__dirname, '..', 'ui', 'index.html'), process.env.OR_UI_HASH ? { hash: process.env.OR_UI_HASH } : undefined);
    win.once('ready-to-show', () => {
      if (!opts.hidden) win.show();
      if (opts.migrated) setTimeout(() => toast('Overlay Relay is now Overlay Studio. Your outputs and settings came with it.', 'success', 10000), 600);
      else if (opts.updated) setTimeout(() => toast(`Updated to Overlay Studio ${app.getVersion()}.`, 'success'), 600);
      if (typeof opts['update-failed'] === 'string') setTimeout(() => explainFailedUpdate(opts['update-failed']), 600);
    });
    win.webContents.setWindowOpenHandler(({ url }) => {
      if (/^https?:\/\//.test(url)) shell.openExternal(url);
      return { action: 'deny' };
    });
    win.webContents.on('will-navigate', (e) => e.preventDefault());
    win.on('closed', () => { win = null; });

    if (process.env.OR_SCREENSHOT) {
      // Test hook: capture the window and quit.
      setTimeout(async () => {
        const image = await win.webContents.capturePage();
        fs.writeFileSync(process.env.OR_SCREENSHOT, image.toPNG());
        if (!process.env.OR_KEEP_OPEN) app.quit();
      }, Number(process.env.OR_SCREENSHOT_DELAY || 4000));
    }
  }

  // The swap script couldn't replace the bundle, usually because macOS's App
  // Management protection blocked it. Explain, and offer the downloaded copy.
  async function explainFailedUpdate(newApp) {
    const exists = fs.existsSync(newApp);
    const { response } = await dialog.showMessageBox(win, {
      type: 'warning',
      message: 'Overlay Studio couldn’t update itself',
      detail: 'macOS didn’t let it replace the app. To allow automatic updates, turn on Overlay Studio under System Settings → Privacy & Security → App Management, then check for updates again.'
        + (exists ? ' Or install this update by hand: quit Overlay Studio and drag the downloaded copy into Applications.' : ''),
      buttons: exists ? ['Show Download in Finder', 'Open Privacy & Security', 'OK'] : ['Open Privacy & Security', 'OK'],
      defaultId: 0,
    });
    const action = exists ? ['finder', 'settings', null][response] : ['settings', null][response];
    if (action === 'finder') shell.showItemInFolder(newApp);
    if (action === 'settings') shell.openExternal('x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles');
  }

  function showWindow() {
    if (!win) createWindow();
    else {
      if (win.isMinimized()) win.restore();
      win.show();
      win.focus();
    }
  }

  function sendCommand(cmd) {
    showWindow();
    if (win) win.webContents.send('command', cmd);
  }

  function buildMenu() {
    const isMac = process.platform === 'darwin';
    const template = [
      ...(isMac ? [{
        label: app.name,
        submenu: [
          { role: 'about' },
          { label: 'Check for Updates…', click: () => { sendCommand('updates'); updater.check(); } },
          { type: 'separator' },
          { label: 'Settings…', accelerator: 'Cmd+,', click: () => sendCommand('settings') },
          { type: 'separator' },
          { role: 'services' },
          { type: 'separator' },
          { role: 'hide' },
          { role: 'hideOthers' },
          { role: 'unhide' },
          { type: 'separator' },
          { label: 'Quit Overlay Studio', accelerator: 'Cmd+Q', click: () => app.quit() },
        ],
      }] : []),
      {
        label: 'File',
        submenu: [
          { label: 'New Output…', accelerator: 'CmdOrCtrl+N', click: () => sendCommand('new-output') },
          { type: 'separator' },
          isMac ? { role: 'close' } : { role: 'quit' },
        ],
      },
      { role: 'editMenu' },
      {
        label: 'View',
        submenu: [
          { label: 'Outputs', accelerator: 'CmdOrCtrl+1', click: () => sendCommand('view-outputs') },
          { label: 'Scoreboard', accelerator: 'CmdOrCtrl+2', click: () => sendCommand('view-scoreboard') },
          { type: 'separator' },
          { role: 'resetZoom' },
          { role: 'zoomIn' },
          { role: 'zoomOut' },
          { type: 'separator' },
          { role: 'togglefullscreen' },
          ...(app.isPackaged ? [] : [{ role: 'toggleDevTools' }]),
        ],
      },
      { role: 'windowMenu' },
      {
        role: 'help',
        submenu: [
          { label: 'Overlay Studio on GitHub', click: () => shell.openExternal(`https://github.com/${config.settings.updates.repo}`) },
          { label: 'Get NDI Tools', click: () => shell.openExternal('https://ndi.video/tools/') },
        ],
      },
    ];
    Menu.setApplicationMenu(Menu.buildFromTemplate(template));
  }

  // ---- IPC --------------------------------------------------------------------
  ipcMain.handle('state:get', () => snapshot());

  ipcMain.handle('output:save', async (_e, input) => {
    const existing = input && input.id ? findOutput(input.id) : null;
    const output = normalizeOutput({ ...(existing || {}), ...input, id: existing ? existing.id : undefined });
    if (input && input.rtmpKey === '' && output.rtmp) output.rtmpKey = slugify(output.name);
    const errors = validateOutput(output, config.outputs);
    if (Object.keys(errors).length) return { ok: false, errors };
    const wasRunning = existing && manager.isRunning(existing.id);
    if (existing) config.outputs[config.outputs.indexOf(existing)] = output;
    else config.outputs.push(output);
    save();
    await syncRtmpServer();
    if (wasRunning) manager.restart(output);
    push();
    return { ok: true, output };
  });

  ipcMain.handle('output:delete', async (_e, id) => {
    const o = findOutput(id);
    if (!o) return { ok: true };
    await manager.stop(id);
    manager.forget(id);
    config.outputs = config.outputs.filter((x) => x.id !== id);
    save();
    await syncRtmpServer();
    push();
    return { ok: true };
  });

  ipcMain.handle('output:duplicate', async (_e, id) => {
    const o = findOutput(id);
    if (!o) return { ok: false };
    let name = `${o.name} copy`;
    for (let i = 2; config.outputs.some((x) => x.name.toLowerCase() === name.toLowerCase()); i++) name = `${o.name} copy ${i}`;
    const copy = normalizeOutput({ ...o, id: undefined, name, rtmpKey: slugify(name), autostart: false });
    config.outputs.splice(config.outputs.indexOf(o) + 1, 0, copy);
    save();
    await syncRtmpServer();
    push();
    return { ok: true, output: copy };
  });

  ipcMain.handle('output:start', async (_e, id) => {
    const o = findOutput(id);
    if (!o) return { ok: false };
    if (o.rtmp) await syncRtmpServer();
    manager.start(o);
    return { ok: true };
  });
  ipcMain.handle('output:stop', async (_e, id) => {
    await manager.stop(id);
    return { ok: true };
  });
  ipcMain.handle('output:reload', (_e, id) => {
    manager.reload(id);
    return { ok: true };
  });

  ipcMain.handle('settings:save', async (_e, patch) => {
    const s = config.settings;
    const p = patch || {};
    if ('previews' in p) {
      s.previews = !!p.previews;
      manager.setPreviews(s.previews);
    }
    if ('openAtLogin' in p) {
      s.openAtLogin = !!p.openAtLogin;
      if (process.platform === 'darwin') app.setLoginItemSettings({ openAtLogin: s.openAtLogin, args: ['--hidden'] });
    }
    if ('rtmpPort' in p) {
      const port = parseInt(p.rtmpPort, 10);
      if (!(port >= 1 && port <= 65535)) return { ok: false, error: 'Use a port number between 1 and 65535.' };
      s.rtmpPort = port;
    }
    if (p.scoreboard) {
      const before = scoreboard.cfg;
      const port = 'port' in p.scoreboard ? parseInt(p.scoreboard.port, 10) : before.port;
      if (!(port >= 1024 && port <= 65535)) return { ok: false, error: 'Use a port number between 1024 and 65535.' };
      const lan = 'lan' in p.scoreboard ? !!p.scoreboard.lan : before.lan;
      if (port !== before.port || lan !== before.lan) {
        const oldPort = before.port;
        scoreboard.setServerSettings({ port, lan });
        config.scoreboard = scoreboard.toConfig();
        await startScoreboardServer();
        if (port !== oldPort) {
          // Outputs showing the scorebug follow it to the new port.
          for (const o of config.outputs) {
            if (o.url.startsWith(scorebugUrl(oldPort))) {
              o.url = scorebugUrl(port) + o.url.slice(scorebugUrl(oldPort).length);
              if (manager.isRunning(o.id)) manager.restart(o);
            }
          }
        }
      }
    }
    if (p.updates) {
      const u = s.updates;
      if ('repo' in p.updates) {
        const repo = String(p.updates.repo || '').trim().replace(/^https?:\/\/github\.com\//i, '').replace(/\.git$/, '').replace(/\/+$/, '');
        if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) return { ok: false, error: 'Enter the repository as owner/name, like Artemis-AV/overlay-studio.' };
        u.repo = repo;
      }
      if ('auto' in p.updates) u.auto = !!p.updates.auto;
      if ('prerelease' in p.updates) u.prerelease = !!p.updates.prerelease;
      if ('token' in p.updates) u.token = String(p.updates.token || '').trim();
      updater.schedule();
    }
    save();
    if ('rtmpPort' in p) await syncRtmpServer();
    push();
    return { ok: true };
  });

  ipcMain.handle('ndi:choose', async () => {
    const res = await dialog.showOpenDialog(win, {
      title: 'Locate the NDI library',
      message: 'Choose libndi.dylib (from the NDI runtime, SDK, or an NDI Tools app).',
      defaultPath: fs.existsSync('/usr/local/lib') ? '/usr/local/lib' : undefined,
      properties: ['openFile', 'showHiddenFiles', 'treatPackageAsDirectory'],
      filters: [{ name: 'NDI library', extensions: ['dylib', 'so', 'dll'] }],
    });
    if (res.canceled || !res.filePaths[0]) return { ok: false, canceled: true };
    const result = ndi.probe(res.filePaths[0]);
    if (!result.ok || result.path !== res.filePaths[0]) return { ok: false, error: `That file isn't a usable NDI library${result.error ? ` (${result.error})` : ''}.` };
    config.settings.ndiLibPath = res.filePaths[0];
    save();
    probeNdi();
    return { ok: true };
  });

  ipcMain.handle('ndi:reset', () => {
    config.settings.ndiLibPath = '';
    save();
    probeNdi();
    return { ok: true };
  });

  ipcMain.handle('update:check', () => updater.check());
  ipcMain.handle('update:install', () => updater.install());
  ipcMain.handle('update:open', () => updater.openReleasePage());
  ipcMain.handle('shell:open', (_e, url) => {
    if (/^https?:\/\//i.test(String(url))) shell.openExternal(String(url));
  });
  ipcMain.handle('clipboard:copy', (_e, text) => {
    clipboard.writeText(String(text || ''));
    return { ok: true };
  });

  // ---- lifecycle --------------------------------------------------------------
  app.on('second-instance', () => showWindow());
  app.on('activate', () => showWindow());
  app.on('window-all-closed', () => {
    if (process.platform !== 'darwin') app.quit(); // on macOS, outputs keep running
  });
  app.on('before-quit', (e) => {
    if (quitting) return;
    quitting = true;
    e.preventDefault();
    if (rtmpServer) rtmpServer.close();
    feed.stop();
    clearTimeout(sbSaveTimer);
    config.scoreboard = scoreboard.toConfig();
    save();
    sbServer.dispose();
    scoreboard.dispose();
    const done = () => app.exit(0);
    manager.stopAll().then(done, done);
    setTimeout(done, 6000);
  });

  app.whenReady().then(async () => {
    const { session } = require('electron');
    session.defaultSession.setSpellCheckerEnabled(false);
    if (process.platform === 'darwin' && app.dock) {
      try { await app.dock.show(); } catch { /* ignore */ }
    }
    app.setAboutPanelOptions({
      applicationName: 'Overlay Studio',
      applicationVersion: app.getVersion(),
      version: '',
      credits: 'Sends web pages and its own scoreboard out over NDI, RTMP and SRT.\nNDI® is a registered trademark of Vizrt NDI AB.',
      iconPath: path.join(__dirname, '..', 'ui', 'icon.png'),
    });
    // Renamed from Overlay Relay: point the login item at the renamed app.
    if (opts.renamed && process.platform === 'darwin' && config.settings.openAtLogin) {
      app.setLoginItemSettings({ openAtLogin: true, args: ['--hidden'] });
    }
    buildMenu();
    probeNdi();
    await syncRtmpServer();
    await startScoreboardServer(); // before outputs start, so the scorebug page is there to load
    feed.configure(scoreboard.cfg.source);
    createWindow();

    const resume = new Set(config.resume || []);
    for (const o of config.outputs) if (o.autostart || resume.has(o.id)) manager.start(o);
    if (resume.size) {
      config.resume = [];
      save();
    }
    updater.schedule();
  });
}

module.exports = { runUI };
