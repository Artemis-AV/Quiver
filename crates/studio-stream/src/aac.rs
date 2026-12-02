//! A silent stereo audio track. Many RTMP players and SRT decoders expect
//! audio, and graphics have none, so each stream carries AAC silence.

/// AAC-LC, 48 kHz, stereo.
pub const SAMPLE_RATE: u32 = 48_000;
pub const SAMPLES_PER_FRAME: u64 = 1024;

/// AudioSpecificConfig: AAC-LC (2), 48 kHz (index 3), 2 channels.
pub const ASC: [u8; 2] = [0x11, 0x90];

/// One frame (1024 samples) of digital silence, as an AAC encoder writes it.
pub const SILENT_FRAME: [u8; 6] = [0x21, 0x10, 0x04, 0x60, 0x8c, 0x1c];

/// Duration of frame `n`'s start, in microseconds.
pub fn frame_time_us(n: u64) -> u64 {
    n * SAMPLES_PER_FRAME * 1_000_000 / SAMPLE_RATE as u64
}

/// ADTS header for one raw AAC frame (for MPEG-TS).
pub fn adts(frame_len: usize) -> [u8; 7] {
    let len = frame_len + 7;
    let profile = 1u8; // AAC-LC (object type 2) minus one
    let sr = 3u8; // 48 kHz
    let ch = 2u8;
    [
        0xff,
        0xf1, // MPEG-4, layer 0, no CRC
        (profile << 6) | (sr << 2) | (ch >> 2),
        ((ch & 3) << 6) | ((len >> 11) & 3) as u8,
        ((len >> 3) & 0xff) as u8,
        (((len & 7) << 5) as u8) | 0x1f,
        0xfc,
    ]
}

/// Hands out silent frames to keep the audio clock up with the video.
#[derive(Default)]
pub struct SilentTrack {
    next: u64,
}

impl SilentTrack {
    /// The frame numbers due up to time `until_us`.
    pub fn due(&mut self, until_us: u64) -> std::ops::Range<u64> {
        let start = self.next;
        while frame_time_us(self.next) <= until_us {
            self.next += 1;
        }
        start..self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adts_and_timing() {
        let h = adts(SILENT_FRAME.len());
        assert_eq!(&h[..2], &[0xff, 0xf1]);
        let len = (((h[3] & 3) as usize) << 11) | ((h[4] as usize) << 3) | ((h[5] >> 5) as usize);
        assert_eq!(len, 13);
        assert_eq!(frame_time_us(3), 64_000);
        let mut t = SilentTrack::default();
        assert_eq!(t.due(0), 0..1);
        assert_eq!(t.due(100_000), 1..5);
        assert_eq!(t.due(100_000), 5..5);
    }
}
