'use strict';

// Lock-free frame exchange between the engine's main thread (one writer: the
// offscreen page) and the output threads (readers: NDI, and the encoder that
// serves RTMP and SRT).
//
// Frames live in SLOTS shared-memory buffers. The writer always fills a slot
// that is neither the newest one nor being read; readers always take the
// newest finished slot. With two readers, four slots guarantee the writer
// never waits and never touches memory a reader is using.
//
// Chromium hands us premultiplied BGRA; NDI and our encoder's compositor want
// straight alpha. The first reader to touch a slot converts it in place, and a
// small per-slot state machine makes sure that happens exactly once.

const SLOTS = 4;
const READERS = { NDI: 0, ENCODER: 1 };
const C = {
  LATEST: 0,   // index of the newest finished slot
  SEQ: 1,      // bumped on every publish (readers can Atomics.wait on it)
  STOP: 2,     // set to 1 to stop the readers
  NDI_CONNS: 3,// receivers connected over NDI (written by the NDI thread)
  ENCODER_ON: 4, // 1 while the RTMP/SRT encoder wants frames
  CONV: 8,     // 8..11: per-slot alpha state: 0 premultiplied, 2 converting, 1 straight
  READ: 12,    // 12..13: slot each reader currently holds, or -1
};
const CTRL_INTS = 16;

function create(width, height) {
  const frameBytes = width * height * 4;
  const ctrlSab = new SharedArrayBuffer(CTRL_INTS * 4);
  const dataSab = new SharedArrayBuffer(frameBytes * SLOTS);
  const fb = attach({ ctrlSab, dataSab, width, height });
  Atomics.store(fb.ctrl, C.LATEST, 0); // slot 0 starts out fully transparent
  for (let r = 0; r < 2; r++) Atomics.store(fb.ctrl, C.READ + r, -1);
  for (let s = 0; s < SLOTS; s++) Atomics.store(fb.ctrl, C.CONV + s, 1);
  return fb;
}

function attach({ ctrlSab, dataSab, width, height }) {
  const frameBytes = width * height * 4;
  const views8 = [];
  const views32 = [];
  for (let i = 0; i < SLOTS; i++) {
    views8.push(new Uint8Array(dataSab, i * frameBytes, frameBytes));
    views32.push(new Uint32Array(dataSab, i * frameBytes, frameBytes / 4));
  }
  return { ctrl: new Int32Array(ctrlSab), ctrlSab, dataSab, width, height, frameBytes, views8, views32 };
}

// Writer side: copy a premultiplied BGRA bitmap in and make it the newest frame.
function publish(fb, bitmap) {
  const { ctrl } = fb;
  const latest = Atomics.load(ctrl, C.LATEST);
  const r0 = Atomics.load(ctrl, C.READ);
  const r1 = Atomics.load(ctrl, C.READ + 1);
  let w = 0;
  while (w === latest || w === r0 || w === r1) w++;
  fb.views8[w].set(bitmap);
  Atomics.store(ctrl, C.CONV + w, 0);
  Atomics.store(ctrl, C.LATEST, w);
  Atomics.add(ctrl, C.SEQ, 1);
  Atomics.notify(ctrl, C.SEQ);
}

// Reader side: take the newest slot and keep the writer off it until release().
function acquire(fb, reader) {
  const { ctrl } = fb;
  let slot;
  do {
    slot = Atomics.load(ctrl, C.LATEST);
    Atomics.store(ctrl, C.READ + reader, slot);
  } while (Atomics.load(ctrl, C.LATEST) !== slot);
  return slot;
}

function release(fb, reader) {
  Atomics.store(fb.ctrl, C.READ + reader, -1);
}

// Make sure the slot holds straight (non-premultiplied) alpha.
function ensureStraight(fb, slot) {
  const { ctrl } = fb;
  const idx = C.CONV + slot;
  const prev = Atomics.compareExchange(ctrl, idx, 0, 2);
  if (prev === 0) {
    unpremultiply(fb.views32[slot]);
    Atomics.store(ctrl, idx, 1);
    Atomics.notify(ctrl, idx);
  } else if (prev === 2) {
    while (Atomics.load(ctrl, idx) === 2) Atomics.wait(ctrl, idx, 2, 20);
  }
}

// 16.16 fixed-point reciprocals: straight = premultiplied * 255 / alpha
const RECIP = new Int32Array(256);
for (let a = 1; a < 256; a++) RECIP[a] = Math.round((255 * 65536) / a);

function unpremultiply(px) {
  for (let i = 0, n = px.length; i < n; i++) {
    const p = px[i];
    const a = p >>> 24;
    if (a === 255 || a === 0) continue; // opaque, or fully transparent (already 0,0,0,0)
    const k = RECIP[a];
    let b = ((p & 0xff) * k + 32768) >>> 16;
    let g = (((p >>> 8) & 0xff) * k + 32768) >>> 16;
    let r = (((p >>> 16) & 0xff) * k + 32768) >>> 16;
    if (b > 255) b = 255;
    if (g > 255) g = 255;
    if (r > 255) r = 255;
    px[i] = ((a << 24) | (r << 16) | (g << 8) | b) >>> 0;
  }
}

module.exports = { SLOTS, READERS, C, create, attach, publish, acquire, release, ensureStraight, unpremultiply };
