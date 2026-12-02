'use strict';

// One binary, two roles:
//   --engine  : headless renderer + NDI sender for a single output (see engine.js)
//   (default) : the control app with the window (see ui-main.js)

const { parseArgs } = require('./args');

const opts = parseArgs(process.argv.slice(1));

if (opts.engine) {
  require('./engine').runEngine(opts);
} else {
  const { app } = require('electron');
  const path = require('path');
  // Tests (and side-by-side copies) keep their settings somewhere else.
  if (process.env.OR_USER_DATA) app.setPath('userData', path.resolve(process.env.OR_USER_DATA));
  // Coming from Overlay Relay: take the new name before anything else runs.
  const rename = require('./rename');
  if (!rename.renameBundle()) {
    if (rename.migrateUserData()) opts.migrated = true;
    require('./ui-main').runUI(opts);
  }
}
