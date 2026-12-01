'use strict';

// NDI sender thread.
//
// Picks up the newest frame from shared memory (see framebuffer.js), makes sure
// it has straight alpha, and hands it to NDIlib_send_send_video_v2. With
// clock_video enabled, that call blocks just long enough to hold the requested
// frame rate, so the stream runs at an exact, steady rate even when the page
// isn't repainting. While no receiver is connected, nothing is converted or
// compressed at all.

const { parentPort, workerData } = require('worker_threads');
const ndi = require('./ndi');
const FB = require('./framebuffer');

const { C, READERS } = FB;

function fail(message) {
  parentPort.postMessage({ type: 'error', message });
}

function run() {
  const { libPath, name, groups, width, height, fpsN, fpsD } = workerData;
  const fb = FB.attach(workerData);
  const { ctrl } = fb;

  let api;
  try {
    api = ndi.bind(libPath);
  } catch (err) {
    return fail(`Could not load the NDI runtime at ${libPath}: ${err.message}`);
  }
  if (!api.isSupportedCPU()) return fail('This CPU is not supported by NDI.');
  if (!api.initialize()) return fail('The NDI runtime failed to initialize.');

  const inst = api.sendCreate({
    p_ndi_name: name,
    p_groups: groups ? groups : null,
    clock_video: true,
    clock_audio: false,
  });
  if (!inst) {
    api.destroy();
    return fail('NDI could not create the sender.');
  }

  const frame = {
    xres: width,
    yres: height,
    FourCC: ndi.FOURCC_BGRA,
    frame_rate_N: fpsN,
    frame_rate_D: fpsD,
    picture_aspect_ratio: width / height,
    frame_format_type: ndi.FRAME_PROGRESSIVE,
    timecode: ndi.TIMECODE_SYNTHESIZE,
    p_data: null,
    line_stride_in_bytes: width * 4,
    p_metadata: null,
    timestamp: 0,
  };

  parentPort.postMessage({ type: 'ready', version: ndi.cleanVersion(api.version()), rawVersion: api.version(), libPath });

  let conns = 0;
  let sent = 0;
  let windowStart = Date.now();
  let lastTallyCheck = 0;
  const tally = { on_program: false, on_preview: false };
  const tallyOut = {};

  const report = () => {
    const now = Date.now();
    const elapsed = Math.max(1, now - windowStart);
    parentPort.postMessage({
      type: 'stats',
      fps: Math.round((sent * 100000) / elapsed) / 100,
      connections: conns,
      program: tally.on_program,
      preview: tally.on_preview,
    });
    sent = 0;
    windowStart = now;
  };

  try {
    while (Atomics.load(ctrl, C.STOP) === 0) {
      const c = api.getConnections(inst, 0);
      if (c !== conns) {
        const wasIdle = conns === 0;
        conns = c;
        Atomics.store(ctrl, C.NDI_CONNS, c);
        if (wasIdle && c > 0) {
          // A receiver just connected. Ask the main thread for a fresh copy of
          // the page and give it a moment to land before the first send.
          const seq = Atomics.load(ctrl, C.SEQ);
          parentPort.postMessage({ type: 'wake' });
          Atomics.wait(ctrl, C.SEQ, seq, 150);
        }
        if (c === 0) {
          tally.on_program = false;
          tally.on_preview = false;
        }
        report();
      }

      if (c === 0) {
        Atomics.wait(ctrl, C.STOP, 0, 100);
        if (Date.now() - windowStart >= 1000) report();
        continue;
      }

      const slot = FB.acquire(fb, READERS.NDI);
      FB.ensureStraight(fb, slot);
      frame.p_data = fb.views8[slot];
      api.sendVideo(inst, frame); // blocks to keep the frame rate
      FB.release(fb, READERS.NDI);
      sent++;

      const now = Date.now();
      if (now - lastTallyCheck >= 200) {
        lastTallyCheck = now;
        api.getTally(inst, tallyOut, 0);
        if (!!tallyOut.on_program !== tally.on_program || !!tallyOut.on_preview !== tally.on_preview) {
          tally.on_program = !!tallyOut.on_program;
          tally.on_preview = !!tallyOut.on_preview;
          report();
        }
      }
      if (now - windowStart >= 1000) report();
    }
  } catch (err) {
    fail(`NDI sender error: ${err && err.message || err}`);
  } finally {
    FB.release(fb, READERS.NDI);
    Atomics.store(ctrl, C.NDI_CONNS, 0);
    try { api.sendDestroy(inst); } catch { /* ignore */ }
    try { api.destroy(); } catch { /* ignore */ }
  }
  parentPort.postMessage({ type: 'stopped' });
}

run();
