//! A small SRT listener for sending live MPEG-TS.
//!
//! Receivers (vMix, OBS, ffmpeg, hardware decoders) connect to it as callers:
//! srt://<this Mac>:<port>. Each gets its own SRT connection: the HSv5
//! caller-listener handshake, then data packets stamped for timestamp-based
//! delivery, retransmission on NAK, ACKACK replies so the receiver can
//! measure round-trip time, keepalives, and AES-CTR encryption when a
//! passphrase is set. Any number of receivers can watch at once.

use super::crypto::{self, Crypt, KmError};
use super::packet::*;
use hmac::{Hmac, Mac};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SRT_VERSION: u32 = 0x010503; // what we tell peers we speak (1.5.3)
pub const MAX_PAYLOAD: usize = 1316; // 7 MPEG-TS packets
const MTU: u32 = 1500;
const FLOW_WINDOW: u32 = 8192;
const KEEPALIVE: Duration = Duration::from_secs(1);
const PEER_IDLE: Duration = Duration::from_secs(5); // libsrt's default peer idle timeout
const MAX_BUFFERED: usize = 8192; // packets kept for retransmission, per receiver
const MAX_REXMIT_PER_NAK: usize = 4096;
const MAX_PEERS: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Connected { addr: SocketAddr, stream_id: String, latency_ms: u32, encrypted: bool },
    Disconnected { addr: SocketAddr, why: String },
    Rejected { addr: SocketAddr, why: String },
}

#[derive(Clone, Debug, Default)]
pub struct PeerStats {
    pub addr: String,
    pub stream_id: String,
    pub encrypted: bool,
    pub latency_ms: u32,
    pub rtt_ms: f32,
    pub kbps: u32,
    pub packets: u64,
    pub retransmitted: u64,
    pub connected_secs: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub port: u16,
    pub receivers: usize,
    pub kbps: u32,
    pub peers: Vec<PeerStats>,
}

struct Peer {
    addr: SocketAddr,
    peer_id: u32,
    socket_id: u32,
    next_seq: u32,
    msg_no: u32,
    latency_ms: u32,
    crypt: Option<Crypt>,
    response: Vec<u8>,
    stream_id: String,
    caller_key: String,
    start: Instant,
    /// (seq, packet, sent at), in sequence order.
    sent: VecDeque<(u32, Vec<u8>, Instant)>,
    last_heard: Instant,
    last_sent: Instant,
    connected_at: Instant,
    rtt_us: u32,
    packets: u64,
    retransmitted: u64,
    window_bytes: u64,
    kbps: u32,
}

impl Peer {
    fn timestamp(&self) -> u32 {
        self.start.elapsed().as_micros() as u32
    }
}

#[derive(Default)]
struct State {
    peers: HashMap<u32, Peer>,
    by_caller: HashMap<String, u32>,
}

type Listener = Box<dyn Fn(Event) + Send>;

struct Shared {
    sock: UdpSocket,
    port: u16,
    latency_ms: u32,
    passphrase: String,
    secret: [u8; 16],
    started: Instant,
    state: Mutex<State>,
    stop: AtomicBool,
    listener: Mutex<Option<Listener>>,
}

pub struct SrtServer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

fn random_u32() -> u32 {
    let mut b = [0u8; 4];
    getrandom::fill(&mut b).expect("random numbers");
    u32::from_be_bytes(b)
}

impl SrtServer {
    /// Listen on a UDP port (0 picks a free one).
    pub fn bind(port: u16, latency_ms: u32, passphrase: &str) -> io::Result<SrtServer> {
        let sock = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
        let _ = sock.set_send_buffer_size(4 * 1024 * 1024);
        let _ = sock.set_recv_buffer_size(1024 * 1024);
        sock.bind(&SocketAddr::from(([0, 0, 0, 0], port)).into())?;
        let sock: UdpSocket = sock.into();
        sock.set_read_timeout(Some(Duration::from_millis(50)))?;
        let port = sock.local_addr()?.port();
        let mut secret = [0u8; 16];
        getrandom::fill(&mut secret).expect("random numbers");
        let shared = Arc::new(Shared {
            sock,
            port,
            latency_ms: latency_ms.clamp(20, 8000),
            passphrase: passphrase.to_string(),
            secret,
            started: Instant::now(),
            state: Mutex::new(State::default()),
            stop: AtomicBool::new(false),
            listener: Mutex::new(None),
        });
        let sh = shared.clone();
        let thread = std::thread::Builder::new().name(format!("srt-{port}")).spawn(move || sh.run())?;
        Ok(SrtServer { shared, thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// Called for connections, disconnections and rejections.
    pub fn on_event(&self, f: impl Fn(Event) + Send + 'static) {
        *self.shared.listener.lock().unwrap() = Some(Box::new(f));
    }

    pub fn receivers(&self) -> usize {
        self.shared.state.lock().unwrap().peers.len()
    }

    /// Send MPEG-TS (a multiple of 188 bytes) to every receiver.
    pub fn send_ts(&self, ts: &[u8]) {
        for chunk in ts.chunks(MAX_PAYLOAD) {
            self.shared.send(chunk);
        }
    }

    pub fn stats(&self) -> Stats {
        let st = self.shared.state.lock().unwrap();
        Stats {
            port: self.shared.port,
            receivers: st.peers.len(),
            kbps: st.peers.values().map(|p| p.kbps).sum(),
            peers: st
                .peers
                .values()
                .map(|p| PeerStats {
                    addr: p.addr.to_string(),
                    stream_id: p.stream_id.clone(),
                    encrypted: p.crypt.is_some(),
                    latency_ms: p.latency_ms,
                    rtt_ms: (p.rtt_us as f32 / 100.0).round() / 10.0,
                    kbps: p.kbps,
                    packets: p.packets,
                    retransmitted: p.retransmitted,
                    connected_secs: p.connected_at.elapsed().as_secs(),
                })
                .collect(),
        }
    }

    pub fn close(&mut self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        let events = {
            let mut st = self.shared.state.lock().unwrap();
            let ids: Vec<u32> = st.peers.keys().copied().collect();
            ids.into_iter().filter_map(|id| self.shared.drop_peer(&mut st, id, "server closing", true)).collect::<Vec<_>>()
        };
        self.shared.emit(events);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for SrtServer {
    fn drop(&mut self) {
        self.close();
    }
}

impl Shared {
    fn run(self: Arc<Self>) {
        let mut buf = [0u8; 2048];
        let mut last_house = Instant::now();
        let mut last_stats = Instant::now();
        while !self.stop.load(Ordering::SeqCst) {
            if let Ok((n, addr)) = self.sock.recv_from(&mut buf) {
                let events = self.on_message(&buf[..n], addr);
                self.emit(events);
            }
            let now = Instant::now();
            if now - last_house >= Duration::from_millis(100) {
                last_house = now;
                let events = self.housekeeping();
                self.emit(events);
            }
            if now - last_stats >= Duration::from_secs(1) {
                last_stats = now;
                let mut st = self.state.lock().unwrap();
                for p in st.peers.values_mut() {
                    p.kbps = (p.window_bytes * 8 / 1000) as u32;
                    p.window_bytes = 0;
                }
            }
        }
    }

    fn emit(&self, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        for e in &events {
            match e {
                Event::Connected { addr, latency_ms, encrypted, stream_id } => log::info!(
                    "srt {}: {addr} connected (latency {latency_ms} ms{}{})",
                    self.port,
                    if *encrypted { ", encrypted" } else { "" },
                    if stream_id.is_empty() { String::new() } else { format!(", stream id \"{stream_id}\"") }
                ),
                Event::Disconnected { addr, why } => log::info!("srt {}: {addr} disconnected ({why})", self.port),
                Event::Rejected { addr, why } => log::info!("srt {}: rejected {addr}: {why}", self.port),
            }
        }
        if let Some(f) = self.listener.lock().unwrap().as_ref() {
            for e in events {
                f(e);
            }
        }
    }

    fn write(&self, peer: &mut Peer, buf: &[u8]) {
        peer.last_sent = Instant::now();
        let _ = self.sock.send_to(buf, peer.addr);
    }

    fn send_control(&self, peer: &mut Peer, kind: u16, info: u32, cif: &[u8]) {
        let pkt = build_control(kind, info, peer.timestamp(), peer.peer_id, cif);
        self.write(peer, &pkt);
    }

    fn send(&self, payload: &[u8]) {
        let mut st = self.state.lock().unwrap();
        if st.peers.is_empty() {
            return;
        }
        let now = Instant::now();
        let ids: Vec<u32> = st.peers.keys().copied().collect();
        for id in ids {
            let peer = st.peers.get_mut(&id).unwrap();
            let seq = peer.next_seq;
            let mut body = payload.to_vec();
            if let Some(c) = &peer.crypt {
                crypto::crypt_payload(c, seq, &mut body);
            }
            let kk = peer.crypt.as_ref().map(|c| c.kk).unwrap_or(0);
            let packet = build_data(seq, peer.msg_no, kk, peer.timestamp(), peer.peer_id, &body);
            peer.next_seq = seq_next(seq);
            peer.msg_no = if peer.msg_no >= MSG_MASK { 1 } else { peer.msg_no + 1 };
            self.write(peer, &packet);
            peer.packets += 1;
            peer.window_bytes += packet.len() as u64;
            peer.sent.push_back((seq, packet, now));
            if peer.sent.len() > MAX_BUFFERED {
                peer.sent.pop_front();
            }
        }
    }

    fn on_message(&self, msg: &[u8], addr: SocketAddr) -> Vec<Event> {
        let Some(pkt) = parse_control(msg) else { return vec![] };
        if pkt.kind == ctrl::HANDSHAKE {
            return self.on_handshake(pkt.cif, addr);
        }
        let mut st = self.state.lock().unwrap();
        let Some(peer) = st.peers.get_mut(&pkt.dst_id) else { return vec![] };
        if peer.addr != addr {
            return vec![];
        }
        peer.last_heard = Instant::now();
        match pkt.kind {
            ctrl::ACK => self.on_ack(peer, pkt.info, pkt.cif),
            ctrl::NAK => self.on_nak(peer, pkt.cif),
            ctrl::SHUTDOWN => {
                let id = pkt.dst_id;
                return self.drop_peer(&mut st, id, "receiver disconnected", false).into_iter().collect();
            }
            _ => {} // keepalive, ACKACK, congestion warnings: nothing to do
        }
        vec![]
    }

    fn on_ack(&self, peer: &mut Peer, info: u32, cif: &[u8]) {
        if cif.len() < 4 {
            return;
        }
        let acked = u32::from_be_bytes([cif[0], cif[1], cif[2], cif[3]]) & SEQ_MASK; // next seq expected
        if cif.len() >= 8 {
            let rtt = u32::from_be_bytes([cif[4], cif[5], cif[6], cif[7]]);
            if rtt > 0 && rtt < 10_000_000 {
                peer.rtt_us = rtt;
            }
        }
        // Full ACKs carry an ACK number and want an ACKACK back (light ACKs are 4 bytes).
        if cif.len() > 4 {
            self.send_control(peer, ctrl::ACKACK, info, &[]);
        }
        while let Some((seq, _, _)) = peer.sent.front() {
            if seq_off(*seq, acked) <= 0 {
                break;
            }
            peer.sent.pop_front();
        }
    }

    fn on_nak(&self, peer: &mut Peer, cif: &[u8]) {
        let mut budget = MAX_REXMIT_PER_NAK;
        for (first, last) in parse_loss_list(cif) {
            let span = seq_off(first, last);
            if !(0..=MAX_BUFFERED as i64).contains(&span) {
                continue;
            }
            let front = peer.sent.front().map(|e| e.0);
            let (mut missing_from, mut missing_to) = (None, None);
            let mut seq = first;
            for _ in 0..=span {
                if budget == 0 {
                    break;
                }
                let idx = front.map(|f| seq_off(f, seq)).filter(|i| *i >= 0 && (*i as usize) < peer.sent.len());
                match idx {
                    Some(i) if peer.sent[i as usize].0 == seq => {
                        let mut copy = peer.sent[i as usize].1.clone();
                        mark_retransmit(&mut copy);
                        self.write(peer, &copy);
                        budget -= 1;
                        peer.retransmitted += 1;
                    }
                    _ => {
                        missing_from.get_or_insert(seq);
                        missing_to = Some(seq);
                    }
                }
                seq = seq_next(seq);
            }
            // Packets we no longer have: tell the receiver to stop waiting for them.
            if let (Some(a), Some(b)) = (missing_from, missing_to) {
                let mut cif = Vec::with_capacity(8);
                cif.extend_from_slice(&a.to_be_bytes());
                cif.extend_from_slice(&b.to_be_bytes());
                self.send_control(peer, ctrl::DROPREQ, 0, &cif);
            }
        }
    }

    /// SYN cookies tie the conclusion to an induction from the same address
    /// without keeping state for callers that never finish the handshake.
    fn cookie(&self, addr: SocketAddr, minute_offset: i64) -> u32 {
        let minute = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 60).unwrap_or(0) as i64 + minute_offset;
        let mut mac = <Hmac<sha2::Sha256>>::new_from_slice(&self.secret).expect("hmac key");
        mac.update(format!("{}:{}:{minute}", addr.ip(), addr.port()).as_bytes());
        let h = mac.finalize().into_bytes();
        u32::from_be_bytes([h[0], h[1], h[2], h[3]]).max(1)
    }

    fn send_raw(&self, kind_ts: u32, dst: u32, cif: &[u8], addr: SocketAddr) {
        let _ = self.sock.send_to(&build_control(ctrl::HANDSHAKE, 0, kind_ts, dst, cif), addr);
    }

    fn on_handshake(&self, cif: &[u8], addr: SocketAddr) -> Vec<Event> {
        let Some(hs) = Handshake::parse(cif) else { return vec![] };
        match hs.kind {
            hs_type::INDUCTION => {
                let resp = Handshake {
                    version: 5,
                    encryption: if self.passphrase.is_empty() { 0 } else { 2 }, // advertise AES-128
                    extension: SRT_MAGIC,
                    isn: hs.isn,
                    mtu: if hs.mtu > 0 { hs.mtu.min(MTU) } else { MTU },
                    flow_window: if hs.flow_window > 0 { hs.flow_window.min(FLOW_WINDOW) } else { FLOW_WINDOW },
                    kind: hs_type::INDUCTION,
                    socket_id: hs.socket_id,
                    cookie: self.cookie(addr, 0),
                    peer_ip: peer_ip_field(addr.ip()),
                    extensions: vec![],
                };
                self.send_raw(self.started.elapsed().as_micros() as u32, hs.socket_id, &resp.build(), addr);
                vec![]
            }
            hs_type::CONCLUSION => self.on_conclusion(hs, addr),
            _ => vec![], // rendezvous isn't supported: callers only
        }
    }

    fn reject(&self, hs: &Handshake, addr: SocketAddr, reason: u32, why: &str) -> Vec<Event> {
        let resp = Handshake {
            version: 5,
            encryption: 0,
            extension: 0,
            kind: REJECT_BASE + reason,
            extensions: vec![],
            peer_ip: peer_ip_field(addr.ip()),
            ..hs.clone()
        };
        self.send_raw(self.started.elapsed().as_micros() as u32, hs.socket_id, &resp.build(), addr);
        vec![Event::Rejected { addr, why: why.to_string() }]
    }

    fn on_conclusion(&self, hs: Handshake, addr: SocketAddr) -> Vec<Event> {
        let caller_key = format!("{addr}/{}", hs.socket_id);
        let mut st = self.state.lock().unwrap();
        if let Some(&id) = st.by_caller.get(&caller_key) {
            // Our answer got lost: say the same thing again.
            let peer = st.peers.get_mut(&id).unwrap();
            let resp = peer.response.clone();
            let pkt = build_control(ctrl::HANDSHAKE, 0, peer.timestamp(), peer.peer_id, &resp);
            self.write(peer, &pkt);
            return vec![];
        }
        if hs.cookie != self.cookie(addr, 0) && hs.cookie != self.cookie(addr, -1) {
            return vec![]; // stale or forged
        }
        if hs.version < 5 {
            return self.reject(&hs, addr, reject::VERSION, "the receiver uses the old HSv4 handshake (SRT before 1.3)");
        }
        if st.peers.len() >= MAX_PEERS {
            return self.reject(&hs, addr, reject::BACKLOG, "too many receivers");
        }
        let Some(hsreq) = hs.ext(ext::HSREQ).and_then(SrtHs::parse) else {
            return self.reject(&hs, addr, reject::ROGUE, "no SRT handshake extension");
        };
        let congestion = hs.ext(ext::CONGESTION).map(parse_hs_string).unwrap_or_else(|| "live".into());
        if !congestion.is_empty() && congestion != "live" {
            return self.reject(&hs, addr, reject::CONGESTION, &format!("the receiver wants \"{congestion}\" mode; only live mode is served"));
        }
        if hs.ext(ext::FILTER).is_some() {
            return self.reject(&hs, addr, reject::FILTER, "packet filters (FEC) are not supported");
        }
        if hs.ext(ext::GROUP).is_some() {
            return self.reject(&hs, addr, reject::GROUP, "connection bonding is not supported");
        }
        if hsreq.flags & flag::STREAM != 0 {
            return self.reject(&hs, addr, reject::MESSAGEAPI, "stream (file) API is not supported");
        }
        // Encryption: both sides need the same passphrase, or neither.
        let kmreq = hs.ext(ext::KMREQ);
        if !self.passphrase.is_empty() && kmreq.is_none() {
            return self.reject(&hs, addr, reject::UNSECURE, "a passphrase is required");
        }
        if self.passphrase.is_empty() && kmreq.is_some() {
            return self.reject(&hs, addr, reject::UNSECURE, "the receiver set a passphrase, but this output has none");
        }
        let mut crypt = None;
        let mut kmrsp = None;
        if let Some(kmreq) = kmreq {
            let Some(km) = crypto::parse_km(kmreq) else {
                return self.reject(&hs, addr, reject::ROGUE, "unreadable key material");
            };
            match crypto::accept_km(&km, &self.passphrase) {
                Ok(c) => crypt = Some(c),
                Err(KmError::BadSecret) => return self.reject(&hs, addr, reject::BADSECRET, "wrong passphrase"),
                Err(KmError::UnsupportedCipher) => {
                    return self.reject(&hs, addr, reject::CRYPTO, "the receiver asked for AES-GCM; only AES-CTR is supported")
                }
            }
            kmrsp = Some(kmreq.to_vec()); // echoing the key material confirms it
        }
        // Latency: the larger of what each side asked for, written in both fields.
        let latency_ms = self.latency_ms.max(hsreq.rcv_delay as u32).max(hsreq.snd_delay as u32).min(0xffff);
        let stream_id = hs.ext(ext::SID).map(parse_hs_string).unwrap_or_default();
        let socket_id = loop {
            let id = random_u32() & 0x3fff_ffff;
            if id != 0 && !st.peers.contains_key(&id) {
                break id;
            }
        };
        let flags = flag::TSBPDSND
            | flag::TSBPDRCV
            | flag::TLPKTDROP
            | flag::PERIODICNAK
            | flag::REXMITFLG
            | if crypt.is_some() { flag::CRYPT } else { 0 };
        let mut extensions = vec![(
            ext::HSRSP,
            SrtHs { version: SRT_VERSION, flags, rcv_delay: latency_ms as u16, snd_delay: latency_ms as u16 }.build(),
        )];
        if let Some(k) = &kmrsp {
            extensions.push((ext::KMRSP, k.clone()));
        }
        let response = Handshake {
            version: 5,
            encryption: crypt.as_ref().map(|c| (c.key.len() / 8) as u16).unwrap_or(0),
            extension: hs_ext::HSREQ | if kmrsp.is_some() { hs_ext::KMREQ } else { 0 },
            isn: hs.isn,
            mtu: if hs.mtu > 0 { hs.mtu.min(MTU) } else { MTU },
            flow_window: if hs.flow_window > 0 { hs.flow_window.min(FLOW_WINDOW) } else { FLOW_WINDOW },
            kind: hs_type::CONCLUSION,
            socket_id,
            cookie: hs.cookie,
            peer_ip: peer_ip_field(addr.ip()),
            extensions,
        }
        .build();
        let now = Instant::now();
        let encrypted = crypt.is_some();
        let mut peer = Peer {
            addr,
            peer_id: hs.socket_id,
            socket_id,
            next_seq: hs.isn, // HSv5: the listener sends from the caller's ISN
            msg_no: 1,
            latency_ms,
            crypt,
            response,
            stream_id: stream_id.clone(),
            caller_key: caller_key.clone(),
            start: now,
            sent: VecDeque::new(),
            last_heard: now,
            last_sent: now,
            connected_at: now,
            rtt_us: 0,
            packets: 0,
            retransmitted: 0,
            window_bytes: 0,
            kbps: 0,
        };
        let resp = peer.response.clone();
        let pkt = build_control(ctrl::HANDSHAKE, 0, peer.timestamp(), peer.peer_id, &resp);
        self.write(&mut peer, &pkt);
        st.peers.insert(socket_id, peer);
        st.by_caller.insert(caller_key, socket_id);
        vec![Event::Connected { addr, stream_id, latency_ms, encrypted }]
    }

    fn drop_peer(&self, st: &mut State, id: u32, why: &str, notify: bool) -> Option<Event> {
        let mut peer = st.peers.remove(&id)?;
        st.by_caller.remove(&peer.caller_key);
        if notify {
            self.send_control(&mut peer, ctrl::SHUTDOWN, 0, &[]);
        }
        Some(Event::Disconnected { addr: peer.addr, why: why.to_string() })
    }

    fn housekeeping(&self) -> Vec<Event> {
        let mut st = self.state.lock().unwrap();
        let now = Instant::now();
        let idle: Vec<u32> = st.peers.values().filter(|p| now - p.last_heard > PEER_IDLE).map(|p| p.socket_id).collect();
        let mut events: Vec<Event> = idle.into_iter().filter_map(|id| self.drop_peer(&mut st, id, "receiver stopped responding", false)).collect();
        let ids: Vec<u32> = st.peers.keys().copied().collect();
        for id in ids {
            let peer = st.peers.get_mut(&id).unwrap();
            if now - peer.last_sent >= KEEPALIVE {
                self.send_control(peer, ctrl::KEEPALIVE, 0, &[]);
            }
            // Past its play time a receiver can't use a packet any more: stop keeping it.
            let keep = Duration::from_millis((peer.latency_ms as u64 * 2).max(peer.latency_ms as u64 + 1000));
            while let Some((_, _, at)) = peer.sent.front() {
                if now - *at <= keep {
                    break;
                }
                peer.sent.pop_front();
            }
        }
        events.shrink_to_fit();
        events
    }
}
