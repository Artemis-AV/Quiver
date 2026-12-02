'use strict';

// Overlay Studio was called Overlay Relay up to version 1.1.0. Updating from
// Overlay Relay installs this app where the old one was, so it first runs as
// "Overlay Relay.app", with its settings in .../Application Support/Overlay Relay.
// On that first launch the app takes its new name: it renames its bundle and
// relaunches from there, then moves the settings folder. The bundle id stays
// the same, so macOS permissions and the updater carry over.

const { app } = require('electron');
const fs = require('fs');
const path = require('path');

const OLD_NAME = 'Overlay Relay';

// Rename "Overlay Relay.app" to "Overlay Studio.app" next to it. Returns true
// when the app has been renamed and is relaunching from the new bundle. If
// macOS refuses (no App Management permission), the app keeps running under
// the old file name and tries again next launch.
function renameBundle() {
  if (!app.isPackaged || process.platform !== 'darwin') return false;
  const bundle = path.resolve(process.execPath, '..', '..', '..');
  if (path.basename(bundle) !== `${OLD_NAME}.app`) return false;
  const renamed = path.join(path.dirname(bundle), `${app.getName()}.app`);
  if (fs.existsSync(renamed)) return false;
  try {
    fs.renameSync(bundle, renamed);
  } catch {
    return false;
  }
  app.relaunch({
    execPath: path.join(renamed, 'Contents', 'MacOS', path.basename(process.execPath)),
    args: [...process.argv.slice(1), '--renamed'],
  });
  app.exit(0);
  return true;
}

// Move the old settings folder (outputs, scoreboard, logos, update downloads,
// browser profiles) to the new name. Returns true when it moved. If it can't be
// moved, the app keeps using it where it is.
function migrateUserData() {
  const now = app.getPath('userData');
  const before = path.join(path.dirname(now), OLD_NAME);
  if (before === now || fs.existsSync(now) || !fs.existsSync(before)) return false;
  try {
    fs.renameSync(before, now);
    return true;
  } catch {
    app.setPath('userData', before);
    return false;
  }
}

module.exports = { renameBundle, migrateUserData, OLD_NAME };
