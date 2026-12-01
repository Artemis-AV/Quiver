'use strict';

// A small, play-only RTMP server.
//
// Each output with RTMP enabled feeds its encoded stream (FLV tags) into a
// LiveStream. Players (OBS media sources, vMix, VLC, ffplay, hardware decoders)
// connect to rtmp://<host>:<port>/live/<key>. New players start instantly on
// the most recent keyframe (GOP cache). Players may connect before an output
// goes live; they wait and start as soon as it does.

const net = require('net');
const os = require('os');
const { EventEmitter } = require('events');
const amf = require('./amf0');
const { SIG_SIZE, makeResponse } = require('./handshake');

const CSID = { PROTOCOL: 2, COMMAND: 3, DATA: 4, AUDIO: 5, VIDEO: 6 };
const MSG = {
  SET_CHUNK_SIZE: 1, ABORT: 2, ACK: 3, USER_CONTROL: 4, WINDOW_ACK: 5, PEER_BW: 6,
  AUDIO: 8, VIDEO: 9, DATA_AMF3: 15, COMMAND_AMF3: 17, DATA_AMF0: 18, COMMAND_AMF0: 20,
};
const OUT_CHUNK_SIZE = 4096;
const WINDOW_SIZE = 5000000;
const MAX_BACKLOG = 6 * 1024 * 1024; // per-player queue before we skip ahead to the next keyframe
const MAX_GOP_BYTES = 64 * 1024 * 1024;

const normKey = (k) => String(k || '').trim().replace(/^\/+|\/+$/g, '').split('?')[0].toLowerCase();

function basicHeader(fmt, csid) {
  if (csid < 64) return Buffer.from([(fmt << 6) | csid]);
  if (csid < 320) return Buffer.from([fmt << 6, csid - 64]);
  return Buffer.from([(fmt << 6) | 1, (csid - 64) & 0xff, (csid - 64) >> 8]);
}

// FLV script tags carry "onMetaData" (sometimes wrapped in "@setDataFrame").
function toMetadata(data) {
  try {
    const values = amf.decode(data);
    if (values[0] === 'onMetaData') return data;
    if (values[0] === '@setDataFrame' && values[1] === 'onMetaData') return amf.encode(...values.slice(1));
  } catch { /* not AMF we understand */ }
  return null;
}

const isKeyframe = (tag) => tag.type === MSG.VIDEO && (tag.data[0] >> 4) === 1;

class LiveStream {
  constructor(key, label) {
    this.key = key;
    this.label = label || key;
    this.players = new Set();
    this.live = false;
    this.tsOffset = 0;
    this.lastTs = 0;
    this.bytes = 0;
    this.kbps = 0;
    this.clear();
  }

  clear() {
    this.metadata = null;
    this.avcHeader = null;
    this.aacHeader = null;
    this.gop = [];
    this.gopBytes = 0;
  }

  // An encoder session starts (or restarts): keep timestamps moving forward for
  // anyone already watching, and forget codec state from the previous session.
  begin() {
    if (this.lastTs > 0) this.tsOffset = this.lastTs + 40;
    this.clear();
    if (!this.live) {
      this.live = true;
      for (const p of this.players) p.streamStarted(this);
    }
  }

  end() {
    if (!this.live) return;
    this.live = false;
    this.clear();
    for (const p of this.players) p.streamStopped(this);
  }

  push({ type, timestamp, data }) {
    if (!this.live) this.begin();
    const ts = (timestamp + this.tsOffset) >>> 0;
    if (ts > this.lastTs) this.lastTs = ts;
    this.bytes += data.length;
    const tag = { type, timestamp: ts, data };

    if (type === MSG.DATA_AMF0) {
      const meta = toMetadata(data);
      if (meta) {
        this.metadata = meta;
        for (const p of this.players) p.sendMetadata(meta);
      }
      return;
    }
    if (type === MSG.VIDEO) {
      if ((data[0] & 0x0f) === 7 && data[1] === 0) { // AVC sequence header (SPS/PPS)
        this.avcHeader = tag;
        for (const p of this.players) p.sendConfig(tag);
        return;
      }
      if (isKeyframe(tag)) {
        this.gop = [tag];
        this.gopBytes = data.length;
      } else if (this.gop.length) {
        this.gop.push(tag);
        this.gopBytes += data.length;
      }
    } else if (type === MSG.AUDIO) {
      if ((data[0] >> 4) === 10 && data[1] === 0) { // AAC sequence header
        this.aacHeader = tag;
        for (const p of this.players) p.sendConfig(tag);
        return;
      }
      if (this.gop.length) {
        this.gop.push(tag);
        this.gopBytes += data.length;
      }
    }
    if (this.gopBytes > MAX_GOP_BYTES) {
      this.gop = [];
      this.gopBytes = 0;
    }
    for (const p of this.players) p.sendMedia(tag);
  }
}

class Connection {
  constructor(server, socket) {
    this.server = server;
    this.socket = socket;
    this.remote = `${socket.remoteAddress}:${socket.remotePort}`;
    this.phase = 'c0c1';
    this.buf = Buffer.alloc(0);
    this.inChunkSize = 128;
    this.outChunkSize = 128;
    this.chunkStreams = new Map();
    this.bytesIn = 0;
    this.lastAck = 0;
    this.ackWindow = 0;
    this.nextStreamId = 1;
    this.stream = null;
    this.playStreamId = 0;
    this.needKeyframe = true;
    this.closed = false;

    socket.setNoDelay(true);
    socket.setKeepAlive(true, 10000);
    socket.setTimeout(15000, () => { if (this.phase !== 'chunks') this.destroy(); });
    socket.on('data', (d) => this.onData(d));
    socket.on('error', () => {});
    socket.on('close', () => this.onClose());
  }

  destroy() {
    if (!this.socket.destroyed) this.socket.destroy();
  }

  onClose() {
    if (this.closed) return;
    this.closed = true;
    if (this.stream) this.stream.players.delete(this);
    this.server.connections.delete(this);
    this.server.emit('change');
  }

  onData(data) {
    this.bytesIn += data.length;
    if (this.ackWindow > 0 && this.bytesIn - this.lastAck >= this.ackWindow) {
      this.lastAck = this.bytesIn;
      const p = Buffer.alloc(4);
      p.writeUInt32BE(this.bytesIn >>> 0, 0);
      this.writeMessage(CSID.PROTOCOL, MSG.ACK, 0, 0, p);
    }
    this.buf = this.buf.length ? Buffer.concat([this.buf, data]) : data;
    try {
      this.process();
    } catch (err) {
      this.server.log(`rtmp: dropping ${this.remote}: ${err.message}`);
      this.destroy();
    }
  }

  process() {
    if (this.phase === 'c0c1') {
      if (this.buf.length < 1 + SIG_SIZE) return;
      if (this.buf[0] !== 3 && this.buf[0] !== 6) throw new Error(`unsupported RTMP version ${this.buf[0]}`);
      const c1 = Buffer.from(this.buf.subarray(1, 1 + SIG_SIZE));
      this.buf = this.buf.subarray(1 + SIG_SIZE);
      this.socket.write(makeResponse(c1));
      this.phase = 'c2';
    }
    if (this.phase === 'c2') {
      if (this.buf.length < SIG_SIZE) return;
      this.buf = this.buf.subarray(SIG_SIZE);
      this.phase = 'chunks';
      this.socket.setTimeout(0);
    }
    if (this.phase === 'chunks') this.readChunks();
  }

  readChunks() {
    for (;;) {
      const buf = this.buf;
      if (buf.length < 1) return;
      const fmt = buf[0] >> 6;
      let csid = buf[0] & 0x3f;
      let pos = 1;
      if (csid === 0) {
        if (buf.length < 2) return;
        csid = buf[1] + 64;
        pos = 2;
      } else if (csid === 1) {
        if (buf.length < 3) return;
        csid = buf[1] + buf[2] * 256 + 64;
        pos = 3;
      }
      const headerLen = [11, 7, 3, 0][fmt];
      if (buf.length < pos + headerLen) return;

      let cs = this.chunkStreams.get(csid);
      if (!cs) {
        cs = { length: 0, type: 0, streamId: 0, extended: false, received: 0, parts: [] };
        this.chunkStreams.set(csid, cs);
      }
      let tsField = 0;
      let length = cs.length;
      let type = cs.type;
      let streamId = cs.streamId;
      if (fmt <= 2) tsField = buf.readUIntBE(pos, 3);
      if (fmt <= 1) {
        length = buf.readUIntBE(pos + 3, 3);
        type = buf[pos + 6];
      }
      if (fmt === 0) streamId = buf.readUInt32LE(pos + 7);
      pos += headerLen;
      const extended = fmt <= 2 ? tsField === 0xffffff : cs.extended;
      if (extended) {
        if (buf.length < pos + 4) return;
        pos += 4;
      }
      const take = Math.min(length - cs.received, this.inChunkSize);
      if (take < 0 || buf.length < pos + take) return;

      // The whole chunk is here: commit it.
      cs.length = length;
      cs.type = type;
      cs.streamId = streamId;
      cs.extended = extended;
      if (take > 0) cs.parts.push(buf.subarray(pos, pos + take));
      cs.received += take;
      this.buf = buf.subarray(pos + take);
      if (cs.received >= cs.length) {
        const payload = cs.parts.length === 1 ? cs.parts[0] : Buffer.concat(cs.parts);
        cs.parts = [];
        cs.received = 0;
        this.onMessage(cs.type, cs.streamId, Buffer.from(payload));
        if (this.closed) return;
      }
    }
  }

  onMessage(type, streamId, payload) {
    switch (type) {
      case MSG.SET_CHUNK_SIZE:
        this.inChunkSize = Math.max(1, payload.readUInt32BE(0) & 0x7fffffff);
        break;
      case MSG.ABORT: {
        const cs = this.chunkStreams.get(payload.readUInt32BE(0));
        if (cs) { cs.parts = []; cs.received = 0; }
        break;
      }
      case MSG.WINDOW_ACK:
        this.ackWindow = payload.readUInt32BE(0);
        break;
      case MSG.USER_CONTROL:
        if (payload.readUInt16BE(0) === 6) { // ping request -> ping response
          const p = Buffer.alloc(6);
          p.writeUInt16BE(7, 0);
          payload.copy(p, 2, 2, 6);
          this.writeMessage(CSID.PROTOCOL, MSG.USER_CONTROL, 0, 0, p);
        }
        break;
      case MSG.COMMAND_AMF0:
      case MSG.COMMAND_AMF3:
        this.onCommand(amf.decode(type === MSG.COMMAND_AMF3 ? payload.subarray(1) : payload), streamId);
        break;
      default:
        break; // acks, bandwidth, data: nothing to do for a play-only server
    }
  }

  onCommand(values, streamId) {
    const [name, tid, , ...args] = values;
    const cmdObj = values[2] || {};
    switch (name) {
      case 'connect': {
        this.app = String(cmdObj.app || '').replace(/^\/+|\/+$/g, '').split('?')[0];
        this.writeMessage(CSID.PROTOCOL, MSG.WINDOW_ACK, 0, 0, u32(WINDOW_SIZE));
        this.writeMessage(CSID.PROTOCOL, MSG.PEER_BW, 0, 0, Buffer.concat([u32(WINDOW_SIZE), Buffer.from([2])]));
        this.writeMessage(CSID.PROTOCOL, MSG.SET_CHUNK_SIZE, 0, 0, u32(OUT_CHUNK_SIZE));
        this.outChunkSize = OUT_CHUNK_SIZE;
        this.command(0, '_result', tid,
          { fmsVer: 'FMS/3,0,1,123', capabilities: 31 },
          { level: 'status', code: 'NetConnection.Connect.Success', description: 'Connection succeeded.', objectEncoding: cmdObj.objectEncoding || 0 });
        break;
      }
      case 'createStream':
        this.command(0, '_result', tid, null, this.nextStreamId++);
        break;
      case 'play':
        this.play(String(args[0] || ''), streamId || 1);
        break;
      case 'deleteStream':
      case 'closeStream':
        this.stop();
        break;
      case 'publish':
        this.status(streamId || 1, 'error', 'NetStream.Publish.BadName', 'This server only plays streams; it does not accept publishing.');
        setTimeout(() => this.destroy(), 200);
        break;
      case 'getStreamLength': // live: no fixed length
      case 'releaseStream':
      case 'FCPublish':
        if (tid) this.command(0, '_result', tid, null, 0);
        break;
      default:
        break; // FCSubscribe, _checkbw, pause, receiveAudio/Video...
    }
  }

  play(rawName, msgStreamId) {
    // Accept "key", "live/key" and "key?anything".
    const key = normKey(rawName).split('/').pop();
    const stream = this.server.lookup(key);
    this.playStreamId = msgStreamId;
    if (!stream) {
      this.status(msgStreamId, 'error', 'NetStream.Play.StreamNotFound', `No output uses the stream key "${normKey(rawName)}".`);
      setTimeout(() => this.destroy(), 500);
      return;
    }
    this.stop();
    this.stream = stream;
    stream.players.add(this);
    this.server.emit('change');

    const begin = Buffer.alloc(6);
    begin.writeUInt16BE(0, 0); // StreamBegin
    begin.writeUInt32BE(msgStreamId, 2);
    this.writeMessage(CSID.PROTOCOL, MSG.USER_CONTROL, 0, 0, begin);
    this.status(msgStreamId, 'status', 'NetStream.Play.Reset', `Playing and resetting ${stream.key}.`);
    this.status(msgStreamId, 'status', 'NetStream.Play.Start', `Started playing ${stream.key}.`);
    this.writeMessage(CSID.DATA, MSG.DATA_AMF0, msgStreamId, 0, amf.encode('|RtmpSampleAccess', true, true));
    this.needKeyframe = true;
    if (stream.live) this.sendStartup();
  }

  stop() {
    if (this.stream) {
      this.stream.players.delete(this);
      this.stream = null;
      this.server.emit('change');
    }
  }

  // Bring a new player up to date: metadata, codec headers, then the GOP so far.
  sendStartup() {
    const s = this.stream;
    if (!s) return;
    if (s.metadata) this.sendMetadata(s.metadata);
    if (s.avcHeader) this.sendConfig(s.avcHeader);
    if (s.aacHeader) this.sendConfig(s.aacHeader);
    if (s.gop.length && isKeyframe(s.gop[0])) {
      this.needKeyframe = false;
      for (const tag of s.gop) this.writeTag(tag);
    }
  }

  streamStarted() {
    this.status(this.playStreamId, 'status', 'NetStream.Play.PublishNotify', 'The output is live.');
    this.needKeyframe = true;
  }

  streamStopped() {
    this.status(this.playStreamId, 'status', 'NetStream.Play.UnpublishNotify', 'The output stopped.');
    this.needKeyframe = true;
  }

  sendMetadata(payload) {
    this.writeMessage(CSID.DATA, MSG.DATA_AMF0, this.playStreamId, 0, payload);
  }

  sendConfig(tag) {
    this.writeMessage(tag.type === MSG.VIDEO ? CSID.VIDEO : CSID.AUDIO, tag.type, this.playStreamId, tag.timestamp, tag.data);
  }

  sendMedia(tag) {
    if (this.socket.writableLength > MAX_BACKLOG) {
      this.needKeyframe = true; // the player can't keep up: skip ahead
      return;
    }
    if (this.needKeyframe) {
      if (!isKeyframe(tag)) return;
      this.needKeyframe = false;
    }
    this.writeTag(tag);
  }

  writeTag(tag) {
    this.writeMessage(tag.type === MSG.VIDEO ? CSID.VIDEO : CSID.AUDIO, tag.type, this.playStreamId, tag.timestamp, tag.data);
  }

  command(streamId, name, tid, ...args) {
    this.writeMessage(CSID.COMMAND, MSG.COMMAND_AMF0, streamId, 0, amf.encode(name, tid, ...args));
  }

  status(streamId, level, code, description) {
    this.command(streamId, 'onStatus', 0, null, { level, code, description });
  }

  writeMessage(csid, type, streamId, timestamp, payload) {
    if (this.socket.destroyed) return;
    const ts = timestamp >>> 0;
    const extended = ts >= 0xffffff;
    const head = Buffer.alloc(extended ? 15 : 11);
    head.writeUIntBE(extended ? 0xffffff : ts, 0, 3);
    head.writeUIntBE(payload.length, 3, 3);
    head[6] = type;
    head.writeUInt32LE(streamId >>> 0, 7);
    if (extended) head.writeUInt32BE(ts, 11);
    const parts = [basicHeader(0, csid), head];
    const cont = basicHeader(3, csid);
    const ext = extended ? head.subarray(11) : null;
    for (let off = 0; off < payload.length; off += this.outChunkSize) {
      if (off > 0) {
        parts.push(cont);
        if (ext) parts.push(ext);
      }
      parts.push(payload.subarray(off, Math.min(payload.length, off + this.outChunkSize)));
    }
    this.socket.write(Buffer.concat(parts));
  }
}

function u32(n) {
  const b = Buffer.alloc(4);
  b.writeUInt32BE(n >>> 0, 0);
  return b;
}

class RtmpServer extends EventEmitter {
  constructor({ port = 1935, host = '0.0.0.0', log } = {}) {
    super();
    this.port = port;
    this.host = host;
    this.log = log || (() => {});
    this.streams = new Map();
    this.connections = new Set();
    this.server = null;
    this.statsTimer = null;
  }

  get listening() {
    return !!this.server;
  }

  listen() {
    return new Promise((resolve, reject) => {
      const srv = net.createServer((socket) => {
        const conn = new Connection(this, socket);
        this.connections.add(conn);
      });
      const onError = (err) => reject(err);
      srv.once('error', onError);
      srv.listen(this.port, this.host, () => {
        srv.off('error', onError);
        srv.on('error', (err) => this.emit('error', err));
        this.server = srv;
        this.statsTimer = setInterval(() => {
          for (const s of this.streams.values()) {
            s.kbps = Math.round((s.bytes * 8) / 1000);
            s.bytes = 0;
          }
          this.emit('stats');
        }, 1000);
        resolve();
      });
    });
  }

  close() {
    clearInterval(this.statsTimer);
    this.statsTimer = null;
    for (const c of this.connections) c.destroy();
    this.connections.clear();
    if (this.server) this.server.close();
    this.server = null;
  }

  register(key, label) {
    const k = normKey(key);
    if (!k) return null;
    let s = this.streams.get(k);
    if (!s) {
      s = new LiveStream(k, label);
      this.streams.set(k, s);
    } else if (label) {
      s.label = label;
    }
    return s;
  }

  unregister(key) {
    const k = normKey(key);
    const s = this.streams.get(k);
    if (!s) return;
    for (const p of [...s.players]) p.destroy();
    this.streams.delete(k);
  }

  lookup(key) {
    return this.streams.get(normKey(key)) || null;
  }

  stats() {
    const out = {};
    for (const s of this.streams.values()) out[s.key] = { live: s.live, players: s.players.size, kbps: s.kbps };
    return out;
  }
}

function lanAddresses() {
  const out = [];
  for (const list of Object.values(os.networkInterfaces())) {
    for (const a of list || []) {
      if (a.family === 'IPv4' && !a.internal) out.push(a.address);
    }
  }
  return out;
}

module.exports = { RtmpServer, LiveStream, lanAddresses, normKey };
