//! Reading seven-segment digits: split the box into digit cells (plus colons
//! and decimal points), then read each cell by which segments are lit.
//!
//!  aaa
//! f   b
//!  ggg
//! e   c
//!  ddd

use crate::image::{border_level, close, deslant, invert, open, otsu, percentile, threshold, Gray, Mask};

/// Bits a b c d e f g, a as the highest.
const PATTERNS: [(u8, char); 14] = [
    (0b1111110, '0'),
    (0b0110000, '1'),
    (0b1101101, '2'),
    (0b1111001, '3'),
    (0b0110011, '4'),
    (0b1011011, '5'),
    (0b1011111, '6'),
    (0b0011111, '6'), // 6 without its top bar
    (0b1110000, '7'),
    (0b1110010, '7'), // 7 with a hook
    (0b1111111, '8'),
    (0b1111011, '9'),
    (0b1110011, '9'), // 9 without its bottom bar
    (0b0000001, '-'), // dashes for a blank shot clock
];

fn classify(bits: u8) -> (Option<char>, f32) {
    if let Some((_, c)) = PATTERNS.iter().find(|(b, _)| *b == bits) {
        return (Some(*c), 1.0);
    }
    // One segment off: take the closest digit if it's the only one that close.
    let mut near: Vec<char> = PATTERNS.iter().filter(|(b, _)| (b ^ bits).count_ones() == 1).map(|(_, c)| *c).collect();
    near.sort_unstable();
    near.dedup();
    if near.len() == 1 && near[0] != '-' {
        return (Some(near[0]), 0.6);
    }
    (None, 0.0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Digits, ':' and '.'; empty when nothing is lit.
    pub text: String,
    /// 1.0 when every digit matched exactly.
    pub confidence: f32,
}

impl Reading {
    pub fn blank() -> Reading {
        Reading { text: String::new(), confidence: 1.0 }
    }
}

/// Lit segments stand out from the board's face by at least this much (of
/// 255); unlit segments that still show faintly don't.
pub const MIN_CONTRAST: u8 = 64;

/// Compared with the brightest box on the board, a box this much dimmer (or
/// more) is showing only unlit segments.
pub const DIM_FRACTION: f32 = 0.45;

/// A crop made ready to read: light digits on a dark face, upright.
pub struct Prepared {
    g: Gray,
    lo: u8,
    hi: u8,
}

impl Prepared {
    pub fn new(crop: &Gray, slant: f32) -> Prepared {
        let (lo, hi) = (percentile(crop, 0.05), percentile(crop, 0.99));
        let light_face = border_level(crop) as u32 * 2 > lo as u32 + hi as u32;
        let flipped;
        let g = if light_face {
            // Dark digits on a light face (LCD and printed boards).
            flipped = invert(crop);
            &flipped
        } else {
            crop
        };
        let (lo, hi) = (percentile(g, 0.05), percentile(g, 0.99));
        Prepared { g: deslant(g, slant, lo), lo, hi }
    }

    pub fn contrast(&self) -> u8 {
        self.hi.saturating_sub(self.lo)
    }

    fn mask(&self) -> Mask {
        let range = self.contrast() as f32;
        let floor = self.lo as f32 + range * 0.33;
        let ceiling = self.lo as f32 + range * 0.5;
        let t = (otsu(&self.g) as f32).clamp(floor, ceiling) as u8;
        open(&threshold(&self.g, t), 1)
    }

    /// Read the digits. `reference` is the contrast of the brightest box on
    /// the same board, if known.
    pub fn read(&self, reference: Option<u8>) -> Option<Reading> {
        let contrast = self.contrast();
        let dim = reference.map(|r| (contrast as f32) < r as f32 * DIM_FRACTION).unwrap_or(false);
        if contrast < MIN_CONTRAST || dim {
            return Some(Reading::blank());
        }
        let m = self.mask();
        let Some((y0, y1)) = rows_lit(&m) else { return Some(Reading::blank()) };
        if (y1 - y0) * 5 < m.h {
            return Some(Reading::blank()); // a speck or a reflection
        }
        // Join each segment's bulbs (and LED clusters) into solid bars.
        let m = close(&m, close_radius(y1 - y0));
        let (y0, y1) = rows_lit(&m)?;
        read_mask(&m, y0, y1)
    }
}

impl Prepared {
    /// The mask and column kinds as text, for working out a misread.
    #[doc(hidden)]
    pub fn explain(&self) -> String {
        let m = self.mask();
        let Some((y0, y1)) = rows_lit(&m) else { return "nothing lit".into() };
        let r = close_radius(y1 - y0);
        let m = close(&m, r);
        let Some((y0, y1)) = rows_lit(&m) else { return "nothing lit".into() };
        let h = (y1 - y0) as f32;
        let mut out = format!("lo {} hi {} rows {y0}..{y1} close {r}\n", self.lo, self.hi);
        for y in 0..m.h {
            out.extend((0..m.w).map(|x| if m.get(x, y) { '#' } else { '.' }));
            out.push('\n');
        }
        out.extend((0..m.w).map(|x| match column_kind(&m, x, y0, y1, h) {
            Col::Empty => ' ',
            Col::Digit => 'D',
            Col::Low => 'L',
            Col::Colon => 'C',
        }));
        out.push('\n');
        for run in column_runs(&m, y0, y1, h) {
            out.push_str(&format!(
                "{:?} {}..{} ({:.2}h) spans {:?} narrow {:?}\n",
                run.kind,
                run.x0,
                run.x1,
                (run.x1 - run.x0) as f32 / h,
                vertical_spans(&m, run, y0, y1),
                narrow(&m, run, y0, y1, h)
            ));
        }
        out
    }
}

/// Gaps up to twice this close up: the dark between a segment's bulbs.
fn close_radius(digit_h: usize) -> usize {
    ((digit_h as f32 * 0.05).round() as usize).max(1)
}

/// The first and last rows with something lit (ignoring a stray pixel or two).
fn rows_lit(m: &Mask) -> Option<(usize, usize)> {
    let need = (m.w / 100).max(2);
    let lit = |y: usize| (0..m.w).filter(|&x| m.get(x, y)).count() >= need;
    let top = (0..m.h).find(|&y| lit(y))?;
    let bot = (0..m.h).rev().find(|&y| lit(y))? + 1;
    Some((top, bot))
}

/// What a column of the digit area holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Col {
    Empty,
    /// Part of a digit: every digit column has something above the bottom bar.
    Digit,
    /// Only low down: a decimal point.
    Low,
    /// In both colon bands and nowhere else.
    Colon,
}

fn column_kind(m: &Mask, x: usize, y0: usize, y1: usize, h: f32) -> Col {
    let (mut any, mut low, mut inside, mut upper, mut lower) = (false, true, true, false, false);
    for y in y0..y1 {
        if m.get(x, y) {
            any = true;
            let f = (y - y0) as f32 / h;
            low &= f >= 0.78;
            upper |= (0.15..0.45).contains(&f);
            lower |= (0.55..0.85).contains(&f);
            inside &= (0.15..0.45).contains(&f) || (0.55..0.85).contains(&f);
        }
    }
    if !any {
        Col::Empty
    } else if low {
        Col::Low
    } else if inside && upper && lower {
        Col::Colon
    } else {
        Col::Digit
    }
}

/// A column run of one kind.
#[derive(Clone, Copy, Debug)]
struct Run {
    x0: usize,
    x1: usize, // exclusive
    kind: Col,
}

/// Group the columns into runs, splitting where a digit meets a decimal point
/// or colon that sits too close to see a gap.
fn column_runs(m: &Mask, y0: usize, y1: usize, h: f32) -> Vec<Run> {
    let mut kinds: Vec<Col> = (0..m.w).map(|x| column_kind(m, x, y0, y1, h)).collect();
    // A sliver of dot-like columns at a digit's edge is just the digit.
    let sliver = ((h * 0.04) as usize).max(2);
    let mut x = 0;
    while x < kinds.len() {
        let k = kinds[x];
        let start = x;
        while x < kinds.len() && kinds[x] == k {
            x += 1;
        }
        let touches_digit = (start > 0 && kinds[start - 1] == Col::Digit) || (x < kinds.len() && kinds[x] == Col::Digit);
        if matches!(k, Col::Low | Col::Colon) && x - start < sliver && touches_digit {
            kinds[start..x].fill(Col::Digit);
        }
    }
    let min_gap = ((h * 0.06).round() as usize).max(2);
    let mut runs: Vec<Run> = Vec::new();
    let mut x = 0;
    while x < kinds.len() {
        let k = kinds[x];
        let start = x;
        while x < kinds.len() && kinds[x] == k {
            x += 1;
        }
        if k == Col::Empty {
            continue;
        }
        match runs.last_mut() {
            // Bulb gaps, and the gap between a colon's two dots' columns.
            Some(last) if last.kind == k && start - last.x1 < min_gap => last.x1 = x,
            _ => runs.push(Run { x0: start, x1: x, kind: k }),
        }
    }
    runs
}

fn vertical_spans(m: &Mask, r: Run, y0: usize, y1: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for y in y0..y1 {
        let lit = (r.x0..r.x1).any(|x| m.get(x, y));
        match (lit, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                spans.push((s, y));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        spans.push((s, y1));
    }
    spans
}

fn read_mask(m: &Mask, y0: usize, y1: usize) -> Option<Reading> {
    let h = (y1 - y0) as f32;

    let runs = column_runs(m, y0, y1, h);

    // The width of a whole digit, from the wide runs (or the usual proportions).
    let mut wide: Vec<f32> = runs.iter().filter(|r| r.kind == Col::Digit).map(|r| (r.x1 - r.x0) as f32).filter(|w| *w > h * 0.3).collect();
    wide.sort_by(|a, b| a.total_cmp(b));
    let digit_w = wide.get(wide.len() / 2).copied().filter(|w| (h * 0.3..=h * 0.75).contains(w)).unwrap_or(h * 0.55);

    let mut text = String::new();
    let mut confidence = 1.0f32;
    for run in runs {
        let w = (run.x1 - run.x0) as f32;
        if w < h * 0.3 || run.kind != Col::Digit {
            if let Some(c) = narrow(m, run, y0, y1, h) {
                text.push(c);
            }
            continue;
        }
        // Possibly several digits run together (no visible gap between them).
        let n = ((w / digit_w).round() as usize).clamp(1, 6);
        // A digit's right edge is always lit (segment b or c), but its left
        // edge isn't for 1, 3 and 7: line single cells up on the right.
        let (start, cell_w) = if n == 1 { (run.x1 as f32 - w.max(digit_w), w.max(digit_w)) } else { (run.x0 as f32, w / n as f32) };
        for i in 0..n {
            let cx0 = start + i as f32 * cell_w;
            let s = |fx0: f32, fy0: f32, fx1: f32, fy1: f32| m.fill(cx0 + fx0 * cell_w, y0 as f32 + fy0 * h, cx0 + fx1 * cell_w, y0 as f32 + fy1 * h);
            let fills = [
                s(0.3, 0.0, 0.7, 0.16),   // a
                s(0.72, 0.14, 1.0, 0.42), // b
                s(0.72, 0.58, 1.0, 0.86), // c
                s(0.3, 0.84, 0.7, 1.0),   // d
                s(0.0, 0.58, 0.28, 0.86), // e
                s(0.0, 0.14, 0.28, 0.42), // f
                s(0.3, 0.42, 0.7, 0.58),  // g
            ];
            let max = fills.iter().cloned().fold(0.0f32, f32::max);
            let mut bits = 0u8;
            for (k, f) in fills.iter().enumerate() {
                if *f > 0.25 && *f > max * 0.4 {
                    bits |= 1 << (6 - k);
                }
            }
            let (c, conf) = classify(bits);
            text.push(c?);
            confidence = confidence.min(conf);
        }
    }
    let text = text.trim_matches(|c| c == ':' || c == '.').to_string();
    Some(Reading { text, confidence })
}

/// A narrow run: a one, a colon, a decimal point, or a sliver that doesn't
/// matter (the edge of a dot or segment).
fn narrow(m: &Mask, run: Run, y0: usize, y1: usize, h: f32) -> Option<char> {
    if ((run.x1 - run.x0) as f32) < h * 0.05 {
        return None;
    }
    match run.kind {
        Col::Colon => Some(':'),
        Col::Low => Some('.'),
        Col::Empty => None,
        Col::Digit => {
            // A one is just the right-hand segments, top to bottom.
            let spans = vertical_spans(m, run, y0, y1);
            let (top, bot) = (spans.first()?.0 as f32, spans.last()?.1 as f32);
            let covered: usize = spans.iter().map(|(a, b)| b - a).sum();
            let tall = top <= y0 as f32 + h * 0.2 && bot >= y1 as f32 - h * 0.2 && covered as f32 >= h * 0.5;
            tall.then_some('1')
        }
    }
}

/// The lean of the digits in a crop, in degrees (0 to 20): the angle that
/// stands their vertical segments up straightest.
pub fn estimate_slant(crop: &Gray) -> f32 {
    let mut best = (usize::MAX, 0.0);
    for step in 0..=20 {
        let angle = step as f32;
        let p = Prepared::new(crop, angle);
        if p.contrast() < MIN_CONTRAST {
            return 0.0;
        }
        let m = p.mask();
        let Some((y0, y1)) = rows_lit(&m) else { return 0.0 };
        let cols = (0..m.w).filter(|&x| (y0..y1).any(|y| m.get(x, y))).count();
        if cols < best.0 {
            best = (cols, angle);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_patterns() {
        assert_eq!(classify(0b1111110), (Some('0'), 1.0));
        assert_eq!(classify(0b0011111).0, Some('6'));
        assert_eq!(classify(0b0000001).0, Some('-'));
        assert_eq!(classify(0b0000000).0, None);
        // 8 with one segment out is ambiguous (0, 6, 9 and others): no guess.
        assert_eq!(classify(0b1111101).0, None);
    }
}
