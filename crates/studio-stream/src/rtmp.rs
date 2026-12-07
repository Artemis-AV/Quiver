//! A play-only RTMP server: players (OBS media sources, vMix, VLC, ffmpeg,
//! hardware decoders) pull rtmp://<this Mac>:<port>/live/<stream key>.
//!
//! Each feed with RTMP on is a stream key. New players start at the last
//! keyframe (the GOP is cached), and a player that falls behind skips ahead
//! to the next keyframe instead of building up delay.

use crate::aac::SilentTrack;
use crate::amf0::{self, obj, Value};
use crate::flv;
use crate::h264::{AvcConfig, VideoFrame};
use hmac::{Hmac, Mac};
use std::collections::HashMap;
use std::io::{self, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const CSID_PROTOCOL: u32 = 2;
const CSID_COMMAND: u32 = 3;
const CSID_DATA: u32 = 4;
const CSID_AUDIO: u32 = 5;
const CSID_VIDEO: u32 = 6;

const MSG_SET_CHUNK_SIZE: u8 = 1;
const MSG_ABORT: u8 = 2;
const MSG_ACK: u8 = 3;
const MSG_USER_CONTROL: u8 = 4;
const MSG_WINDOW_ACK: u8 = 5;
const MSG_PEER_BW: u8 = 6;
const MSG_COMMAND_AMF3: u8 = 17;
const MSG_DATA_AMF0: u8 = 18;
const MSG_COMMAND_AMF0: u8 = 20;

const OUT_CHUNK_SIZE: usize = 4096;
const WINDOW_SIZE: u32 = 5_000_000;
/// Messages queued per player before it's considered behind.
const PLAYER_QUEUE: usize = 600;
const MAX_GOP_BYTES: usize = 64 * 1024 * 1024;

// ---- handshake ----------------------------------------------------------------------

const SIG: usize = 1536;
const DIGEST: usize = 32;
const FMS_KEY: &[u8] = b"Genuine Adobe Flash Media Server 001";
const FP_KEY: &[u8] = b"Genuine Adobe Flash Player 001";
const KEY_TAIL: [u8; 32] = [
    0xf0, 0xee, 0xc2, 0x4a, 0x80, 0x68, 0xbe, 0xe8, 0x2e, 0x00, 0xd0, 0xd1, 0x02, 0x9e, 0x7e, 0x57, 0x6e, 0xec, 0x5d, 0x2d,
    0x29, 0x80, 0x6f, 0xab, 0x93, 0xb8, 0xe6, 0x36, 0xcf, 0xeb, 0x31, 0xae,
];

fn hmac256(data: &[&[u8]], key: &[u8]) -> [u8; 32] {
    let mut m = <Hmac<sha2::Sha256>>::new_from_slice(key).expect("hmac key");
    for d in data {
        m.update(d);
    }
    m.finalize().into_bytes().into()
}

fn offset0(sig: &[u8]) -> usize {
    (sig[8] as usize + sig[9] as usize + sig[10] as usize + sig[11] as usize) % 728 + 12
}
fn offset1(sig: &[u8]) -> usize {
    (sig[772] as usize + sig[773] as usize + sig[774] as usize + sig[775] as usize) % 728 + 776
}

fn digest_of(sig: &[u8], off: usize, key: &[u8]) -> [u8; 32] {
    hmac256(&[&sig[..off], &sig[off + DIGEST..]], key)
}

fn random_fill(b: &mut [u8]) {
    getrandom::fill(b).expect("random numbers");
}

/// S0 + S1 + S2 for a client's C1, in the digest form Flash-era clients
/// (ffmpeg, OBS, librtmp) verify, or the plain form for plain clients.
fn handshake_response(c1: &[u8]) -> Vec<u8> {
    let mut out = vec![3u8];
    let client_version = u32::from_be_bytes([c1[4], c1[5], c1[6], c1[7]]);
    let scheme = if client_version == 0 {
        None
    } else {
        [(1, offset1 as fn(&[u8]) -> usize), (0, offset0)].into_iter().find(|(_, f)| {
            let off = f(c1);
            digest_of(c1, off, FP_KEY) == c1[off..off + DIGEST]
        })
    };
    let Some((_, f)) = scheme else {
        let mut s1 = vec![0u8; SIG];
        random_fill(&mut s1[8..]);
        out.extend_from_slice(&s1);
        out.extend_from_slice(c1);
        return out;
    };
    let mut s1 = vec![0u8; SIG];
    random_fill(&mut s1[8..]);
    s1[4..8].copy_from_slice(&[4, 5, 0, 1]);
    let off = f(&s1);
    let d = digest_of(&s1, off, FMS_KEY);
    s1[off..off + DIGEST].copy_from_slice(&d);
    let c_off = f(c1);
    let mut full = FMS_KEY.to_vec();
    full.extend_from_slice(&KEY_TAIL);
    let key = hmac256(&[&c1[c_off..c_off + DIGEST]], &full);
    let mut s2 = vec![0u8; SIG];
    random_fill(&mut s2[..SIG - DIGEST]);
    let sig = hmac256(&[&s2[..SIG - DIGEST]], &key);
    s2[SIG - DIGEST..].copy_from_slice(&sig);
    out.extend_from_slice(&s1);
    out.extend_from_slice(&s2);
    out
}

// ---- streams --------------------------------------------------------------------------

#[derive(Clone)]
struct Tag {
    kind: u8,
    ts: u32,
    data: Arc<Vec<u8>>,
    key: bool,
}

enum Out {
    Msg { csid: u32, kind: u8, stream_id: u32, ts: u32, payload: Arc<Vec<u8>> },
    ChunkSize(usize),
}

struct Player {
    id: usize,
    tx: SyncSender<Out>,
    stream_id: u32,
    need_key: AtomicBool,
}

impl Player {
    fn send_tag(&self, t: &Tag) {
        let csid = if t.kind == flv::VIDEO { CSID_VIDEO } else if t.kind == flv::AUDIO { CSID_AUDIO } else { CSID_DATA };
        let msg = Out::Msg { csid, kind: t.kind, stream_id: self.stream_id, ts: t.ts, payload: t.data.clone() };
        if let Err(TrySendError::Full(_)) = self.tx.try_send(msg) {
            self.need_key.store(true, Ordering::SeqCst); // behind: skip ahead
        }
    }

    fn send_media(&self, t: &Tag) {
        if self.need_key.load(Ordering::SeqCst) {
            if !(t.kind == flv::VIDEO && t.key) {
                return;
            }
            self.need_key.store(false, Ordering::SeqCst);
        }
        self.send_tag(t);
    }
}

struct Stream {
    meta: Option<Tag>,
    avc_header: Option<Tag>,
    aac_header: Option<Tag>,
    cfg: AvcConfig,
    gop: Vec<Tag>,
    gop_bytes: usize,
    audio: SilentTrack,
    players: Vec<Arc<Player>>,
    bytes: u64,
    kbps: u32,
}

impl Stream {
    fn new(width: u32, height: u32, fps: f64) -> Stream {
        Stream {
            meta: Some(Tag { kind: flv::DATA, ts: 0, data: Arc::new(flv::metadata(width, height, fps)), key: false }),
            avc_header: None,
            aac_header: Some(Tag { kind: flv::AUDIO, ts: 0, data: Arc::new(flv::aac_header()), key: false }),
            cfg: AvcConfig::default(),
            gop: Vec::new(),
            gop_bytes: 0,
            audio: SilentTrack::default(),
            players: Vec::new(),
            bytes: 0,
            kbps: 0,
        }
    }

    fn startup(&self, p: &Player) {
        for t in [&self.meta, &self.avc_header, &self.aac_header].into_iter().flatten() {
            p.send_tag(t);
        }
        if self.gop.first().map(|t| t.key).unwrap_or(false) {
            p.need_key.store(false, Ordering::SeqCst);
            for t in &self.gop {
                p.send_tag(t);
            }
        } else {
            p.need_key.store(true, Ordering::SeqCst);
        }
    }

    fn push(&mut self, t: Tag) {
        self.bytes += t.data.len() as u64;
        if t.kind == flv::VIDEO && t.key {
            self.gop.clear();
            self.gop_bytes = 0;
        }
        if !self.gop.is_empty() || (t.kind == flv::VIDEO && t.key) {
            self.gop_bytes += t.data.len();
            self.gop.push(t.clone());
        }
        if self.gop_bytes > MAX_GOP_BYTES {
            self.gop.clear();
            self.gop_bytes = 0;
        }
        for p in &self.players {
            p.send_media(&t);
        }
    }
}

struct Shared {
    port: u16,
    streams: Mutex<HashMap<String, Stream>>,
    stop: AtomicBool,
    conns: Mutex<Vec<TcpStream>>,
    next_id: AtomicUsize,
}

pub struct RtmpServer {
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
}

pub fn norm_key(k: &str) -> String {
    k.trim().trim_matches('/').split('?').next().unwrap_or("").to_ascii_lowercase()
}

impl RtmpServer {
    /// Listen on a TCP port (0 picks a free one).
    pub fn bind(port: u16) -> io::Result<RtmpServer> {
        let listener = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            port,
            streams: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
            conns: Mutex::new(Vec::new()),
            next_id: AtomicUsize::new(1),
        });
        let sh = shared.clone();
        let accept = std::thread::Builder::new().name(format!("rtmp-{port}")).spawn(move || {
            let mut last_stats = std::time::Instant::now();
            while !sh.stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((sock, addr)) => {
                        let _ = sock.set_nonblocking(false);
                        if let Ok(c) = sock.try_clone() {
                            sh.conns.lock().unwrap().push(c);
                        }
                        let sh2 = sh.clone();
                        let _ = std::thread::Builder::new().name(format!("rtmp-conn-{addr}")).spawn(move || {
                            let played = AtomicBool::new(false);
                            let result = connection(sh2, sock, &played);
                            let why = match &result {
                                Ok(()) => "done".to_string(),
                                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => "it disconnected".to_string(),
                                Err(e) => e.to_string(),
                            };
                            if played.load(Ordering::SeqCst) {
                                log::info!("rtmp {addr}: stopped watching ({why})");
                            } else {
                                log::debug!("rtmp {addr}: {why}");
                            }
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(25)),
                }
                if last_stats.elapsed() >= Duration::from_secs(1) {
                    last_stats = std::time::Instant::now();
                    for s in sh.streams.lock().unwrap().values_mut() {
                        s.kbps = (s.bytes * 8 / 1000) as u32;
                        s.bytes = 0;
                    }
                }
            }
        })?;
        Ok(RtmpServer { shared, accept: Some(accept) })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// Make a stream key available (players can connect before it's live).
    pub fn register(&self, key: &str, width: u32, height: u32, fps: f64) {
        let k = norm_key(key);
        if k.is_empty() {
            return;
        }
        let mut streams = self.shared.streams.lock().unwrap();
        let s = streams.entry(k).or_insert_with(|| Stream::new(width, height, fps));
        s.meta = Some(Tag { kind: flv::DATA, ts: 0, data: Arc::new(flv::metadata(width, height, fps)), key: false });
    }

    /// Take a stream key away; its players are disconnected.
    pub fn unregister(&self, key: &str) {
        if let Some(s) = self.shared.streams.lock().unwrap().remove(&norm_key(key)) {
            drop(s.players); // their writer threads end when the queue closes
        }
    }

    pub fn players(&self, key: &str) -> usize {
        self.shared.streams.lock().unwrap().get(&norm_key(key)).map(|s| s.players.len()).unwrap_or(0)
    }

    pub fn kbps(&self, key: &str) -> u32 {
        self.shared.streams.lock().unwrap().get(&norm_key(key)).map(|s| s.kbps).unwrap_or(0)
    }

    /// Send one encoded frame (and the silent audio due by its time) to the stream's players.
    pub fn push(&self, key: &str, cfg: &AvcConfig, frame: &VideoFrame) {
        let mut streams = self.shared.streams.lock().unwrap();
        let Some(s) = streams.get_mut(&norm_key(key)) else { return };
        let ts = (frame.pts_us / 1000) as u32;
        if !cfg.is_empty() && *cfg != s.cfg {
            s.cfg = cfg.clone();
            let t = Tag { kind: flv::VIDEO, ts, data: Arc::new(flv::avc_header(cfg)), key: false };
            for p in &s.players {
                p.send_tag(&t);
            }
            s.avc_header = Some(t);
        }
        for n in s.audio.due(frame.pts_us) {
            let ats = (crate::aac::frame_time_us(n) / 1000) as u32;
            s.push(Tag { kind: flv::AUDIO, ts: ats, data: Arc::new(flv::aac_silence()), key: false });
        }
        s.push(Tag { kind: flv::VIDEO, ts, data: Arc::new(flv::avc_frame(frame)), key: frame.keyframe });
    }

    pub fn close(&mut self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        self.shared.streams.lock().unwrap().clear();
        for c in self.shared.conns.lock().unwrap().drain(..) {
            let _ = c.shutdown(Shutdown::Both);
        }
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}

impl Drop for RtmpServer {
    fn drop(&mut self) {
        self.close();
    }
}

// ---- connections ----------------------------------------------------------------------

fn basic_header(fmt: u8, csid: u32, out: &mut Vec<u8>) {
    if csid < 64 {
        out.push((fmt << 6) | csid as u8);
    } else if csid < 320 {
        out.extend_from_slice(&[fmt << 6, (csid - 64) as u8]);
    } else {
        out.extend_from_slice(&[(fmt << 6) | 1, ((csid - 64) & 0xff) as u8, ((csid - 64) >> 8) as u8]);
    }
}

/// One RTMP message, chunked.
fn chunk(csid: u32, kind: u8, stream_id: u32, ts: u32, payload: &[u8], size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 16 + payload.len() / size * 5);
    basic_header(0, csid, &mut out);
    let extended = ts >= 0xff_ffff;
    let t = if extended { 0xff_ffff } else { ts };
    out.extend_from_slice(&t.to_be_bytes()[1..]);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes()[1..]);
    out.push(kind);
    out.extend_from_slice(&stream_id.to_le_bytes());
    if extended {
        out.extend_from_slice(&ts.to_be_bytes());
    }
    for (i, part) in payload.chunks(size).enumerate() {
        if i > 0 {
            basic_header(3, csid, &mut out);
            if extended {
                out.extend_from_slice(&ts.to_be_bytes());
            }
        }
        out.extend_from_slice(part);
    }
    if payload.is_empty() {
        // a zero-length message is just the header
    }
    out
}

fn writer(mut sock: TcpStream, rx: Receiver<Out>) {
    let mut size = 128;
    while let Ok(m) = rx.recv() {
        let bytes = match m {
            Out::ChunkSize(n) => {
                let b = chunk(CSID_PROTOCOL, MSG_SET_CHUNK_SIZE, 0, 0, &(n as u32).to_be_bytes(), size);
                size = n;
                b
            }
            Out::Msg { csid, kind, stream_id, ts, payload } => chunk(csid, kind, stream_id, ts, &payload, size),
        };
        if sock.write_all(&bytes).is_err() {
            break;
        }
    }
    let _ = sock.shutdown(Shutdown::Both);
}

struct ChunkStream {
    length: usize,
    kind: u8,
    stream_id: u32,
    extended: bool,
    buf: Vec<u8>,
}

struct Conn {
    shared: Arc<Shared>,
    tx: SyncSender<Out>,
    in_chunk: usize,
    next_stream_id: u32,
    player: Option<(String, Arc<Player>)>,
    id: usize,
    peer: String,
}

impl Conn {
    fn send(&self, csid: u32, kind: u8, stream_id: u32, payload: Vec<u8>) {
        let _ = self.tx.send(Out::Msg { csid, kind, stream_id, ts: 0, payload: Arc::new(payload) });
    }

    fn command(&self, stream_id: u32, values: &[Value]) {
        self.send(CSID_COMMAND, MSG_COMMAND_AMF0, stream_id, amf0::encode(values));
    }

    fn status(&self, stream_id: u32, level: &str, code: &str, description: &str) {
        let info = obj(&[
            ("level", Value::String(level.into())),
            ("code", Value::String(code.into())),
            ("description", Value::String(description.into())),
        ]);
        self.command(stream_id, &[Value::String("onStatus".into()), Value::Number(0.0), Value::Null, info]);
    }

    fn stop(&mut self) {
        if let Some((key, p)) = self.player.take() {
            if let Some(s) = self.shared.streams.lock().unwrap().get_mut(&key) {
                s.players.retain(|x| x.id != p.id);
            }
        }
    }

    fn on_command(&mut self, values: Vec<Value>, msg_stream: u32) -> io::Result<()> {
        let name = values.first().and_then(Value::str).unwrap_or("").to_string();
        let tid = values.get(1).and_then(Value::num).unwrap_or(0.0);
        match name.as_str() {
            "connect" => {
                let enc = values.get(2).and_then(|o| o.get("objectEncoding")).and_then(Value::num).unwrap_or(0.0);
                self.send(CSID_PROTOCOL, MSG_WINDOW_ACK, 0, WINDOW_SIZE.to_be_bytes().to_vec());
                let mut bw = WINDOW_SIZE.to_be_bytes().to_vec();
                bw.push(2);
                self.send(CSID_PROTOCOL, MSG_PEER_BW, 0, bw);
                let _ = self.tx.send(Out::ChunkSize(OUT_CHUNK_SIZE));
                self.command(
                    0,
                    &[
                        Value::String("_result".into()),
                        Value::Number(tid),
                        obj(&[("fmsVer", Value::String("FMS/3,0,1,123".into())), ("capabilities", Value::Number(31.0))]),
                        obj(&[
                            ("level", Value::String("status".into())),
                            ("code", Value::String("NetConnection.Connect.Success".into())),
                            ("description", Value::String("Connection succeeded.".into())),
                            ("objectEncoding", Value::Number(enc)),
                        ]),
                    ],
                );
            }
            "createStream" => {
                let id = self.next_stream_id;
                self.next_stream_id += 1;
                self.command(0, &[Value::String("_result".into()), Value::Number(tid), Value::Null, Value::Number(id as f64)]);
            }
            "play" => {
                let raw = values.get(3).and_then(Value::str).unwrap_or("").to_string();
                let sid = if msg_stream == 0 { 1 } else { msg_stream };
                self.play(&raw, sid);
            }
            "deleteStream" | "closeStream" => self.stop(),
            "publish" => {
                self.status(msg_stream.max(1), "error", "NetStream.Publish.BadName", "This server only plays streams; it does not accept publishing.");
                std::thread::sleep(Duration::from_millis(200));
                return Err(io::Error::other("publishing isn't supported"));
            }
            "getStreamLength" | "releaseStream" | "FCPublish" => {
                if tid != 0.0 {
                    self.command(0, &[Value::String("_result".into()), Value::Number(tid), Value::Null, Value::Number(0.0)]);
                }
            }
            _ => {} // FCSubscribe, _checkbw, pause, receiveAudio/Video...
        }
        Ok(())
    }

    fn play(&mut self, raw: &str, sid: u32) {
        let full = norm_key(raw);
        let key = full.rsplit('/').next().unwrap_or("").to_string();
        self.stop();
        let mut streams = self.shared.streams.lock().unwrap();
        let Some(stream) = streams.get_mut(&key) else {
            drop(streams);
            self.status(sid, "error", "NetStream.Play.StreamNotFound", &format!("No feed uses the stream key \"{full}\"."));
            return;
        };
        let mut begin = vec![0u8, 0];
        begin.extend_from_slice(&sid.to_be_bytes());
        let _ = self.tx.send(Out::Msg { csid: CSID_PROTOCOL, kind: MSG_USER_CONTROL, stream_id: 0, ts: 0, payload: Arc::new(begin) });
        let p = Arc::new(Player { id: self.id, tx: self.tx.clone(), stream_id: sid, need_key: AtomicBool::new(true) });
        // Status messages go through the same queue, before any media.
        for (code, d) in [("NetStream.Play.Reset", "Playing and resetting."), ("NetStream.Play.Start", "Started playing.")] {
            let info = obj(&[("level", Value::String("status".into())), ("code", Value::String(code.into())), ("description", Value::String(d.into()))]);
            let _ = self.tx.send(Out::Msg {
                csid: CSID_COMMAND,
                kind: MSG_COMMAND_AMF0,
                stream_id: sid,
                ts: 0,
                payload: Arc::new(amf0::encode(&[Value::String("onStatus".into()), Value::Number(0.0), Value::Null, info])),
            });
        }
        let access = amf0::encode(&[Value::String("|RtmpSampleAccess".into()), Value::Bool(true), Value::Bool(true)]);
        let _ = self.tx.send(Out::Msg { csid: CSID_DATA, kind: MSG_DATA_AMF0, stream_id: sid, ts: 0, payload: Arc::new(access) });
        stream.startup(&p);
        stream.players.push(p.clone());
        drop(streams);
        log::info!("rtmp {}: watching {key}", self.peer);
        self.player = Some((key, p));
    }
}

fn read_exact(r: &mut impl Read, n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn connection(shared: Arc<Shared>, sock: TcpStream, played: &AtomicBool) -> io::Result<()> {
    sock.set_nodelay(true)?;
    let mut w = sock.try_clone()?;
    // The handshake gets 15 seconds; after it, a player can stay quiet for as
    // long as it watches. The timeout is set and cleared on the socket that
    // reads: on Windows a clone keeps its own, so clearing it on another
    // handle left players cut off after 15 quiet seconds.
    let reader = sock.try_clone()?;
    reader.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut r = BufReader::with_capacity(64 * 1024, reader);
    // Handshake: C0 C1 -> S0 S1 S2, then C2.
    let c0c1 = read_exact(&mut r, 1 + SIG)?;
    if c0c1[0] != 3 && c0c1[0] != 6 {
        return Err(io::Error::other(format!("unsupported RTMP version {}", c0c1[0])));
    }
    w.write_all(&handshake_response(&c0c1[1..]))?;
    read_exact(&mut r, SIG)?;
    r.get_ref().set_read_timeout(None)?;

    let (tx, rx) = sync_channel::<Out>(PLAYER_QUEUE);
    let writer_thread = std::thread::spawn(move || writer(w, rx));
    let id = shared.next_id.fetch_add(1, Ordering::SeqCst);
    let peer = sock.peer_addr().map(|a| a.to_string()).unwrap_or_default();
    let mut conn = Conn { shared: shared.clone(), tx, in_chunk: 128, next_stream_id: 1, player: None, id, peer };
    let result = read_loop(&mut conn, &mut r, played);
    conn.stop();
    drop(conn);
    let _ = sock.shutdown(Shutdown::Both);
    let _ = writer_thread.join();
    result
}

fn read_loop(conn: &mut Conn, r: &mut impl Read, played: &AtomicBool) -> io::Result<()> {
    let mut streams: HashMap<u32, ChunkStream> = HashMap::new();
    let mut bytes_in: u64 = 0;
    let mut last_ack: u64 = 0;
    let mut ack_window: u64 = 0;
    loop {
        let mut b = [0u8; 1];
        r.read_exact(&mut b)?;
        let fmt = b[0] >> 6;
        let mut csid = (b[0] & 0x3f) as u32;
        let mut used = 1usize;
        if csid == 0 {
            csid = read_exact(r, 1)?[0] as u32 + 64;
            used += 1;
        } else if csid == 1 {
            let x = read_exact(r, 2)?;
            csid = x[0] as u32 + x[1] as u32 * 256 + 64;
            used += 2;
        }
        let header_len = [11, 7, 3, 0][fmt as usize];
        let h = read_exact(r, header_len)?;
        used += header_len;
        let cs = streams.entry(csid).or_insert(ChunkStream { length: 0, kind: 0, stream_id: 0, extended: false, buf: Vec::new() });
        let mut ts_field = 0u32;
        if fmt <= 2 {
            ts_field = u32::from_be_bytes([0, h[0], h[1], h[2]]);
        }
        if fmt <= 1 {
            cs.length = u32::from_be_bytes([0, h[3], h[4], h[5]]) as usize;
            cs.kind = h[6];
        }
        if fmt == 0 {
            cs.stream_id = u32::from_le_bytes([h[7], h[8], h[9], h[10]]);
        }
        if fmt <= 2 {
            cs.extended = ts_field == 0xff_ffff;
        }
        if cs.extended {
            read_exact(r, 4)?;
            used += 4;
        }
        if cs.length > 16 * 1024 * 1024 {
            return Err(io::Error::other("message too large"));
        }
        let take = (cs.length - cs.buf.len()).min(conn.in_chunk);
        let part = read_exact(r, take)?;
        used += take;
        cs.buf.extend_from_slice(&part);
        bytes_in += used as u64;
        if ack_window > 0 && bytes_in - last_ack >= ack_window {
            last_ack = bytes_in;
            conn.send(CSID_PROTOCOL, MSG_ACK, 0, (bytes_in as u32).to_be_bytes().to_vec());
        }
        if cs.buf.len() < cs.length {
            continue;
        }
        let payload = std::mem::take(&mut cs.buf);
        let (kind, stream_id) = (cs.kind, cs.stream_id);
        match kind {
            MSG_SET_CHUNK_SIZE if payload.len() >= 4 => {
                conn.in_chunk = (u32::from_be_bytes(payload[..4].try_into().unwrap()) & 0x7fff_ffff).max(1) as usize;
            }
            MSG_ABORT if payload.len() >= 4 => {
                let id = u32::from_be_bytes(payload[..4].try_into().unwrap());
                if let Some(s) = streams.get_mut(&id) {
                    s.buf.clear();
                }
            }
            MSG_WINDOW_ACK if payload.len() >= 4 => ack_window = u32::from_be_bytes(payload[..4].try_into().unwrap()) as u64,
            MSG_USER_CONTROL if payload.len() >= 6 && payload[1] == 6 => {
                // Ping request -> ping response.
                let mut p = vec![0, 7];
                p.extend_from_slice(&payload[2..6]);
                conn.send(CSID_PROTOCOL, MSG_USER_CONTROL, 0, p);
            }
            MSG_COMMAND_AMF0 | MSG_COMMAND_AMF3 => {
                let body = if kind == MSG_COMMAND_AMF3 && !payload.is_empty() { &payload[1..] } else { &payload[..] };
                if let Ok(values) = amf0::decode(body) {
                    conn.on_command(values, stream_id)?;
                    if conn.player.is_some() {
                        played.store(true, Ordering::SeqCst);
                    }
                }
            }
            _ => {} // acks, bandwidth, data: nothing to do for a play-only server
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunking_and_keys() {
        let payload = vec![7u8; 300];
        let c = chunk(6, 9, 1, 40, &payload, 128);
        // 12-byte first header, then 2 one-byte continuation headers.
        assert_eq!(c.len(), 12 + 300 + 2);
        assert_eq!(c[0], 6);
        assert_eq!(c[12 + 128], 0xc6);
        assert_eq!(norm_key("/Live/Scorebug?x=1"), "live/scorebug");
    }

    #[test]
    fn plain_handshake_echoes_c1() {
        let c1 = vec![0u8; SIG];
        let r = handshake_response(&c1);
        assert_eq!(r.len(), 1 + 2 * SIG);
        assert_eq!(&r[1 + SIG..], &c1[..]);
    }
}
