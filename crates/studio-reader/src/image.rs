//! Grayscale crops of video frames, and the small image operations the
//! reader needs.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Bgra,
    Rgba,
}

/// A borrowed video frame.
pub struct Frame<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub format: PixelFormat,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Gray {
    pub fn new(w: usize, h: usize) -> Gray {
        Gray { w, h, px: vec![0; w * h] }
    }

    pub fn get(&self, x: usize, y: usize) -> u8 {
        self.px[y * self.w + x]
    }
}

/// Crop a region (fractions of the frame) as brightness, resampled so it's
/// `target_h` pixels tall. Brightness is the strongest of R, G and B, so red
/// and amber LEDs read as bright as white ones.
pub fn crop(frame: &Frame, x: f32, y: f32, w: f32, h: f32, target_h: usize) -> Option<Gray> {
    let fw = frame.width as f32;
    let fh = frame.height as f32;
    let (x0, y0) = ((x * fw).max(0.0), (y * fh).max(0.0));
    let (x1, y1) = (((x + w) * fw).min(fw), ((y + h) * fh).min(fh));
    if x1 - x0 < 2.0 || y1 - y0 < 2.0 {
        return None;
    }
    let scale = (y1 - y0) / target_h as f32;
    let out_w = (((x1 - x0) / scale).round() as usize).clamp(2, 4096);
    let mut g = Gray::new(out_w, target_h);
    let bright = |px: usize, py: usize| -> u8 {
        let i = py * frame.stride + px * 4;
        let d = &frame.data[i..i + 4];
        d[0].max(d[1]).max(d[2])
    };
    // Box-filter each output pixel over its source area (averages bulb dots and noise).
    for oy in 0..target_h {
        let sy0 = y0 + oy as f32 * scale;
        let sy1 = sy0 + scale;
        for ox in 0..out_w {
            let sx0 = x0 + ox as f32 * scale;
            let sx1 = sx0 + scale;
            let (mut sum, mut n) = (0u32, 0u32);
            let ys = (sy0.floor() as usize).min(frame.height - 1)..=(((sy1.ceil() as usize).max(1)) - 1).min(frame.height - 1);
            for py in ys {
                let xs = (sx0.floor() as usize).min(frame.width - 1)..=(((sx1.ceil() as usize).max(1)) - 1).min(frame.width - 1);
                for px in xs {
                    sum += bright(px, py) as u32;
                    n += 1;
                }
            }
            g.px[oy * out_w + ox] = (sum / n.max(1)) as u8;
        }
    }
    Some(g)
}

/// Undo a rightward lean of `degrees` (italic seven-segment digits). Rows
/// higher up are shifted back left; the image widens so nothing is cut off.
pub fn deslant(g: &Gray, degrees: f32, fill: u8) -> Gray {
    if degrees.abs() < 0.1 {
        return g.clone();
    }
    let k = degrees.to_radians().tan();
    let extra = (g.h as f32 * k.abs()).ceil() as usize;
    let pad = if k > 0.0 { extra as f32 } else { 0.0 };
    let mut out = Gray { w: g.w + extra, h: g.h, px: vec![fill; (g.w + extra) * g.h] };
    for y in 0..g.h {
        let lean = (g.h - 1 - y) as f32 * k;
        for x in 0..out.w {
            let sx = x as f32 - pad + lean;
            if sx >= 0.0 && (sx as usize) < g.w {
                out.px[y * out.w + x] = g.get(sx as usize, y);
            }
        }
    }
    out
}

/// Otsu's threshold: the level that best splits the histogram in two.
pub fn otsu(g: &Gray) -> u8 {
    let mut hist = [0u32; 256];
    for &p in &g.px {
        hist[p as usize] += 1;
    }
    let total = g.px.len() as f64;
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut w_b, mut sum_b, mut best, mut best_t) = (0.0, 0.0, -1.0, 128u8);
    for t in 0..256 {
        w_b += hist[t] as f64;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += t as f64 * hist[t] as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            best_t = t as u8;
        }
    }
    best_t
}

/// Three-level Otsu: the two levels that best split the histogram in three
/// (the face, a middle band, the brightest), with each part's share of the
/// pixels and its mean brightness.
pub struct Levels {
    pub low: u8,
    pub high: u8,
    pub weight: [f64; 3],
    pub mean: [f64; 3],
}

pub fn otsu3(g: &Gray) -> Levels {
    let mut hist = [0f64; 256];
    for &p in &g.px {
        hist[p as usize] += 1.0;
    }
    let total = g.px.len().max(1) as f64;
    // Cumulative counts and sums: cnt[i] and sum[i] cover levels below i.
    let (mut cnt, mut sum) = ([0f64; 257], [0f64; 257]);
    for i in 0..256 {
        cnt[i + 1] = cnt[i] + hist[i];
        sum[i + 1] = sum[i] + hist[i] * i as f64;
    }
    let mean_all = sum[256] / total;
    let mut best = (-1.0, Levels { low: 85, high: 170, weight: [0.0; 3], mean: [0.0; 3] });
    for t1 in 1..255usize {
        let w0 = cnt[t1];
        if w0 == 0.0 {
            continue;
        }
        let m0 = sum[t1] / w0;
        for t2 in t1 + 1..256usize {
            let (w1, w2) = (cnt[t2] - cnt[t1], total - cnt[t2]);
            if w1 == 0.0 || w2 == 0.0 {
                continue;
            }
            let (m1, m2) = ((sum[t2] - sum[t1]) / w1, (sum[256] - sum[t2]) / w2);
            let between = w0 * (m0 - mean_all).powi(2) + w1 * (m1 - mean_all).powi(2) + w2 * (m2 - mean_all).powi(2);
            if between > best.0 {
                best = (between, Levels { low: t1 as u8, high: t2 as u8, weight: [w0 / total, w1 / total, w2 / total], mean: [m0, m1, m2] });
            }
        }
    }
    best.1
}

/// A lit/unlit mask.
#[derive(Clone, Debug)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub on: Vec<bool>,
}

impl Mask {
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.on[y * self.w + x]
    }

    /// Fraction lit in a rectangle (clamped to the mask).
    pub fn fill(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
        let (x0, x1) = ((x0.max(0.0) as usize).min(self.w), (x1.ceil().max(0.0) as usize).min(self.w));
        let (y0, y1) = ((y0.max(0.0) as usize).min(self.h), (y1.ceil().max(0.0) as usize).min(self.h));
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let mut n = 0usize;
        for y in y0..y1 {
            n += self.on[y * self.w + x0..y * self.w + x1].iter().filter(|&&b| b).count();
        }
        n as f32 / ((x1 - x0) * (y1 - y0)) as f32
    }
}

/// The brightness below which `fraction` of the pixels fall.
pub fn percentile(g: &Gray, fraction: f32) -> u8 {
    let mut hist = [0u32; 256];
    for &p in &g.px {
        hist[p as usize] += 1;
    }
    let want = (g.px.len() as f32 * fraction.clamp(0.0, 1.0)).ceil().max(1.0) as u32;
    let mut seen = 0;
    for (i, n) in hist.iter().enumerate() {
        seen += n;
        if seen >= want {
            return i as u8;
        }
    }
    255
}

/// The median brightness of the crop's outer ring: almost always the board's
/// face rather than a digit, since boxes are drawn with a little room.
pub fn border_level(g: &Gray) -> u8 {
    let ring = 2.min(g.w / 2).min(g.h / 2).max(1);
    let mut v: Vec<u8> = Vec::new();
    for y in 0..g.h {
        for x in 0..g.w {
            if x < ring || y < ring || x >= g.w - ring || y >= g.h - ring {
                v.push(g.get(x, y));
            }
        }
    }
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0)
}

pub fn invert(g: &Gray) -> Gray {
    Gray { w: g.w, h: g.h, px: g.px.iter().map(|p| 255 - p).collect() }
}

pub fn threshold(g: &Gray, t: u8) -> Mask {
    Mask { w: g.w, h: g.h, on: g.px.iter().map(|&p| p > t).collect() }
}

fn morph(m: &Mask, r: usize, dilate: bool) -> Mask {
    if r == 0 {
        return m.clone();
    }
    // Separable square kernel: rows, then columns.
    let pass = |src: &[bool], w: usize, h: usize, horizontal: bool| -> Vec<bool> {
        let mut out = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut any = !dilate;
                for d in 0..=2 * r {
                    let (sx, sy) = if horizontal {
                        (x as isize + d as isize - r as isize, y as isize)
                    } else {
                        (x as isize, y as isize + d as isize - r as isize)
                    };
                    let v = if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize { false } else { src[sy as usize * w + sx as usize] };
                    if dilate && v {
                        any = true;
                        break;
                    }
                    if !dilate && !v {
                        any = false;
                        break;
                    }
                }
                out[y * w + x] = any;
            }
        }
        out
    };
    let a = pass(&m.on, m.w, m.h, true);
    Mask { w: m.w, h: m.h, on: pass(&a, m.w, m.h, false) }
}

/// Grow lit areas by `r` pixels.
pub fn dilate(m: &Mask, r: usize) -> Mask {
    morph(m, r, true)
}

/// Shrink lit areas by `r` pixels.
pub fn erode(m: &Mask, r: usize) -> Mask {
    morph(m, r, false)
}

/// One brightness stretched so `black` and below are black and `white` and
/// above are white.
pub fn level_px(p: u8, black: u8, white: u8) -> u8 {
    let (b, w) = (black as f32, (white.max(black.saturating_add(1))) as f32);
    ((p as f32 - b) * 255.0 / (w - b)).round().clamp(0.0, 255.0) as u8
}

/// Stretch brightness so `black` and below are black and `white` and above
/// are white.
pub fn levels(g: &Gray, black: u8, white: u8) -> Gray {
    if black == 0 && white == 255 {
        return g.clone();
    }
    let lut: Vec<u8> = (0..=255u8).map(|p| level_px(p, black, white)).collect();
    Gray { w: g.w, h: g.h, px: g.px.iter().map(|&p| lut[p as usize]).collect() }
}

/// One brightness with dim light lifted (a square-root curve).
pub fn lift_px(p: u8) -> u8 {
    ((p as f32 / 255.0).sqrt() * 255.0).round() as u8
}

/// Lift dim light: dim or thin digits come out bolder ("high contrast").
pub fn lift(g: &Gray) -> Gray {
    let lut: Vec<u8> = (0..=255u8).map(lift_px).collect();
    Gray { w: g.w, h: g.h, px: g.px.iter().map(|&p| lut[p as usize]).collect() }
}

/// The brightness that [`lift_px`] lifts to `p`: the reverse of the curve.
pub fn unlift_px(p: u8) -> u8 {
    let f = p as f32 / 255.0;
    (f * f * 255.0).round() as u8
}

/// Lit in both masks (the same size).
pub fn both(a: &Mask, b: &Mask) -> Mask {
    Mask { w: a.w, h: a.h, on: a.on.iter().zip(&b.on).map(|(x, y)| *x && *y).collect() }
}

/// Close small gaps (between the bulbs of a segment) without merging digits.
pub fn close(m: &Mask, r: usize) -> Mask {
    morph(&morph(m, r, true), r, false)
}

/// Remove specks smaller than `r` (opening).
pub fn open(m: &Mask, r: usize) -> Mask {
    morph(&morph(m, r, false), r, true)
}
