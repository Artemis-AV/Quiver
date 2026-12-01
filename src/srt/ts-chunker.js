'use strict';

// Cuts ffmpeg's MPEG-TS byte stream into SRT payloads of whole 188-byte TS
// packets: seven at a time (1316 bytes), the usual size for live SRT. When
// ffmpeg pauses mid-group (the end of a frame), the rest goes out after a
// moment instead of waiting for the next frame.

const TS = 188;
const PER_PAYLOAD = 7;

class TsChunker {
  constructor(onPayload, { flushMs = 2 } = {}) {
    this.onPayload = onPayload;
    this.flushMs = flushMs;
    this.buf = Buffer.alloc(0);
    this.timer = null;
  }

  push(chunk) {
    this.buf = this.buf.length ? Buffer.concat([this.buf, chunk]) : Buffer.from(chunk);
    this.sync();
    const size = TS * PER_PAYLOAD;
    while (this.buf.length >= size) {
      this.onPayload(Buffer.from(this.buf.subarray(0, size)));
      this.buf = this.buf.subarray(size);
      this.sync();
    }
    clearTimeout(this.timer);
    this.timer = this.buf.length >= TS ? setTimeout(() => this.flush(), this.flushMs) : null;
  }

  // Drop anything before the next TS sync byte (only happens after an encoder restart).
  sync() {
    if (!this.buf.length || this.buf[0] === 0x47) return;
    let i = 1;
    while (i < this.buf.length && !(this.buf[i] === 0x47 && (i + TS >= this.buf.length || this.buf[i + TS] === 0x47))) i++;
    this.buf = this.buf.subarray(i);
  }

  flush() {
    this.timer = null;
    const whole = Math.floor(this.buf.length / TS) * TS;
    if (!whole) return;
    this.onPayload(Buffer.from(this.buf.subarray(0, whole)));
    this.buf = this.buf.subarray(whole);
  }

  reset() {
    clearTimeout(this.timer);
    this.timer = null;
    this.buf = Buffer.alloc(0);
  }
}

module.exports = { TsChunker };
