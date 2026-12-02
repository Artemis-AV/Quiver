//! H.264 access units as the encoder hands them over (AVCC: each NAL unit
//! prefixed with its 4-byte length), and the conversions the muxers need.

/// SPS and PPS, from the encoder's format description.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AvcConfig {
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
}

impl AvcConfig {
    /// AVCDecoderConfigurationRecord (the FLV sequence header and MP4 avcC).
    pub fn record(&self) -> Vec<u8> {
        let s = &self.sps;
        let (profile, compat, level) = if s.len() >= 4 { (s[1], s[2], s[3]) } else { (66, 0, 30) };
        let mut out = vec![1, profile, compat, level, 0xff, 0xe1];
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s);
        out.push(1);
        out.extend_from_slice(&(self.pps.len() as u16).to_be_bytes());
        out.extend_from_slice(&self.pps);
        out
    }

    pub fn is_empty(&self) -> bool {
        self.sps.is_empty() || self.pps.is_empty()
    }
}

/// One encoded picture.
#[derive(Clone, Debug)]
pub struct VideoFrame {
    /// NAL units, each prefixed with its length (4 bytes, big-endian).
    pub avcc: Vec<u8>,
    pub keyframe: bool,
    /// Presentation time in microseconds since the stream started.
    pub pts_us: u64,
}

pub fn nal_type(nal: &[u8]) -> u8 {
    nal.first().map(|b| b & 0x1f).unwrap_or(0)
}

/// The NAL units in an AVCC buffer.
pub fn avcc_nalus(avcc: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= avcc.len() {
        let n = u32::from_be_bytes([avcc[i], avcc[i + 1], avcc[i + 2], avcc[i + 3]]) as usize;
        i += 4;
        if i + n > avcc.len() {
            break;
        }
        out.push(&avcc[i..i + n]);
        i += n;
    }
    out
}

/// Split an Annex B stream (00 00 01 / 00 00 00 01 start codes) into NAL units.
pub fn annexb_nalus(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (k, &s) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map(|n| n - 3).unwrap_or(data.len());
        while end > s && data[end - 1] == 0 {
            end -= 1;
        }
        if end > s {
            out.push(&data[s..end]);
        }
    }
    out
}

pub fn to_avcc(nalus: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in nalus {
        out.extend_from_slice(&(n.len() as u32).to_be_bytes());
        out.extend_from_slice(n);
    }
    out
}

/// Annex B for MPEG-TS: an access unit delimiter, SPS and PPS before
/// keyframes, then the picture's NAL units.
pub fn to_annexb(cfg: &AvcConfig, frame: &VideoFrame, out: &mut Vec<u8>) {
    const START: [u8; 4] = [0, 0, 0, 1];
    out.extend_from_slice(&START);
    out.extend_from_slice(&[0x09, 0xf0]);
    let nalus = avcc_nalus(&frame.avcc);
    let has_params = nalus.iter().any(|n| nal_type(n) == 7);
    if frame.keyframe && !has_params && !cfg.is_empty() {
        for p in [&cfg.sps, &cfg.pps] {
            out.extend_from_slice(&START);
            out.extend_from_slice(p);
        }
    }
    for n in nalus {
        if nal_type(n) == 9 {
            continue; // we wrote our own delimiter
        }
        out.extend_from_slice(&START);
        out.extend_from_slice(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avcc_annexb_and_record() {
        let sps = [0x67, 0x64, 0x00, 0x28, 0xac];
        let pps = [0x68, 0xee, 0x3c, 0x80];
        let idr = [0x65, 0x88, 0x84];
        let cfg = AvcConfig { sps: sps.to_vec(), pps: pps.to_vec() };
        let rec = cfg.record();
        assert_eq!(&rec[..6], &[1, 0x64, 0x00, 0x28, 0xff, 0xe1]);
        let frame = VideoFrame { avcc: to_avcc(&[&idr]), keyframe: true, pts_us: 0 };
        assert_eq!(avcc_nalus(&frame.avcc), vec![&idr[..]]);
        let mut ab = Vec::new();
        to_annexb(&cfg, &frame, &mut ab);
        let n = annexb_nalus(&ab);
        assert_eq!(n.iter().map(|x| nal_type(x)).collect::<Vec<_>>(), vec![9, 7, 8, 5]);
    }
}
