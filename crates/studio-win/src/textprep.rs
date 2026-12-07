//! Getting a scoreboard box ready for Windows' text recognition, and making
//! sense of what comes back. Plain code, so it's tested on every platform.
//!
//! Windows' OCR reads lines of ordinary text well, but finds nothing in a
//! box holding a big lone "7" or "12". So the box goes in as black text on
//! white, at a size the OCR likes, a few times over on one line, close
//! together like letters in a word; the words that come back are sorted by
//! which copy they sit on (a word spanning copies, like "777", is split
//! back up), and the answer most copies agree on wins.

/// The height text is scaled to.
pub const TEXT_HEIGHT: usize = 64;
/// How many copies of the box go side by side.
pub const COPIES: usize = 4;

/// A picture ready for the OCR: BGRA, with where each copy sits across it.
pub struct Prepared {
    pub bgra: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Left and right edges of each copy.
    pub copies: Vec<(f32, f32)>,
}

fn luma(p: &[u8]) -> f32 {
    // BGRA, BT.709 weights.
    0.0722 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.2126 * p[2] as f32
}

/// The box (x0, y0, w, h in pixels) of a BGRA frame, prepared for the OCR.
/// `limit` is the largest picture side the OCR takes.
pub fn prepare(data: &[u8], stride: usize, x0: usize, y0: usize, w: usize, h: usize, limit: usize) -> Prepared {
    let pad = TEXT_HEIGHT / 2;
    let gap = TEXT_HEIGHT / 4;
    let mut scale = (TEXT_HEIGHT as f32 / h as f32).clamp(0.25, 4.0);
    // Fewer copies, then a smaller scale, if a wide box won't fit.
    let fits = |copies: usize, scale: f32| 2 * pad + copies * (w as f32 * scale).round() as usize + (copies - 1) * gap <= limit;
    let copies = (1..=COPIES).rev().find(|&c| fits(c, scale)).unwrap_or(1);
    if !fits(copies, scale) {
        scale = (limit - 2 * pad) as f32 / w as f32;
    }
    let (sw, sh) = (((w as f32 * scale).round() as usize).max(1), ((h as f32 * scale).round() as usize).max(1));

    // Scale the box's brightness.
    let px = |x: usize, y: usize| luma(&data[(y0 + y) * stride + (x0 + x) * 4..]);
    let mut gray = vec![0f32; sw * sh];
    for oy in 0..sh {
        let fy = ((oy as f32 + 0.5) / scale - 0.5).clamp(0.0, (h - 1) as f32);
        let (y1, ty) = (fy as usize, fy.fract());
        let y2 = (y1 + 1).min(h - 1);
        for ox in 0..sw {
            let fx = ((ox as f32 + 0.5) / scale - 0.5).clamp(0.0, (w - 1) as f32);
            let (x1, tx) = (fx as usize, fx.fract());
            let x2 = (x1 + 1).min(w - 1);
            let top = px(x1, y1) + (px(x2, y1) - px(x1, y1)) * tx;
            let bottom = px(x1, y2) + (px(x2, y2) - px(x1, y2)) * tx;
            gray[oy * sw + ox] = top + (bottom - top) * ty;
        }
    }
    // Full contrast, with the background (the box's edge) light.
    let (lo, hi) = gray.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let range = (hi - lo).max(1.0);
    let edge: f32 = {
        let mut sum = 0.0;
        let mut n = 0.0;
        for x in 0..sw {
            sum += gray[x] + gray[(sh - 1) * sw + x];
            n += 2.0;
        }
        for y in 0..sh {
            sum += gray[y * sw] + gray[y * sw + sw - 1];
            n += 2.0;
        }
        (sum / n - lo) / range
    };
    let invert = edge < 0.5;
    let level = |v: f32| {
        let t = ((v - lo) / range).clamp(0.0, 1.0);
        ((if invert { 1.0 - t } else { t }) * 255.0).round() as u8
    };

    let (cw, ch) = (2 * pad + copies * sw + (copies - 1) * gap, sh + 2 * pad);
    let mut bgra = vec![255u8; cw * ch * 4];
    let mut spans = Vec::with_capacity(copies);
    for c in 0..copies {
        let left = pad + c * (sw + gap);
        spans.push((left as f32, (left + sw) as f32));
        for y in 0..sh {
            for x in 0..sw {
                let v = level(gray[y * sw + x]);
                let o = ((y + pad) * cw + left + x) * 4;
                bgra[o..o + 3].copy_from_slice(&[v, v, v]);
            }
        }
    }
    Prepared { bgra, width: cw, height: ch, copies: spans }
}

/// The text most copies agree on, from the words the OCR found (left edge,
/// width, text). A word over several copies that repeats evenly ("777",
/// "0:450:45") is shared out between them; any other word goes to the copy
/// nearest its middle. Ties go to the leftmost copy.
pub fn agree(words: &[(f32, f32, String)], copies: &[(f32, f32)]) -> String {
    if copies.is_empty() {
        return String::new();
    }
    let mut per: Vec<Vec<(f32, String)>> = vec![Vec::new(); copies.len()];
    for (x, w, text) in words {
        let (x, w) = (*x, *w);
        // The copies this word covers most of.
        let over: Vec<usize> = (0..copies.len())
            .filter(|&i| {
                let (l, r) = copies[i];
                (r.min(x + w) - l.max(x)) > 0.5 * (r - l)
            })
            .collect();
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let k = over.len();
        if k >= 2 && chars.len() % k == 0 {
            let n = chars.len() / k;
            let first: String = chars[..n].iter().collect();
            if chars.chunks(n).all(|c| c.iter().collect::<String>() == first) {
                for &i in &over {
                    per[i].push((copies[i].0, first.clone()));
                }
                continue;
            }
        }
        let mid = x + w / 2.0;
        let dist = |&(l, r): &(f32, f32)| if mid < l { l - mid } else if mid > r { mid - r } else { 0.0 };
        let best = (0..copies.len()).min_by(|&a, &b| dist(&copies[a]).total_cmp(&dist(&copies[b]))).unwrap();
        per[best].push((x, text.clone()));
    }
    let reads: Vec<String> = per
        .into_iter()
        .map(|mut ws| {
            ws.sort_by(|a, b| a.0.total_cmp(&b.0));
            ws.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ")
        })
        .collect();
    let mut best: Option<(&String, usize)> = None;
    for r in reads.iter().filter(|r| !r.is_empty()) {
        let n = reads.iter().filter(|o| *o == r).count();
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((r, n));
        }
    }
    best.map(|(r, _)| r.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark frame with a yellow block where the "text" is.
    fn frame(w: usize, h: usize, block: (usize, usize, usize, usize)) -> Vec<u8> {
        let mut f = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let lit = x >= block.0 && x < block.0 + block.2 && y >= block.1 && y < block.1 + block.3;
                let p = if lit { [0, 208, 255, 255] } else { [17, 17, 17, 255] };
                f[(y * w + x) * 4..][..4].copy_from_slice(&p);
            }
        }
        f
    }

    #[test]
    fn big_boxes_become_black_on_white_copies_at_reading_size() {
        let (w, h) = (1280, 720);
        let f = frame(w, h, (160, 210, 280, 160));
        let p = prepare(&f, w * 4, 140, 194, 320, 194, 2600);
        let sw = (320.0 * TEXT_HEIGHT as f32 / 194.0).round() as usize;
        let pad = TEXT_HEIGHT / 2;
        assert_eq!(p.height, TEXT_HEIGHT + 2 * pad);
        assert_eq!(p.width, 2 * pad + COPIES * sw + (COPIES - 1) * TEXT_HEIGHT / 4);
        assert_eq!(p.copies.len(), COPIES);
        assert_eq!(p.bgra.len(), p.width * p.height * 4);
        // White around; the dark box's edge turns white; the yellow block black.
        assert_eq!(&p.bgra[..4], &[255, 255, 255, 255]);
        let at = |x: usize, y: usize| p.bgra[(y * p.width + x) * 4];
        let (l, r) = p.copies[1];
        assert_eq!(at(l as usize + 1, pad + 1), 255);
        assert_eq!(at(((l + r) / 2.0) as usize, p.height / 2), 0);
    }

    #[test]
    fn dark_text_on_light_stays_that_way() {
        let (w, h) = (200, 100);
        let mut f = vec![240u8; w * h * 4];
        for y in 40..60 {
            for x in 80..120 {
                f[(y * w + x) * 4..][..3].copy_from_slice(&[10, 10, 10]);
            }
        }
        let p = prepare(&f, w * 4, 50, 25, 100, 50, 2600);
        let (l, r) = p.copies[0];
        assert_eq!(p.bgra[((p.height / 2) * p.width + ((l + r) / 2.0) as usize) * 4], 0);
        assert_eq!(p.bgra[((TEXT_HEIGHT / 2 + 1) * p.width + l as usize + 1) * 4], 255);
    }

    #[test]
    fn small_boxes_grow_up_to_four_times() {
        let (w, h) = (640, 360);
        let f = frame(w, h, (100, 100, 10, 8));
        let p = prepare(&f, w * 4, 98, 98, 14, 12, 2600);
        assert_eq!(p.height, 12 * 4 + TEXT_HEIGHT);
        assert_eq!(p.copies[0].1 - p.copies[0].0, 56.0);
    }

    #[test]
    fn wide_boxes_drop_copies_then_shrink_to_fit() {
        let (w, h) = (3840, 40);
        let f = frame(w, h, (0, 10, 3840, 20));
        let p = prepare(&f, w * 4, 0, 0, 3840, 40, 2600);
        assert_eq!(p.copies.len(), 1);
        assert!(p.width <= 2600, "{}", p.width);
        // 960 wide at reading size: two fit, three don't.
        let p = prepare(&f, w * 4, 0, 0, 600, 40, 2600);
        assert_eq!(p.copies.len(), 2);
        assert!(p.width <= 2600, "{}", p.width);
    }

    #[test]
    fn most_copies_win() {
        let copies = [(32.0, 138.0), (154.0, 260.0), (276.0, 382.0)];
        let w = |x: f32, t: &str| (x, 40.0, t.to_string());
        assert_eq!(agree(&[w(40.0, "12"), w(160.0, "12"), w(290.0, "I2")], &copies), "12");
        // A copy the OCR missed doesn't count; ties go left.
        assert_eq!(agree(&[w(40.0, "7"), w(290.0, "1")], &copies), "7");
        // Words of one copy join in order, whichever order they came in.
        assert_eq!(agree(&[w(90.0, "&10"), w(40.0, "1st"), w(205.0, "&10"), w(160.0, "1st")], &copies), "1st &10");
        assert_eq!(agree(&[], &copies), "");
    }

    #[test]
    fn words_run_together_over_copies_split_back_up() {
        let copies = [(32.0, 100.0), (116.0, 184.0), (200.0, 268.0), (284.0, 352.0)];
        // "7777" over all four copies.
        assert_eq!(agree(&[(40.0, 305.0, "7777".into())], &copies), "7");
        // "0:450:45" over the first two, and the other two read alone.
        let words = [(35.0, 150.0, "0:450:45".into()), (205.0, 60.0, "0:45".into()), (290.0, 60.0, "0:46".into())];
        assert_eq!(agree(&words, &copies), "0:45");
        // A word over copies that doesn't repeat goes to the nearest copy.
        assert_eq!(agree(&[(35.0, 150.0, "123".into())], &copies), "123");
    }
}
