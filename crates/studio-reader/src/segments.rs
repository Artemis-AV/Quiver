//! Reading seven-segment digits: split the box into digit cells (plus colons
//! and decimal points), then read each cell by which segments are lit.
//!
//!  aaa
//! f   b
//!  ggg
//! e   c
//!  ddd

use crate::image::{border_level, both, close, deslant, dilate, erode, invert, level_px, levels, lift, lift_px, open, otsu, otsu3, percentile, threshold, unlift_px, Gray, Mask};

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

/// With levels set by hand, lit is brighter than this once the levels are
/// applied: halfway between black and white.
pub const CUT: u8 = 127;

/// How a box's picture is turned into lit and unlit, the way Scoreboard OCR's
/// picture controls work. The default is automatic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Black and white levels set by hand: brightness at or below the first
    /// is black, at or above the second white, and lit starts halfway between.
    /// `None` lets the reader work out where lit starts in each box (and leave
    /// out the glow of bright LEDs).
    pub levels: Option<(u8, u8)>,
    /// Lift dim light before deciding what's lit: dim or thin digits come out
    /// bolder.
    pub high_contrast: bool,
    /// Dark digits on a light face: `None` works it out for each box.
    pub dark_digits: Option<bool>,
    /// Join lit pixels this close together (at the reader's working size): a
    /// bulb board's dots become solid bars.
    pub connect: u8,
    /// Pixels (at the reader's working size) to thin the lit areas by.
    pub erode: u8,
    /// Pixels to thicken them by.
    pub dilate: u8,
    /// Lean to straighten, in degrees, on top of the box's own.
    pub italic: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { levels: None, high_contrast: false, dark_digits: None, connect: 0, erode: 0, dilate: 0, italic: 0.0 }
    }
}

impl Tuning {
    /// Whether one pixel of the picture counts as lit, before the thinning
    /// and joining: for showing the whole picture the way the reader sees it.
    /// `auto_cut` is where lit starts when the levels are automatic (see
    /// [`Prepared::auto_cut`]).
    pub fn lit(&self, brightness: u8, auto_cut: u8) -> bool {
        let v = if self.dark_digits == Some(true) { 255 - brightness } else { brightness };
        match self.levels {
            Some((black, white)) => {
                let v = level_px(v, black, white);
                (if self.high_contrast { lift_px(v) } else { v }) > CUT
            }
            None => v > auto_cut,
        }
    }
}

/// A crop made ready to read: light digits on a dark face, upright.
pub struct Prepared {
    g: Gray,
    lo: u8,
    hi: u8,
    tuning: Tuning,
}

impl Prepared {
    pub fn new(crop: &Gray, slant: f32) -> Prepared {
        Prepared::tuned(crop, slant, Tuning::default())
    }

    pub fn tuned(crop: &Gray, slant: f32, tuning: Tuning) -> Prepared {
        let (lo, hi) = (percentile(crop, 0.05), percentile(crop, 0.99));
        let light_face = tuning.dark_digits.unwrap_or_else(|| border_level(crop) as u32 * 2 > lo as u32 + hi as u32);
        // Dark digits on a light face (LCD and printed boards) are turned
        // round first; the levels and the lift work on light digits.
        let mut g = if light_face { invert(crop) } else { crop.clone() };
        if let Some((black, white)) = tuning.levels {
            g = levels(&g, black, white);
        }
        if tuning.high_contrast {
            g = lift(&g);
        }
        let (lo, hi) = (percentile(&g, 0.05), percentile(&g, 0.99));
        Prepared { g: deslant(&g, slant + tuning.italic, lo), lo, hi, tuning }
    }

    /// Where lit starts in this box when the levels are automatic, as a
    /// brightness before any lift: where hand-set levels take over from
    /// without a jump. `None` when nothing in the box stands out.
    pub fn auto_cut(&self) -> Option<u8> {
        if self.tuning.levels.is_some() || self.contrast() < MIN_CONTRAST {
            return None;
        }
        let t = self.level();
        Some(if self.tuning.high_contrast { unlift_px(t) } else { t })
    }

    pub fn contrast(&self) -> u8 {
        self.hi.saturating_sub(self.lo)
    }

    /// The usual level between lit and unlit.
    fn level(&self) -> u8 {
        if self.tuning.levels.is_some() {
            return CUT;
        }
        let range = self.contrast() as f32;
        let floor = self.lo as f32 + range * 0.33;
        let ceiling = self.lo as f32 + range * 0.5;
        (otsu(&self.g) as f32).clamp(floor, ceiling) as u8
    }

    /// The level for a board whose LEDs bloom: on camera, bright LEDs that
    /// overexpose spread a glow around them, often brighter than the usual
    /// level, which thickens the segments, lights unlit ones beside them and
    /// fills the gaps between digits. When the crop has saturated cores with
    /// a lot of glow around them, cut between the glow and the cores. `None`
    /// when there's no bloom to cut away.
    fn bloom_level(&self) -> Option<u8> {
        if self.hi < 225 || self.tuning.levels.is_some() {
            return None; // nothing saturated (no glow to speak of), or levels set by hand
        }
        let range = self.contrast() as f32;
        let l = otsu3(&self.g);
        let (glow, core) = (l.weight[1], l.weight[2]);
        let core_mean = l.mean[2] as f32;
        let glow_mean = l.mean[1] as f32;
        let lo = self.lo as f32;
        // Glow is plentiful (at least half as much as the cores) and dim
        // (well under halfway up), unlike the thin, mid-grey edges of sharp
        // segments or bulbs.
        let bloom =
            core > 0.004 && glow >= core * 0.5 && core_mean >= lo + range * 0.75 && glow_mean > lo + range * 0.2 && glow_mean <= lo + range * 0.47;
        let t = l.high.saturating_sub(1);
        (bloom && t > self.level()).then_some(t)
    }

    /// What's lit at level `t`. When the levels are automatic, only what
    /// lies close to something truly bright is kept: unlit segments that a
    /// neighbour's glow lifts over the level (light bleeding into the next
    /// digit) have nothing that bright in them, so they drop out, and a lit
    /// segment keeps its own soft edges. With levels set by hand the cut is
    /// taken as it is, as Scoreboard OCR does: what the picture shows is what's
    /// read.
    fn mask_at(&self, t: u8) -> Mask {
        let mut lit = threshold(&self.g, t);
        if self.tuning.levels.is_none() {
            lit = open(&lit, 1);
            let strong = (self.lo as f32 + self.contrast() as f32 * 0.62) as u8;
            if strong > t {
                lit = both(&lit, &dilate(&threshold(&self.g, strong), (self.g.h / 25).max(2)));
            }
        }
        if self.tuning.connect > 0 {
            lit = close(&lit, self.tuning.connect as usize);
        }
        if self.tuning.erode > 0 {
            lit = erode(&lit, self.tuning.erode as usize);
        }
        if self.tuning.dilate > 0 {
            lit = dilate(&lit, self.tuning.dilate as usize);
        }
        lit
    }

    /// The mask the reader reads (lit 255, unlit 0), segments joined up.
    pub fn view(&self) -> Gray {
        let mut out = Gray::new(self.g.w, self.g.h);
        if self.contrast() < MIN_CONTRAST {
            return out;
        }
        let m = self.mask();
        let m = match rows_lit(&m) {
            Some((y0, y1)) => close(&m, close_radius(y1 - y0)),
            None => m,
        };
        for (o, on) in out.px.iter_mut().zip(&m.on) {
            *o = if *on { 255 } else { 0 };
        }
        out
    }

    fn mask(&self) -> Mask {
        self.mask_at(self.level())
    }

    /// Read the digits. `reference` is the contrast of the brightest box on
    /// the same board, if known.
    pub fn read(&self, reference: Option<u8>) -> Option<Reading> {
        let contrast = self.contrast();
        let dim = reference.map(|r| (contrast as f32) < r as f32 * DIM_FRACTION).unwrap_or(false);
        if contrast < MIN_CONTRAST || dim {
            return Some(Reading::blank());
        }
        // A board that blooms and can't be read at the usual level is read
        // again at its LEDs' cores.
        self.read_at(self.level()).or_else(|| self.bloom_level().and_then(|t| self.read_at(t)))
    }

    fn read_at(&self, t: u8) -> Option<Reading> {
        let m = self.mask_at(t);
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
        let t = self.bloom_level().unwrap_or_else(|| self.level());
        let m = self.mask_at(t);
        let Some((y0, y1)) = rows_lit(&m) else { return "nothing lit".into() };
        let r = close_radius(y1 - y0);
        let m = close(&m, r);
        let Some((y0, y1)) = rows_lit(&m) else { return "nothing lit".into() };
        let h = (y1 - y0) as f32;
        let mut out = format!("lo {} hi {} level {} (usual {}) rows {y0}..{y1} close {r}\n", self.lo, self.hi, t, self.level());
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

    // The width of a whole digit: the widest run that's a single digit (a 3
    // is a little narrower, with no left-hand segments), or the usual
    // proportions. Runs of two digits, or of a digit with a one stuck to it,
    // are too wide to count.
    let digit_w = runs
        .iter()
        .filter(|r| r.kind == Col::Digit)
        .map(|r| (r.x1 - r.x0) as f32)
        .filter(|w| (h * 0.3..=h * 0.75).contains(w))
        .fold(None, |m: Option<f32>, w| Some(m.map_or(w, |m| m.max(w))))
        .unwrap_or(h * 0.55);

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
        // A one stuck to the left of a whole digit, with the glow (or a board
        // that sets its hundreds one close) filling the gap between them: the
        // hundreds of a score of 100 or more, or a one in the tens. The run is
        // too wide for one digit and too narrow for two.
        let ratio = w / digit_w;
        if (1.25..1.75).contains(&ratio) {
            let cut = run.x1 as f32 - digit_w;
            if is_one(m, run.x0 as f32, cut - digit_w * 0.15, y0 as f32, h) {
                if let (Some(c), conf) = read_cell(m, cut, digit_w, y0 as f32, h) {
                    if conf >= 1.0 {
                        text.push('1');
                        text.push(c);
                        continue;
                    }
                }
            }
        }
        // Possibly several digits run together (no visible gap between them).
        let n = ((w / digit_w).round() as usize).clamp(1, 6);
        // A digit's right edge is always lit (segment b or c), but its left
        // edge isn't for 1, 3 and 7: line single cells up on the right.
        let (start, cell_w) = if n == 1 { (run.x1 as f32 - w.max(digit_w), w.max(digit_w)) } else { (run.x0 as f32, w / n as f32) };
        for i in 0..n {
            let cx0 = start + i as f32 * cell_w;
            let (c, conf) = read_cell(m, cx0, cell_w, y0 as f32, h);
            text.push(c?);
            confidence = confidence.min(conf);
        }
    }
    let text = text.trim_matches(|c| c == ':' || c == '.').to_string();
    Some(Reading { text, confidence })
}

/// Is there a one (a bar down both halves of the digit) between x0 and x1?
fn is_one(m: &Mask, x0: f32, x1: f32, top: f32, h: f32) -> bool {
    if x1 - x0 < 1.0 {
        return false;
    }
    let half = |fy0: f32, fy1: f32| {
        ((x0.floor() as usize)..(x1.ceil() as usize)).map(|x| m.fill(x as f32, top + fy0 * h, x as f32 + 1.0, top + fy1 * h)).fold(0.0, f32::max)
    };
    half(0.12, 0.45) >= 0.7 && half(0.55, 0.88) >= 0.7
}

/// Read one digit cell by which of its seven segments are lit.
///
/// A segment counts as lit when a line along it is mostly lit: the best row
/// across a bar for a, g and d, the best column down it for b, c, e and f.
/// That holds for thin strokes (a single row of LEDs) and for thick ones
/// alike, where a share of the segment's whole area doesn't.
fn read_cell(m: &Mask, cx0: f32, cell_w: f32, top: f32, h: f32) -> (Option<char>, f32) {
    let across = |fx0: f32, fx1: f32, fy0: f32, fy1: f32| -> f32 {
        let (x0, x1) = (cx0 + fx0 * cell_w, cx0 + fx1 * cell_w);
        let (y0, y1) = ((top + fy0 * h).floor() as isize, (top + fy1 * h).ceil() as isize);
        (y0.max(0)..y1.max(0)).map(|y| m.fill(x0, y as f32, x1, y as f32 + 1.0)).fold(0.0, f32::max)
    };
    let down = |fx0: f32, fx1: f32, fy0: f32, fy1: f32| -> f32 {
        let (y0, y1) = (top + fy0 * h, top + fy1 * h);
        let (x0, x1) = ((cx0 + fx0 * cell_w).floor() as isize, (cx0 + fx1 * cell_w).ceil() as isize);
        (x0.max(0)..x1.max(0)).map(|x| m.fill(x as f32, y0, x as f32 + 1.0, y1)).fold(0.0, f32::max)
    };
    let lines = [
        across(0.3, 0.7, 0.0, 0.2),  // a
        down(0.62, 1.0, 0.14, 0.42), // b
        down(0.62, 1.0, 0.58, 0.86), // c
        across(0.3, 0.7, 0.8, 1.0),  // d
        down(0.0, 0.38, 0.58, 0.86), // e
        down(0.0, 0.38, 0.14, 0.42), // f
        across(0.3, 0.7, 0.4, 0.6),  // g
    ];
    let max = lines.iter().cloned().fold(0.0f32, f32::max);
    let mut bits = 0u8;
    for (k, f) in lines.iter().enumerate() {
        if *f >= 0.6 && *f >= max * 0.6 {
            bits |= 1 << (6 - k);
        }
    }
    classify(bits)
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
