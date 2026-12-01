'use strict';

const { contextBridge, ipcRenderer } = require('electron');

const invoke = (channel) => (...args) => ipcRenderer.invoke(channel, ...args);

contextBridge.exposeInMainWorld('relay', {
  getState: invoke('state:get'),
  saveOutput: invoke('output:save'),
  deleteOutput: invoke('output:delete'),
  duplicateOutput: invoke('output:duplicate'),
  startOutput: invoke('output:start'),
  stopOutput: invoke('output:stop'),
  reloadOutput: invoke('output:reload'),
  saveSettings: invoke('settings:save'),
  chooseNdiLibrary: invoke('ndi:choose'),
  resetNdiLibrary: invoke('ndi:reset'),
  checkForUpdates: invoke('update:check'),
  installUpdate: invoke('update:install'),
  openReleasePage: invoke('update:open'),
  openExternal: invoke('shell:open'),
  copyText: invoke('clipboard:copy'),
  onState: (cb) => ipcRenderer.on('state', (_e, state) => cb(state)),
  onPreview: (cb) => ipcRenderer.on('preview', (_e, id, data) => cb(id, data)),
  onToast: (cb) => ipcRenderer.on('toast', (_e, toast) => cb(toast)),
  onCommand: (cb) => ipcRenderer.on('command', (_e, cmd) => cb(cmd)),
});
