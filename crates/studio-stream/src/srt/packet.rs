//! SRT packet layout (see the SRT protocol draft, draft-sharabayko-srt).
//!
//! Every packet starts with a 16-byte header. Data packets carry a sequence
//! number, a message number with flags, a timestamp in microseconds since the
//! connection started, and the receiver's socket ID. Control packets carry a
//! type, type-specific info, the timestamp and the socket ID, followed by a
//! control information field (CIF).

pub mod ctrl {
    pub const HANDSHAKE: u16 = 0x0000;
    pub const KEEPALIVE: u16 = 0x0001;
    pub const ACK: u16 = 0x0002;
    pub const NAK: u16 = 0x0003;
    pub const SHUTDOWN: u16 = 0x0005;
    pub const ACKACK: u16 = 0x0006;
    pub const DROPREQ: u16 = 0x0007;
}

pub mod hs_type {
    pub const INDUCTION: u32 = 0x0000_0001;
    pub const CONCLUSION: u32 = 0xffff_ffff;
}

/// Extension field of an HSv5 induction response.
pub const SRT_MAGIC: u16 = 0x4a17;

/// Flags in a conclusion's extension field.
pub mod hs_ext {
    pub const HSREQ: u16 = 0x1;
    pub const KMREQ: u16 = 0x2;
}

pub mod ext {
    pub const HSREQ: u16 = 1;
    pub const HSRSP: u16 = 2;
    pub const KMREQ: u16 = 3;
    pub const KMRSP: u16 = 4;
    pub const SID: u16 = 5;
    pub const CONGESTION: u16 = 6;
    pub const FILTER: u16 = 7;
    pub const GROUP: u16 = 8;
}

pub mod flag {
    pub const TSBPDSND: u32 = 0x01;
    pub const TSBPDRCV: u32 = 0x02;
    pub const CRYPT: u32 = 0x04;
    pub const TLPKTDROP: u32 = 0x08;
    pub const PERIODICNAK: u32 = 0x10;
    pub const REXMITFLG: u32 = 0x20;
    pub const STREAM: u32 = 0x40;
}

/// Rejection reasons; a rejecting handshake carries 1000 + reason as its type.
pub mod reject {
    pub const ROGUE: u32 = 4;
    pub const BACKLOG: u32 = 5;
    pub const VERSION: u32 = 8;
    pub const BADSECRET: u32 = 10;
    pub const UNSECURE: u32 = 11;
    pub const MESSAGEAPI: u32 = 12;
    pub const CONGESTION: u32 = 13;
    pub const FILTER: u32 = 14;
    pub const GROUP: u32 = 15;
    pub const CRYPTO: u32 = 17;
}
pub const REJECT_BASE: u32 = 1000;

pub const SEQ_MASK: u32 = 0x7fff_ffff;
pub const MSG_MASK: u32 = 0x03ff_ffff;

pub fn seq_next(s: u32) -> u32 {
    (s + 1) & SEQ_MASK
}

/// How far `to` is ahead of `from` in sequence space (negative if behind).
pub fn seq_off(from: u32, to: u32) -> i64 {
    let mut d = to as i64 - from as i64;
    if d > 0x3fff_ffff {
        d -= 0x8000_0000;
    } else if d < -0x3fff_ffff {
        d += 0x8000_0000;
    }
    d
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// A data packet: PP = 11 (the whole message), in order = 0, KK = key, R = 0.
pub fn build_data(seq: u32, msg_no: u32, kk: u8, timestamp: u32, dst_id: u32, payload: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(16 + payload.len());
    b.extend_from_slice(&(seq & SEQ_MASK).to_be_bytes());
    let w1 = (3u32 << 30) | (((kk & 3) as u32) << 27) | (msg_no & MSG_MASK);
    b.extend_from_slice(&w1.to_be_bytes());
    b.extend_from_slice(&timestamp.to_be_bytes());
    b.extend_from_slice(&dst_id.to_be_bytes());
    b.extend_from_slice(payload);
    b
}

/// Flag a built data packet as a retransmission.
pub fn mark_retransmit(packet: &mut [u8]) {
    packet[4] |= 0x04; // bit 26 of the second word
}

/// Control packets without a body (keepalive, ACKACK, shutdown) still carry
/// four zero bytes, as libsrt sends them: libsrt 1.5.4 and later drop control
/// packets whose body is empty.
pub fn build_control(kind: u16, info: u32, timestamp: u32, dst_id: u32, cif: &[u8]) -> Vec<u8> {
    let cif: &[u8] = if cif.is_empty() { &[0, 0, 0, 0] } else { cif };
    let mut b = Vec::with_capacity(16 + cif.len());
    b.extend_from_slice(&((0x8000u32 | kind as u32) << 16).to_be_bytes());
    b.extend_from_slice(&info.to_be_bytes());
    b.extend_from_slice(&timestamp.to_be_bytes());
    b.extend_from_slice(&dst_id.to_be_bytes());
    b.extend_from_slice(cif);
    b
}

pub struct Control<'a> {
    pub kind: u16,
    pub info: u32,
    pub dst_id: u32,
    pub cif: &'a [u8],
}

/// Control packets only: receivers don't send media to a sender.
pub fn parse_control(b: &[u8]) -> Option<Control<'_>> {
    if b.len() < 16 || b[0] & 0x80 == 0 {
        return None;
    }
    let w0 = be32(b, 0);
    Some(Control { kind: ((w0 >> 16) & 0x7fff) as u16, info: be32(b, 4), dst_id: be32(b, 12), cif: &b[16..] })
}

#[derive(Clone, Debug, Default)]
pub struct Handshake {
    pub version: u32,
    pub encryption: u16,
    pub extension: u16,
    pub isn: u32,
    pub mtu: u32,
    pub flow_window: u32,
    pub kind: u32,
    pub socket_id: u32,
    pub cookie: u32,
    pub peer_ip: [u8; 16],
    pub extensions: Vec<(u16, Vec<u8>)>,
}

impl Handshake {
    pub fn parse(cif: &[u8]) -> Option<Handshake> {
        if cif.len() < 48 {
            return None;
        }
        let mut hs = Handshake {
            version: be32(cif, 0),
            encryption: u16::from_be_bytes([cif[4], cif[5]]),
            extension: u16::from_be_bytes([cif[6], cif[7]]),
            isn: be32(cif, 8) & SEQ_MASK,
            mtu: be32(cif, 12),
            flow_window: be32(cif, 16),
            kind: be32(cif, 20),
            socket_id: be32(cif, 24),
            cookie: be32(cif, 28),
            peer_ip: cif[32..48].try_into().unwrap(),
            extensions: Vec::new(),
        };
        let mut off = 48;
        while off + 4 <= cif.len() {
            let cmd = u16::from_be_bytes([cif[off], cif[off + 1]]);
            let words = u16::from_be_bytes([cif[off + 2], cif[off + 3]]) as usize;
            let end = off + 4 + words * 4;
            if end > cif.len() {
                break;
            }
            hs.extensions.push((cmd, cif[off + 4..end].to_vec()));
            off = end;
        }
        Some(hs)
    }

    pub fn build(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(48 + self.extensions.iter().map(|e| 4 + e.1.len()).sum::<usize>());
        b.extend_from_slice(&self.version.to_be_bytes());
        b.extend_from_slice(&self.encryption.to_be_bytes());
        b.extend_from_slice(&self.extension.to_be_bytes());
        b.extend_from_slice(&self.isn.to_be_bytes());
        b.extend_from_slice(&self.mtu.to_be_bytes());
        b.extend_from_slice(&self.flow_window.to_be_bytes());
        b.extend_from_slice(&self.kind.to_be_bytes());
        b.extend_from_slice(&self.socket_id.to_be_bytes());
        b.extend_from_slice(&self.cookie.to_be_bytes());
        b.extend_from_slice(&self.peer_ip);
        for (cmd, data) in &self.extensions {
            debug_assert!(data.len() % 4 == 0, "extensions are whole 32-bit words");
            b.extend_from_slice(&cmd.to_be_bytes());
            b.extend_from_slice(&((data.len() / 4) as u16).to_be_bytes());
            b.extend_from_slice(data);
        }
        b
    }

    pub fn ext(&self, cmd: u16) -> Option<&[u8]> {
        self.extensions.iter().find(|e| e.0 == cmd).map(|e| e.1.as_slice())
    }
}

/// HSREQ / HSRSP body: SRT version, SRT flags, then the two TSBPD delays (ms).
pub struct SrtHs {
    pub version: u32,
    pub flags: u32,
    pub rcv_delay: u16,
    pub snd_delay: u16,
}

impl SrtHs {
    pub fn parse(d: &[u8]) -> Option<SrtHs> {
        if d.len() < 12 {
            return None;
        }
        let lat = be32(d, 8);
        Some(SrtHs { version: be32(d, 0), flags: be32(d, 4), rcv_delay: (lat >> 16) as u16, snd_delay: lat as u16 })
    }
    pub fn build(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(12);
        b.extend_from_slice(&self.version.to_be_bytes());
        b.extend_from_slice(&self.flags.to_be_bytes());
        b.extend_from_slice(&(((self.rcv_delay as u32) << 16) | self.snd_delay as u32).to_be_bytes());
        b
    }
}

/// String extensions (stream ID, congestion type) are packed in 32-bit words
/// with the bytes of each word reversed, as libsrt writes them.
pub fn parse_hs_string(d: &[u8]) -> String {
    let mut bytes = d.to_vec();
    for w in bytes.chunks_mut(4) {
        w.reverse();
    }
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The peer address field as libsrt fills it for IPv4.
pub fn peer_ip_field(addr: std::net::IpAddr) -> [u8; 16] {
    let mut b = [0u8; 16];
    let v4 = match addr {
        std::net::IpAddr::V4(a) => Some(a),
        std::net::IpAddr::V6(a) => a.to_ipv4_mapped(),
    };
    if let Some(a) = v4 {
        let o = a.octets();
        b[..4].copy_from_slice(&[o[3], o[2], o[1], o[0]]);
    }
    b
}

/// NAK loss list: single sequence numbers, or ranges whose first word has the top bit set.
pub fn parse_loss_list(cif: &[u8]) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut off = 0;
    while off + 4 <= cif.len() {
        let v = be32(cif, off);
        if v & 0x8000_0000 != 0 {
            if off + 8 > cif.len() {
                break;
            }
            out.push((v & SEQ_MASK, be32(cif, off + 4) & SEQ_MASK));
            off += 8;
        } else {
            out.push((v, v));
            off += 4;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_math_wraps() {
        assert_eq!(seq_next(SEQ_MASK), 0);
        assert_eq!(seq_off(SEQ_MASK - 1, 2), 4);
        assert_eq!(seq_off(5, 2), -3);
    }

    #[test]
    fn packets_and_handshakes_round_trip() {
        let d = build_data(7, 1, 2, 1000, 0xabc, b"ts");
        assert_eq!(&d[..4], &7u32.to_be_bytes());
        assert_eq!(d[4] >> 6, 3, "whole message");
        let mut d2 = d.clone();
        mark_retransmit(&mut d2);
        assert_eq!(u32::from_be_bytes(d2[4..8].try_into().unwrap()) >> 26 & 1, 1);
        let c = build_control(ctrl::KEEPALIVE, 0, 5, 9, &[]);
        assert_eq!(c.len(), 20, "empty bodies are padded to 4 bytes");
        let p = parse_control(&c).unwrap();
        assert_eq!((p.kind, p.dst_id), (ctrl::KEEPALIVE, 9));
        let hs = Handshake {
            version: 5,
            extension: SRT_MAGIC,
            isn: 123,
            mtu: 1500,
            flow_window: 8192,
            kind: hs_type::CONCLUSION,
            socket_id: 42,
            cookie: 7,
            extensions: vec![(ext::HSRSP, SrtHs { version: 0x010503, flags: 0x3f, rcv_delay: 120, snd_delay: 120 }.build())],
            ..Handshake::default()
        };
        let back = Handshake::parse(&hs.build()).unwrap();
        assert_eq!((back.isn, back.kind, back.socket_id, back.cookie), (123, hs_type::CONCLUSION, 42, 7));
        let srt = SrtHs::parse(back.ext(ext::HSRSP).unwrap()).unwrap();
        assert_eq!((srt.rcv_delay, srt.snd_delay), (120, 120));
        assert_eq!(parse_hs_string(&[b'e', b'v', b'i', b'l', 0, 0, 0, 0]), "live");
        assert_eq!(peer_ip_field("192.168.1.20".parse().unwrap())[..4], [20, 1, 168, 192]);
        let mut nak = Vec::new();
        nak.extend_from_slice(&5u32.to_be_bytes());
        nak.extend_from_slice(&(0x8000_0000u32 | 10).to_be_bytes());
        nak.extend_from_slice(&12u32.to_be_bytes());
        assert_eq!(parse_loss_list(&nak), vec![(5, 5), (10, 12)]);
    }
}
