'use strict';

// Framing for the engine -> control app pipe that carries the encoded stream.
// Each message is: u32 length | u8 kind | u32 timestamp | payload
//   kind 0      : the encoder (re)started; a fresh stream follows
//   kind 8/9/18 : an FLV tag (audio / video / script data)
// Whole messages only, so an encoder restart can never leave half a tag behind.

const { EventEmitter } = require('events');

const MAX_MESSAGE = 32 * 1024 * 1024;

function encodeMessage(kind, timestamp, data) {
  const head = Buffer.alloc(9);
  head.writeUInt32BE(5 + data.length, 0);
  head[4] = kind;
  head.writeUInt32BE(timestamp >>> 0, 5);
  return Buffer.concat([head, data]);
}

class MessageReader extends EventEmitter {
  constructor() {
    super();
    this.buf = Buffer.alloc(0);
  }

  push(chunk) {
    this.buf = this.buf.length ? Buffer.concat([this.buf, chunk]) : Buffer.from(chunk);
    while (this.buf.length >= 4) {
      const len = this.buf.readUInt32BE(0);
      if (len < 5 || len > MAX_MESSAGE) {
        this.buf = Buffer.alloc(0);
        this.emit('corrupt');
        return;
      }
      if (this.buf.length < 4 + len) return;
      const kind = this.buf[4];
      const timestamp = this.buf.readUInt32BE(5);
      const data = Buffer.from(this.buf.subarray(9, 4 + len));
      this.buf = this.buf.subarray(4 + len);
      if (kind === 0) this.emit('reset');
      else this.emit('tag', { type: kind, timestamp, data });
    }
  }
}

module.exports = { encodeMessage, MessageReader };
