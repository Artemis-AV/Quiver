//! Team colors and the shades derived from them (like CSS color-mix in sRGB).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0, 0, 0);
    pub const WHITE: Rgb = Rgb(255, 255, 255);

    pub fn hex(s: &str) -> Option<Rgb> {
        let h = s.strip_prefix('#')?;
        if h.len() != 6 {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }

    /// `p` of this color, the rest of `other`.
    pub fn mix(self, other: Rgb, p: f32) -> Rgb {
        let m = |a: u8, b: u8| (a as f32 * p + b as f32 * (1.0 - p)).round().clamp(0.0, 255.0) as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }

    pub fn color(self, alpha: f32) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.0, self.1, self.2, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    /// White text on dark team colors, near-black on light ones.
    pub fn ink(self) -> Rgb {
        let lin = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let l = 0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2);
        if l > 0.45 {
            Rgb(0x11, 0x11, 0x11)
        } else {
            Rgb::WHITE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_and_ink() {
        let c = Rgb::hex("#9038a6").unwrap();
        assert_eq!(c, Rgb(0x90, 0x38, 0xa6));
        assert_eq!(c.mix(Rgb::BLACK, 0.5), Rgb(72, 28, 83));
        assert_eq!(Rgb::hex("#ffff00").unwrap().ink(), Rgb(0x11, 0x11, 0x11));
        assert_eq!(c.ink(), Rgb::WHITE);
        assert!(Rgb::hex("red").is_none());
    }
}
