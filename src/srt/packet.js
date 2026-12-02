'use strict';

// SRT packet layout (see the SRT protocol draft, draft-sharabayko-srt).
//
// Every packet starts with a 16-byte header. Data packets carry a sequence
// number, a message number with flags, a timestamp in microseconds since the
// connection started, and the receiver's socket ID. Control packets carry a
// type, type-specific info, the timestamp and the socket ID, followed by a
// control information field (CIF).

const CTRL = {
  HANDSHAKE: 0x0000,
  KEEPALIVE: 0x0001,
  ACK: 0x0002,
  NAK: 0x0003,
  CONGESTION: 0x0004,
  SHUTDOWN: 0x0005,
  ACKACK: 0x0006,
  DROPREQ: 0x0007,
  PEERERROR: 0x0008,
};

const HS_TYPE = {
  INDUCTION: 0x00000001,
  WAVEAHAND: 0x00000000,
  CONCLUSION: 0xffffffff,
  AGREEMENT: 0xfffffffe,
  DONE: 0xfffffffd,
};

const SRT_MAGIC = 0x4a17;                       // extension field of an HSv5 induction response
const HS_EXT = { HSREQ: 0x1, KMREQ: 0x2, CONFIG: 0x4 }; // flags in a conclusion's extension field
const EXT = { HSREQ: 1, HSRSP: 2, KMREQ: 3, KMRSP: 4, SID: 5, CONGESTION: 6, FILTER: 7, GROUP: 8 };
const FLAG = {
  TSBPDSND: 0x01,
  TSBPDRCV: 0x02,
  CRYPT: 0x04,
  TLPKTDROP: 0x08,
  PERIODICNAK: 0x10,
  REXMITFLG: 0x20,
  STREAM: 0x40,
  PACKET_FILTER: 0x80,
};
// Rejection reasons; a rejecting handshake carries 1000 + reason as its type.
const REJECT = {
  UNKNOWN: 0, SYSTEM: 1, PEER: 2, RESOURCE: 3, ROGUE: 4, BACKLOG: 5, IPE: 6, CLOSE: 7,
  VERSION: 8, RDVCOOKIE: 9, BADSECRET: 10, UNSECURE: 11, MESSAGEAPI: 12, CONGESTION: 13,
  FILTER: 14, GROUP: 15, TIMEOUT: 16, CRYPTO: 17,
};
const REJECT_BASE = 1000;

const SEQ_MASK = 0x7fffffff;  // 31-bit packet sequence numbers
const MSG_MASK = 0x03ffffff;  // 26-bit message numbers

const seqNext = (s, n = 1) => (s + n) % 0x80000000;

// How far `to` is ahead of `from` in sequence space (negative if behind).
function seqOff(from, to) {
  let d = to - from;
  if (d > 0x3fffffff) d -= 0x80000000;
  else if (d < -0x3fffffff) d += 0x80000000;
  return d;
}

// ---- data packets --------------------------------------------------------------

// PP = 11 (the whole message is in this packet), O = 0, KK = key used, R = retransmitted.
function dataWord1(msgNo, kk, retransmit) {
  return ((3 << 30) | ((kk & 3) << 27) | ((retransmit ? 1 : 0) << 26) | (msgNo & MSG_MASK)) >>> 0;
}

function buildData({ seq, msgNo, kk = 0, timestamp, dstId, payload }) {
  const b = Buffer.allocUnsafe(16 + payload.length);
  b.writeUInt32BE(seq & SEQ_MASK, 0);
  b.writeUInt32BE(dataWord1(msgNo, kk, false), 4);
  b.writeUInt32BE(timestamp >>> 0, 8);
  b.writeUInt32BE(dstId >>> 0, 12);
  payload.copy(b, 16);
  return b;
}

// Flag an already-built data packet as a retransmission.
function markRetransmit(packet) {
  packet.writeUInt32BE((packet.readUInt32BE(4) | (1 << 26)) >>> 0, 4);
}

// ---- control packets ----------------------------------------------------------------

// Control packets without a body (keepalive, ACKACK, shutdown) still carry
// four zero bytes, as libsrt sends them: libsrt 1.5.4 and later drop control
// packets whose body is empty.
const EMPTY_CIF = Buffer.alloc(4);

function buildControl(type, { subtype = 0, info = 0, timestamp = 0, dstId = 0, cif = null } = {}) {
  if (!cif || !cif.length) cif = EMPTY_CIF;
  const b = Buffer.alloc(16 + cif.length);
  b.writeUInt32BE((((0x8000 | type) << 16) | (subtype & 0xffff)) >>> 0, 0);
  b.writeUInt32BE(info >>> 0, 4);
  b.writeUInt32BE(timestamp >>> 0, 8);
  b.writeUInt32BE(dstId >>> 0, 12);
  cif.copy(b, 16);
  return b;
}

function parse(buf) {
  if (buf.length < 16) return null;
  const w0 = buf.readUInt32BE(0);
  if (w0 & 0x80000000) {
    return {
      control: true,
      type: (w0 >>> 16) & 0x7fff,
      subtype: w0 & 0xffff,
      info: buf.readUInt32BE(4),
      timestamp: buf.readUInt32BE(8),
      dstId: buf.readUInt32BE(12),
      cif: buf.subarray(16),
    };
  }
  const w1 = buf.readUInt32BE(4);
  return {
    control: false,
    seq: w0 & SEQ_MASK,
    msgNo: w1 & MSG_MASK,
    kk: (w1 >>> 27) & 3,
    retransmit: !!(w1 & (1 << 26)),
    timestamp: buf.readUInt32BE(8),
    dstId: buf.readUInt32BE(12),
    payload: buf.subarray(16),
  };
}

// ---- handshake -----------------------------------------------------------------------

function parseHandshake(cif) {
  if (!cif || cif.length < 48) return null;
  const hs = {
    version: cif.readUInt32BE(0),
    encryption: cif.readUInt16BE(4),
    extension: cif.readUInt16BE(6),
    isn: cif.readUInt32BE(8) & SEQ_MASK,
    mtu: cif.readUInt32BE(12),
    flowWindow: cif.readUInt32BE(16),
    type: cif.readUInt32BE(20),
    socketId: cif.readUInt32BE(24),
    cookie: cif.readUInt32BE(28),
    peerIp: Buffer.from(cif.subarray(32, 48)),
    extensions: [],
  };
  let off = 48;
  while (off + 4 <= cif.length) {
    const cmd = cif.readUInt16BE(off);
    const words = cif.readUInt16BE(off + 2);
    const end = off + 4 + words * 4;
    if (end > cif.length) break;
    hs.extensions.push({ cmd, data: Buffer.from(cif.subarray(off + 4, end)) });
    off = end;
  }
  return hs;
}

function buildHandshake(hs) {
  const exts = hs.extensions || [];
  const b = Buffer.alloc(48 + exts.reduce((n, e) => n + 4 + e.data.length, 0));
  b.writeUInt32BE(hs.version >>> 0, 0);
  b.writeUInt16BE(hs.encryption & 0xffff, 4);
  b.writeUInt16BE(hs.extension & 0xffff, 6);
  b.writeUInt32BE(hs.isn >>> 0, 8);
  b.writeUInt32BE(hs.mtu >>> 0, 12);
  b.writeUInt32BE(hs.flowWindow >>> 0, 16);
  b.writeUInt32BE(hs.type >>> 0, 20);
  b.writeUInt32BE(hs.socketId >>> 0, 24);
  b.writeUInt32BE(hs.cookie >>> 0, 28);
  if (hs.peerIp) hs.peerIp.copy(b, 32, 0, 16);
  let off = 48;
  for (const e of exts) {
    if (e.data.length % 4) throw new Error('handshake extension must be whole 32-bit words');
    b.writeUInt16BE(e.cmd, off);
    b.writeUInt16BE(e.data.length / 4, off + 2);
    e.data.copy(b, off + 4);
    off += 4 + e.data.length;
  }
  return b;
}

// HSREQ / HSRSP body: SRT version, SRT flags, then the two TSBPD delays (ms).
function parseSrtHs(data) {
  if (!data || data.length < 12) return null;
  const latency = data.readUInt32BE(8);
  return { version: data.readUInt32BE(0), flags: data.readUInt32BE(4), rcvDelay: latency >>> 16, sndDelay: latency & 0xffff };
}

function buildSrtHs({ version, flags, rcvDelay, sndDelay }) {
  const b = Buffer.alloc(12);
  b.writeUInt32BE(version >>> 0, 0);
  b.writeUInt32BE(flags >>> 0, 4);
  b.writeUInt32BE((((rcvDelay & 0xffff) << 16) | (sndDelay & 0xffff)) >>> 0, 8);
  return b;
}

// String extensions (stream ID, congestion type) are packed in 32-bit words
// with the bytes of each word reversed, as libsrt writes them.
function parseHsString(data) {
  const bytes = Buffer.from(data);
  for (let i = 0; i + 4 <= bytes.length; i += 4) bytes.subarray(i, i + 4).reverse();
  const nul = bytes.indexOf(0);
  return bytes.subarray(0, nul >= 0 ? nul : bytes.length).toString('utf8');
}

// The peer address field as libsrt fills it for IPv4 (each 32-bit word byte-swapped).
function peerIpField(address) {
  const b = Buffer.alloc(16);
  const parts = String(address || '').replace(/^::ffff:/, '').split('.').map((n) => parseInt(n, 10));
  if (parts.length === 4 && parts.every((n) => n >= 0 && n <= 255)) {
    b[0] = parts[3];
    b[1] = parts[2];
    b[2] = parts[1];
    b[3] = parts[0];
  }
  return b;
}

// NAK loss list: single sequence numbers, or ranges whose first word has the top bit set.
function parseLossList(cif) {
  const out = [];
  for (let off = 0; off + 4 <= cif.length; off += 4) {
    const v = cif.readUInt32BE(off);
    if (v & 0x80000000) {
      if (off + 8 > cif.length) break;
      out.push([v & SEQ_MASK, cif.readUInt32BE(off + 4) & SEQ_MASK]);
      off += 4;
    } else {
      out.push([v & SEQ_MASK, v & SEQ_MASK]);
    }
  }
  return out;
}

module.exports = {
  CTRL, HS_TYPE, SRT_MAGIC, HS_EXT, EXT, FLAG, REJECT, REJECT_BASE, SEQ_MASK, MSG_MASK,
  seqNext, seqOff, buildData, markRetransmit, buildControl, parse,
  parseHandshake, buildHandshake, parseSrtHs, buildSrtHs, parseHsString, peerIpField, parseLossList,
};
