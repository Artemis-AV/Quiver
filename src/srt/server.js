'use strict';

// A small SRT listener for sending live MPEG-TS, written for Overlay Studio's
// encoder thread.
//
// Receivers (vMix, OBS, ffmpeg, hardware decoders) connect to it as callers:
// srt://<this machine>:<port>. Each one gets its own SRT connection: the HSv5
// caller-listener handshake, then data packets stamped for timestamp-based
// delivery, retransmission on NAK, ACKACK replies so the receiver can measure
// round-trip time, keepalives, and AES-CTR encryption when a passphrase is set.
// Any number of receivers can watch the same output at once.

const dgram = require('dgram');
const crypto = require('crypto');
const { EventEmitter } = require('events');
const P = require('./packet');
const SC = require('./crypto');

const SRT_VERSION = 0x010503;              // what we tell peers we speak (1.5.3)
const MAX_PAYLOAD = 1316;                  // 7 MPEG-TS packets
const MTU = 1500;
const FLOW_WINDOW = 8192;
const KEEPALIVE_MS = 1000;
const PEER_IDLE_MS = 5000;                 // libsrt's default peer idle timeout
const MAX_BUFFERED = 8192;                 // packets kept for retransmission, per receiver
const MAX_REXMIT_PER_NAK = 4096;
const MAX_PEERS = 32;

const nowUs = () => Number(process.hrtime.bigint() / 1000n);

class Peer {
  constructor({ address, port, peerId, socketId, isn, latencyMs, mtu, flowWindow, crypt, response, streamId, start }) {
    this.address = address;
    this.port = port;
    this.peerId = peerId;            // the receiver's socket ID: destination of everything we send
    this.socketId = socketId;        // ours: destination of everything it sends
    this.nextSeq = isn;              // HSv5: the listener sends from the caller's ISN
    this.msgNo = 1;
    this.latencyMs = latencyMs;
    this.mtu = mtu;
    this.flowWindow = flowWindow;
    this.crypt = crypt;              // { key, kk, salt } or null
    this.response = response;        // our conclusion, resent if the caller repeats its own
    this.streamId = streamId || '';
    this.start = start;              // microsecond clock zero for this connection's timestamps
    this.sent = new Map();           // seq -> { packet, at }
    this.lastHeard = Date.now();
    this.lastSent = Date.now();
    this.connectedAt = Date.now();
    this.rttUs = 0;
    this.stats = { packets: 0, bytes: 0, retransmitted: 0, naks: 0, dropped: 0 };
    this.window = { bytes: 0, packets: 0, retransmitted: 0 };
    this.kbps = 0;
  }

  get key() {
    return `${this.address}:${this.port}`;
  }

  timestamp() {
    return (nowUs() - this.start) >>> 0;
  }
}

class SrtServer extends EventEmitter {
  constructor({ port = 9000, host = '0.0.0.0', latencyMs = 120, passphrase = '', log } = {}) {
    super();
    this.port = port;
    this.host = host;
    this.latencyMs = Math.max(20, Math.min(8000, Math.round(latencyMs)));
    this.passphrase = passphrase ? String(passphrase) : '';
    this.log = log || (() => {});
    this.socket = null;
    this.peers = new Map();          // our socket ID -> Peer
    this.byCaller = new Map();       // "addr:port/callerId" -> Peer
    this.secret = crypto.randomBytes(16);
    this.started = nowUs();
    this.timer = null;
    this.statsTimer = null;
  }

  get listening() {
    return !!this.socket;
  }

  get receivers() {
    return this.peers.size;
  }

  listen() {
    return new Promise((resolve, reject) => {
      const sock = dgram.createSocket({ type: 'udp4' });
      const onError = (err) => {
        sock.close();
        reject(err);
      };
      sock.once('error', onError);
      sock.bind(this.port, this.host, () => {
        sock.off('error', onError);
        sock.on('error', (err) => this.emit('error', err));
        sock.on('message', (msg, rinfo) => this.onMessage(msg, rinfo));
        try {
          sock.setSendBufferSize(4 * 1024 * 1024);
          sock.setRecvBufferSize(1024 * 1024);
        } catch { /* the OS keeps its default */ }
        this.socket = sock;
        this.port = sock.address().port;
        this.timer = setInterval(() => this.housekeeping(), 100);
        this.statsTimer = setInterval(() => this.rollStats(), 1000);
        resolve(this.port);
      });
    });
  }

  close() {
    clearInterval(this.timer);
    clearInterval(this.statsTimer);
    this.timer = null;
    this.statsTimer = null;
    for (const peer of [...this.peers.values()]) this.drop(peer, 'server closing', true);
    if (this.socket) {
      const s = this.socket;
      this.socket = null;
      setTimeout(() => { try { s.close(); } catch { /* already closed */ } }, 20);
    }
  }

  // Send one media payload (at most 1316 bytes of MPEG-TS) to every receiver.
  send(payload) {
    if (!this.socket || !this.peers.size) return;
    if (payload.length > MAX_PAYLOAD) {
      for (let off = 0; off < payload.length; off += MAX_PAYLOAD) this.send(payload.subarray(off, off + MAX_PAYLOAD));
      return;
    }
    const nowMs = Date.now();
    for (const peer of this.peers.values()) {
      const seq = peer.nextSeq;
      const body = peer.crypt ? SC.cryptPayload(peer.crypt.key, peer.crypt.salt, seq, payload) : payload;
      const packet = P.buildData({
        seq,
        msgNo: peer.msgNo,
        kk: peer.crypt ? peer.crypt.kk : 0,
        timestamp: peer.timestamp(),
        dstId: peer.peerId,
        payload: body,
      });
      peer.nextSeq = P.seqNext(seq);
      peer.msgNo = peer.msgNo >= P.MSG_MASK ? 1 : peer.msgNo + 1;
      peer.sent.set(seq, { packet, at: nowMs });
      if (peer.sent.size > MAX_BUFFERED) {
        const oldest = peer.sent.keys().next().value;
        peer.sent.delete(oldest);
      }
      this.write(peer, packet);
      peer.stats.packets++;
      peer.stats.bytes += packet.length;
      peer.window.packets++;
      peer.window.bytes += packet.length;
    }
  }

  stats() {
    return {
      port: this.port,
      receivers: this.peers.size,
      kbps: [...this.peers.values()].reduce((n, p) => n + p.kbps, 0),
      peers: [...this.peers.values()].map((p) => ({
        address: p.address,
        port: p.port,
        streamId: p.streamId,
        encrypted: !!p.crypt,
        latencyMs: p.latencyMs,
        rttMs: Math.round(p.rttUs / 100) / 10,
        kbps: p.kbps,
        packets: p.stats.packets,
        retransmitted: p.stats.retransmitted,
        connectedAt: p.connectedAt,
      })),
    };
  }

  // ---- internals ---------------------------------------------------------------------

  write(peer, buf) {
    if (!this.socket) return;
    peer.lastSent = Date.now();
    this.socket.send(buf, peer.port, peer.address, () => {});
  }

  sendControl(peer, type, opts = {}) {
    this.write(peer, P.buildControl(type, { timestamp: peer.timestamp(), dstId: peer.peerId, ...opts }));
  }

  onMessage(msg, rinfo) {
    const pkt = P.parse(msg);
    if (!pkt || !pkt.control) return; // receivers don't send us media
    if (pkt.type === P.CTRL.HANDSHAKE) {
      this.onHandshake(pkt, rinfo);
      return;
    }
    const peer = this.peers.get(pkt.dstId);
    if (!peer || peer.address !== rinfo.address || peer.port !== rinfo.port) return;
    peer.lastHeard = Date.now();
    switch (pkt.type) {
      case P.CTRL.ACK: this.onAck(peer, pkt); break;
      case P.CTRL.NAK: this.onNak(peer, pkt); break;
      case P.CTRL.SHUTDOWN: this.drop(peer, 'receiver disconnected', false); break;
      default: break; // keepalive, ACKACK, congestion warnings: nothing to do
    }
  }

  onAck(peer, pkt) {
    if (pkt.cif.length < 4) return;
    const acked = pkt.cif.readUInt32BE(0) & P.SEQ_MASK; // the next sequence number the receiver expects
    if (pkt.cif.length >= 8) {
      const rtt = pkt.cif.readUInt32BE(4);
      if (rtt > 0 && rtt < 10000000) peer.rttUs = rtt;
    }
    // Full ACKs carry an ACK number and want an ACKACK back (light ACKs are 4 bytes).
    if (pkt.cif.length > 4) this.sendControl(peer, P.CTRL.ACKACK, { info: pkt.info });
    for (const seq of peer.sent.keys()) {
      if (P.seqOff(seq, acked) <= 0) break;
      peer.sent.delete(seq);
    }
  }

  onNak(peer, pkt) {
    peer.stats.naks++;
    let budget = MAX_REXMIT_PER_NAK;
    for (const [first, last] of P.parseLossList(pkt.cif)) {
      const span = P.seqOff(first, last);
      if (span < 0 || span > MAX_BUFFERED) continue;
      let missingFrom = null;
      let missingTo = null;
      for (let i = 0, seq = first; i <= span && budget > 0; i++, seq = P.seqNext(seq)) {
        const entry = peer.sent.get(seq);
        if (entry) {
          const copy = Buffer.from(entry.packet);
          P.markRetransmit(copy);
          this.write(peer, copy);
          budget--;
          peer.stats.retransmitted++;
          peer.window.retransmitted++;
        } else {
          if (missingFrom === null) missingFrom = seq;
          missingTo = seq;
        }
      }
      // Packets we no longer have: tell the receiver to stop waiting for them.
      if (missingFrom !== null) {
        const cif = Buffer.alloc(8);
        cif.writeUInt32BE(missingFrom, 0);
        cif.writeUInt32BE(missingTo, 4);
        this.sendControl(peer, P.CTRL.DROPREQ, { info: 0, cif });
        peer.stats.dropped += P.seqOff(missingFrom, missingTo) + 1;
      }
    }
  }

  // SYN cookies tie the conclusion to an induction from the same address
  // without keeping state for callers that never finish the handshake.
  cookie(rinfo, minuteOffset) {
    const minute = Math.floor(Date.now() / 60000) + minuteOffset;
    const h = crypto.createHmac('sha256', this.secret).update(`${rinfo.address}:${rinfo.port}:${minute}`).digest();
    return h.readUInt32BE(0) || 1;
  }

  onHandshake(pkt, rinfo) {
    const hs = P.parseHandshake(pkt.cif);
    if (!hs) return;
    if (hs.type === P.HS_TYPE.INDUCTION) {
      this.respondInduction(hs, rinfo);
    } else if (hs.type === P.HS_TYPE.CONCLUSION) {
      this.respondConclusion(hs, rinfo);
    }
    // Rendezvous handshakes (waveahand/agreement) aren't supported: callers only.
  }

  respondInduction(hs, rinfo) {
    const resp = P.buildHandshake({
      version: 5,
      encryption: this.passphrase ? 2 : 0, // advertise AES-128 when a passphrase is set
      extension: P.SRT_MAGIC,
      isn: hs.isn,
      mtu: Math.min(hs.mtu || MTU, MTU),
      flowWindow: Math.min(hs.flowWindow || FLOW_WINDOW, FLOW_WINDOW),
      type: P.HS_TYPE.INDUCTION,
      socketId: hs.socketId,
      cookie: this.cookie(rinfo, 0),
      peerIp: P.peerIpField(rinfo.address),
    });
    this.sendRaw(P.buildControl(P.CTRL.HANDSHAKE, {
      timestamp: (nowUs() - this.started) >>> 0,
      dstId: hs.socketId,
      cif: resp,
    }), rinfo);
  }

  reject(hs, rinfo, reason, why) {
    this.log(`srt: rejected ${rinfo.address}:${rinfo.port}: ${why}`);
    this.emit('rejected', { address: rinfo.address, port: rinfo.port, reason, why });
    const resp = P.buildHandshake({
      ...hs,
      version: 5,
      encryption: 0,
      extension: 0,
      type: P.REJECT_BASE + reason,
      extensions: [],
      peerIp: P.peerIpField(rinfo.address),
    });
    this.sendRaw(P.buildControl(P.CTRL.HANDSHAKE, {
      timestamp: (nowUs() - this.started) >>> 0,
      dstId: hs.socketId,
      cif: resp,
    }), rinfo);
  }

  respondConclusion(hs, rinfo) {
    const callerKey = `${rinfo.address}:${rinfo.port}/${hs.socketId}`;
    const existing = this.byCaller.get(callerKey);
    if (existing) {
      // Our answer got lost: say the same thing again.
      this.write(existing, P.buildControl(P.CTRL.HANDSHAKE, {
        timestamp: existing.timestamp(),
        dstId: existing.peerId,
        cif: existing.response,
      }));
      return;
    }
    if (hs.cookie !== this.cookie(rinfo, 0) && hs.cookie !== this.cookie(rinfo, -1)) return; // stale or forged
    if (hs.version < 5) return this.reject(hs, rinfo, P.REJECT.VERSION, 'the receiver uses the old HSv4 handshake (SRT before 1.3)');
    if (this.peers.size >= MAX_PEERS) return this.reject(hs, rinfo, P.REJECT.BACKLOG, 'too many receivers');

    const ext = (cmd) => hs.extensions.find((e) => e.cmd === cmd);
    const hsreq = P.parseSrtHs(ext(P.EXT.HSREQ) && ext(P.EXT.HSREQ).data);
    if (!hsreq) return this.reject(hs, rinfo, P.REJECT.ROGUE, 'no SRT handshake extension');
    const congestion = ext(P.EXT.CONGESTION) ? P.parseHsString(ext(P.EXT.CONGESTION).data) : 'live';
    if (congestion && congestion !== 'live') return this.reject(hs, rinfo, P.REJECT.CONGESTION, `the receiver wants "${congestion}" mode; only live mode is served`);
    if (ext(P.EXT.FILTER)) return this.reject(hs, rinfo, P.REJECT.FILTER, 'packet filters (FEC) are not supported');
    if (ext(P.EXT.GROUP)) return this.reject(hs, rinfo, P.REJECT.GROUP, 'connection bonding is not supported');
    if (hsreq.flags & P.FLAG.STREAM) return this.reject(hs, rinfo, P.REJECT.MESSAGEAPI, 'stream (file) API is not supported');

    // Encryption: both sides need the same passphrase, or neither.
    let crypt = null;
    let kmrsp = null;
    const kmreq = ext(P.EXT.KMREQ);
    if (this.passphrase && !kmreq) return this.reject(hs, rinfo, P.REJECT.UNSECURE, 'a passphrase is required');
    if (!this.passphrase && kmreq) return this.reject(hs, rinfo, P.REJECT.UNSECURE, 'the receiver set a passphrase, but this output has none');
    if (kmreq) {
      const km = SC.parseKm(kmreq.data);
      if (!km) return this.reject(hs, rinfo, P.REJECT.ROGUE, 'unreadable key material');
      const res = SC.acceptKm(km, this.passphrase);
      if (!res.ok) {
        return res.reason === 'bad-secret'
          ? this.reject(hs, rinfo, P.REJECT.BADSECRET, 'wrong passphrase')
          : this.reject(hs, rinfo, P.REJECT.CRYPTO, 'the receiver asked for AES-GCM; only AES-CTR is supported');
      }
      crypt = { key: res.key, kk: res.kk, salt: res.salt };
      kmrsp = kmreq.data; // echoing the key material confirms it
    }

    // Latency: the larger of what each side asked for. Write it in both fields.
    const latencyMs = Math.min(0xffff, Math.max(this.latencyMs, hsreq.rcvDelay, hsreq.sndDelay));
    const streamId = ext(P.EXT.SID) ? P.parseHsString(ext(P.EXT.SID).data) : '';

    let socketId;
    do socketId = crypto.randomBytes(4).readUInt32BE(0) & 0x3fffffff; while (!socketId || this.peers.has(socketId));

    const flags = P.FLAG.TSBPDSND | P.FLAG.TSBPDRCV | P.FLAG.TLPKTDROP | P.FLAG.PERIODICNAK | P.FLAG.REXMITFLG | (crypt ? P.FLAG.CRYPT : 0);
    const extensions = [{ cmd: P.EXT.HSRSP, data: P.buildSrtHs({ version: SRT_VERSION, flags, rcvDelay: latencyMs, sndDelay: latencyMs }) }];
    if (kmrsp) extensions.push({ cmd: P.EXT.KMRSP, data: kmrsp });
    const mtu = Math.min(hs.mtu || MTU, MTU);
    const flowWindow = Math.min(hs.flowWindow || FLOW_WINDOW, FLOW_WINDOW);
    const response = P.buildHandshake({
      version: 5,
      encryption: crypt ? crypt.key.length / 8 : 0,
      extension: P.HS_EXT.HSREQ | (kmrsp ? P.HS_EXT.KMREQ : 0),
      isn: hs.isn,
      mtu,
      flowWindow,
      type: P.HS_TYPE.CONCLUSION,
      socketId,
      cookie: hs.cookie,
      peerIp: P.peerIpField(rinfo.address),
      extensions,
    });

    const peer = new Peer({
      address: rinfo.address,
      port: rinfo.port,
      peerId: hs.socketId,
      socketId,
      isn: hs.isn,
      latencyMs,
      mtu,
      flowWindow,
      crypt,
      response,
      streamId,
      start: nowUs(),
    });
    peer.callerKey = callerKey;
    this.peers.set(socketId, peer);
    this.byCaller.set(callerKey, peer);
    this.write(peer, P.buildControl(P.CTRL.HANDSHAKE, { timestamp: peer.timestamp(), dstId: peer.peerId, cif: response }));
    this.log(`srt: ${peer.key} connected (latency ${latencyMs} ms${crypt ? ', encrypted' : ''}${streamId ? `, stream id "${streamId}"` : ''})`);
    this.emit('connect', { address: peer.address, port: peer.port, streamId, latencyMs, encrypted: !!crypt });
    this.emit('change');
  }

  sendRaw(buf, rinfo) {
    if (this.socket) this.socket.send(buf, rinfo.port, rinfo.address, () => {});
  }

  drop(peer, why, notify) {
    if (!this.peers.has(peer.socketId)) return;
    if (notify) {
      try { this.sendControl(peer, P.CTRL.SHUTDOWN); } catch { /* socket closing */ }
    }
    this.peers.delete(peer.socketId);
    this.byCaller.delete(peer.callerKey);
    this.log(`srt: ${peer.key} disconnected (${why})`);
    this.emit('disconnect', { address: peer.address, port: peer.port, why, stats: { ...peer.stats } });
    this.emit('change');
  }

  housekeeping() {
    const now = Date.now();
    for (const peer of [...this.peers.values()]) {
      if (now - peer.lastHeard > PEER_IDLE_MS) {
        this.drop(peer, 'receiver stopped responding', false);
        continue;
      }
      if (now - peer.lastSent >= KEEPALIVE_MS) this.sendControl(peer, P.CTRL.KEEPALIVE);
      // Past its play time a receiver can't use a packet any more: stop keeping it.
      const keepMs = Math.max(peer.latencyMs * 2, peer.latencyMs + 1000);
      for (const [seq, entry] of peer.sent) {
        if (now - entry.at <= keepMs) break;
        peer.sent.delete(seq);
      }
    }
  }

  rollStats() {
    for (const peer of this.peers.values()) {
      peer.kbps = Math.round((peer.window.bytes * 8) / 1000);
      peer.window = { bytes: 0, packets: 0, retransmitted: 0 };
    }
    this.emit('stats', this.stats());
  }
}

module.exports = { SrtServer, MAX_PAYLOAD };
