'use strict';

// One binary, two roles:
//   --engine  : headless renderer + NDI sender for a single output (see engine.js)
//   (default) : the control app with the window (see ui-main.js)

const { parseArgs } = require('./args');

const opts = parseArgs(process.argv.slice(1));

if (opts.engine) {
  require('./engine').runEngine(opts);
} else {
  require('./ui-main').runUI(opts);
}
