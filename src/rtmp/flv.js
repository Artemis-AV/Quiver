'use strict';

// Incremental FLV demuxer. ffmpeg writes FLV to a pipe; this turns the byte
// stream back into tags (audio=8, video=9, script=18). If the encoder restarts,
// a new FLV header shows up mid-stream; we report it so timestamps can be
// stitched together, and we resynchronise on garbage.

const { EventEmitter } = require('events');

const SIGNATURE = Buffer.from('FLV\x01', 'latin1');
const MAX_TAG = 16 * 1024 * 1024;

class FlvDemuxer extends EventEmitter {
  constructor() {
    super();
    this.buf = Buffer.alloc(0);
    this.inHeader = true;
  }

  push(chunk) {
    this.buf = this.buf.length ? Buffer.concat([this.buf, chunk]) : Buffer.from(chunk);
    for (;;) {
      if (this.inHeader) {
        if (this.buf.length < 13) return;
        if (!this.buf.subarray(0, 4).equals(SIGNATURE)) {
          if (!this.resync()) return;
          continue;
        }
        const headerSize = this.buf.readUInt32BE(5);
        if (headerSize < 9 || headerSize > 64) {
          this.buf = this.buf.subarray(1);
          if (!this.resync()) return;
          continue;
        }
        if (this.buf.length < headerSize + 4) return;
        this.buf = this.buf.subarray(headerSize + 4);
        this.inHeader = false;
        this.emit('header');
        continue;
      }

      if (this.buf.length < 11) return;
      if (this.buf.subarray(0, 4).equals(SIGNATURE)) { // encoder restarted
        this.inHeader = true;
        continue;
      }
      const type = this.buf[0] & 0x1f;
      const size = this.buf.readUIntBE(1, 3);
      if ((type !== 8 && type !== 9 && type !== 18) || size > MAX_TAG) {
        this.emit('warning', 'FLV stream out of sync, resynchronising');
        this.buf = this.buf.subarray(1);
        this.inHeader = true;
        if (!this.resync()) return;
        continue;
      }
      if (this.buf.length < 11 + size + 4) return;
      const timestamp = (this.buf.readUIntBE(4, 3) | (this.buf[7] << 24)) >>> 0;
      const data = Buffer.from(this.buf.subarray(11, 11 + size));
      this.buf = this.buf.subarray(11 + size + 4);
      this.emit('tag', { type, timestamp, data });
    }
  }

  // Drop bytes until the next FLV signature. Returns false if more data is needed.
  resync() {
    const idx = this.buf.indexOf(SIGNATURE);
    if (idx < 0) {
      this.buf = this.buf.subarray(Math.max(0, this.buf.length - 3));
      this.inHeader = true;
      return false;
    }
    this.buf = this.buf.subarray(idx);
    this.inHeader = true;
    return true;
  }
}

module.exports = { FlvDemuxer };
