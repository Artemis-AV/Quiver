//! MPEG-TS for SRT: H.264 video and the silent AAC track, with PAT and PMT
//! repeated often so a receiver can join at any keyframe.

use crate::aac::{self, SilentTrack};
use crate::h264::{to_annexb, AvcConfig, VideoFrame};

pub const PACKET: usize = 188;
const PID_PAT: u16 = 0;
const PID_PMT: u16 = 0x1000;
const PID_VIDEO: u16 = 0x100;
const PID_AUDIO: u16 = 0x101;
/// Timestamps start a little above zero, so the PCR (which runs behind) stays positive.
const START_90K: u64 = 2 * 90_000;
/// How far the clock reference runs behind presentation (decoder buffer), 90 kHz.
const PCR_LEAD_90K: u64 = 18_000;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
        }
    }
    crc
}

#[derive(Default)]
pub struct TsMuxer {
    cc: [u8; 4],
    frames: u64,
    audio: SilentTrack,
    /// Whether to carry the silent audio track.
    pub with_audio: bool,
}

fn us_to_90k(us: u64) -> u64 {
    START_90K + us * 9 / 100
}

fn write_pts(out: &mut Vec<u8>, pts: u64) {
    let p = pts & 0x1_ffff_ffff;
    out.push(0x21 | (((p >> 30) & 7) as u8) << 1);
    out.extend_from_slice(&((((p >> 15) & 0x7fff) << 1 | 1) as u16).to_be_bytes());
    out.extend_from_slice(&((((p) & 0x7fff) << 1 | 1) as u16).to_be_bytes());
}

impl TsMuxer {
    pub fn new(with_audio: bool) -> TsMuxer {
        TsMuxer { with_audio, ..TsMuxer::default() }
    }

    fn cc(&mut self, pid: u16) -> u8 {
        let i = match pid {
            PID_PAT => 0,
            PID_PMT => 1,
            PID_VIDEO => 2,
            _ => 3,
        };
        let c = self.cc[i];
        self.cc[i] = (c + 1) & 0x0f;
        c
    }

    fn section(&mut self, pid: u16, body: &[u8], out: &mut Vec<u8>) {
        let mut pkt = vec![0x47, 0x40 | (pid >> 8) as u8, pid as u8, 0x10 | self.cc(pid), 0x00];
        pkt.extend_from_slice(body);
        pkt.extend_from_slice(&crc32(body).to_be_bytes());
        pkt.resize(PACKET, 0xff);
        out.extend_from_slice(&pkt);
    }

    fn tables(&mut self, out: &mut Vec<u8>) {
        // PAT: program 1 -> PMT.
        let pat = [0x00, 0xb0, 0x0d, 0x00, 0x01, 0xc1, 0x00, 0x00, 0x00, 0x01, 0xe0 | (PID_PMT >> 8) as u8, PID_PMT as u8];
        self.section(PID_PAT, &pat, out);
        // PMT: H.264 video (with the PCR) and, if on, AAC audio.
        let mut streams = vec![0x1b, 0xe0 | (PID_VIDEO >> 8) as u8, PID_VIDEO as u8, 0xf0, 0x00];
        if self.with_audio {
            streams.extend_from_slice(&[0x0f, 0xe0 | (PID_AUDIO >> 8) as u8, PID_AUDIO as u8, 0xf0, 0x00]);
        }
        let len = 9 + streams.len() + 4;
        let mut pmt = vec![0x02, 0xb0 | (len >> 8) as u8, len as u8, 0x00, 0x01, 0xc1, 0x00, 0x00];
        pmt.extend_from_slice(&[0xe0 | (PID_VIDEO >> 8) as u8, PID_VIDEO as u8, 0xf0, 0x00]);
        pmt.extend_from_slice(&streams);
        self.section(PID_PMT, &pmt, out);
    }

    /// Split a PES packet into TS packets. `pcr` and `random_access` go in the first one.
    fn packetize(&mut self, pid: u16, pes: &[u8], pcr: Option<u64>, random_access: bool, out: &mut Vec<u8>) {
        let total = |af: &Option<Vec<u8>>| af.as_ref().map(|v| 1 + v.len()).unwrap_or(0);
        let mut off = 0;
        let mut first = true;
        while off < pes.len() {
            // The adaptation field, without its length byte.
            let mut af: Option<Vec<u8>> = None;
            if first && (pcr.is_some() || random_access) {
                let mut v = vec![if random_access { 0x40 } else { 0x00 }];
                if let Some(p) = pcr {
                    v[0] |= 0x10;
                    let base = p & 0x1_ffff_ffff;
                    v.extend_from_slice(&[(base >> 25) as u8, (base >> 17) as u8, (base >> 9) as u8, (base >> 1) as u8, (((base & 1) << 7) as u8) | 0x7e, 0x00]);
                }
                af = Some(v);
            }
            let remaining = pes.len() - off;
            if remaining < PACKET - 4 - total(&af) {
                // Stuff the adaptation field so the payload ends the packet exactly.
                let size = PACKET - 4 - remaining;
                let v = af.get_or_insert_with(Vec::new);
                if v.is_empty() && size >= 2 {
                    v.push(0x00);
                }
                v.resize(size - 1, 0xff);
            }
            let take = (PACKET - 4 - total(&af)).min(remaining);
            let afc = if af.is_some() { 0x30 } else { 0x10 };
            let start = if first { 0x40 } else { 0x00 };
            out.extend_from_slice(&[0x47, start | (pid >> 8) as u8, pid as u8, afc | self.cc(pid)]);
            if let Some(v) = &af {
                out.push(v.len() as u8);
                out.extend_from_slice(v);
            }
            out.extend_from_slice(&pes[off..off + take]);
            off += take;
            first = false;
        }
    }

    /// Mux one video frame (and any audio due by its time) into TS packets.
    pub fn write(&mut self, cfg: &AvcConfig, frame: &VideoFrame, out: &mut Vec<u8>) {
        if frame.keyframe || self.frames % 10 == 0 {
            self.tables(out);
        }
        self.frames += 1;
        let pts = us_to_90k(frame.pts_us);
        if self.with_audio {
            let due = self.audio.due(frame.pts_us);
            if !due.is_empty() {
                let mut payload = Vec::new();
                for _ in due.clone() {
                    payload.extend_from_slice(&aac::adts(aac::SILENT_FRAME.len()));
                    payload.extend_from_slice(&aac::SILENT_FRAME);
                }
                let mut pes = vec![0x00, 0x00, 0x01, 0xc0];
                pes.extend_from_slice(&((payload.len() + 8) as u16).to_be_bytes());
                pes.extend_from_slice(&[0x80, 0x80, 0x05]);
                write_pts(&mut pes, us_to_90k(aac::frame_time_us(due.start)));
                pes.extend_from_slice(&payload);
                self.packetize(PID_AUDIO, &pes, None, false, out);
            }
        }
        let mut pes = vec![0x00, 0x00, 0x01, 0xe0, 0x00, 0x00, 0x80, 0x80, 0x05];
        write_pts(&mut pes, pts);
        to_annexb(cfg, frame, &mut pes);
        let pcr = pts.saturating_sub(PCR_LEAD_90K);
        self.packetize(PID_VIDEO, &pes, Some(pcr), frame.keyframe, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::h264::to_avcc;

    #[test]
    fn crc_matches_the_mpeg2_check_value() {
        assert_eq!(crc32(b"123456789"), 0x0376_e6e7);
    }

    #[test]
    fn packets_are_whole_and_continuity_counts_up() {
        let mut m = TsMuxer::new(true);
        let cfg = AvcConfig { sps: vec![0x67, 0x42, 0, 30], pps: vec![0x68, 0xce] };
        let mut out = Vec::new();
        for i in 0..40u64 {
            let body = vec![0xab; (i as usize * 97) % 3000 + 1];
            let mut nal = vec![if i % 30 == 0 { 0x65 } else { 0x41 }];
            nal.extend_from_slice(&body);
            let f = VideoFrame { avcc: to_avcc(&[&nal]), keyframe: i % 30 == 0, pts_us: i * 33_366 };
            m.write(&cfg, &f, &mut out);
        }
        assert_eq!(out.len() % PACKET, 0);
        let mut last: std::collections::HashMap<u16, u8> = Default::default();
        for p in out.chunks(PACKET) {
            assert_eq!(p[0], 0x47);
            let pid = ((p[1] as u16 & 0x1f) << 8) | p[2] as u16;
            let has_payload = p[3] & 0x10 != 0;
            let cc = p[3] & 0x0f;
            if has_payload {
                if let Some(prev) = last.insert(pid, cc) {
                    assert_eq!(cc, (prev + 1) & 0x0f, "pid {pid:#x}");
                }
            }
            if p[3] & 0x20 != 0 {
                assert!((p[4] as usize) < PACKET - 4, "adaptation field fits");
            }
        }
        assert!(last.contains_key(&PID_AUDIO));
    }
}
