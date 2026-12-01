'use strict';

// Minimal AMF0 encoder/decoder: enough for RTMP commands and FLV metadata.

class EcmaArray {
  constructor(obj) { this.obj = obj; }
}

function encodeValue(v, parts) {
  if (v === null) {
    parts.push(Buffer.from([0x05]));
  } else if (v === undefined) {
    parts.push(Buffer.from([0x06]));
  } else if (typeof v === 'number') {
    const b = Buffer.alloc(9);
    b[0] = 0x00;
    b.writeDoubleBE(v, 1);
    parts.push(b);
  } else if (typeof v === 'boolean') {
    parts.push(Buffer.from([0x01, v ? 1 : 0]));
  } else if (typeof v === 'string') {
    const s = Buffer.from(v, 'utf8');
    if (s.length > 0xffff) {
      const h = Buffer.alloc(5);
      h[0] = 0x0c;
      h.writeUInt32BE(s.length, 1);
      parts.push(h, s);
    } else {
      const h = Buffer.alloc(3);
      h[0] = 0x02;
      h.writeUInt16BE(s.length, 1);
      parts.push(h, s);
    }
  } else if (Array.isArray(v)) {
    const h = Buffer.alloc(5);
    h[0] = 0x0a;
    h.writeUInt32BE(v.length, 1);
    parts.push(h);
    for (const x of v) encodeValue(x, parts);
  } else if (v instanceof EcmaArray) {
    const h = Buffer.alloc(5);
    h[0] = 0x08;
    h.writeUInt32BE(Object.keys(v.obj).length, 1);
    parts.push(h);
    encodeProps(v.obj, parts);
  } else if (typeof v === 'object') {
    parts.push(Buffer.from([0x03]));
    encodeProps(v, parts);
  } else {
    parts.push(Buffer.from([0x06]));
  }
}

function encodeProps(obj, parts) {
  for (const [key, val] of Object.entries(obj)) {
    if (val === undefined) continue;
    const kb = Buffer.from(key, 'utf8');
    const h = Buffer.alloc(2);
    h.writeUInt16BE(kb.length, 0);
    parts.push(h, kb);
    encodeValue(val, parts);
  }
  parts.push(Buffer.from([0x00, 0x00, 0x09]));
}

function encode(...values) {
  const parts = [];
  for (const v of values) encodeValue(v, parts);
  return Buffer.concat(parts);
}

function decode(buf) {
  let pos = 0;
  const out = [];

  const str16 = () => {
    const len = buf.readUInt16BE(pos);
    pos += 2;
    const s = buf.toString('utf8', pos, pos + len);
    pos += len;
    return s;
  };
  const props = (target) => {
    while (pos < buf.length) {
      if (pos + 3 <= buf.length && buf[pos] === 0 && buf[pos + 1] === 0 && buf[pos + 2] === 0x09) {
        pos += 3;
        break;
      }
      const key = str16();
      target[key] = value();
    }
    return target;
  };
  const value = () => {
    const t = buf[pos++];
    switch (t) {
      case 0x00: { const v = buf.readDoubleBE(pos); pos += 8; return v; }
      case 0x01: return buf[pos++] !== 0;
      case 0x02: return str16();
      case 0x03: return props({});
      case 0x05: return null;
      case 0x06: return undefined;
      case 0x08: pos += 4; return props({});
      case 0x0a: {
        const n = buf.readUInt32BE(pos);
        pos += 4;
        const arr = [];
        for (let i = 0; i < n; i++) arr.push(value());
        return arr;
      }
      case 0x0b: { const v = buf.readDoubleBE(pos); pos += 10; return new Date(v); }
      case 0x0c: {
        const len = buf.readUInt32BE(pos);
        pos += 4;
        const s = buf.toString('utf8', pos, pos + len);
        pos += len;
        return s;
      }
      default:
        throw new Error(`Unsupported AMF0 type 0x${t.toString(16)}`);
    }
  };

  while (pos < buf.length) out.push(value());
  return out;
}

module.exports = { encode, decode, EcmaArray };
