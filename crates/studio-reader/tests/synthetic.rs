//! The reader against drawn scoreboards: LED and bulb digits, red and amber,
//! slanted, with unlit segments still faintly visible, camera blur and noise.

use studio_reader::{read_region, read_regions, region_slant, Frame, PixelFormat, Region};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

#[derive(Clone, Copy)]
struct Style {
    lit: (u8, u8, u8),
    ghost: Option<(u8, u8, u8)>,
    bulbs: bool,
    slant: f32,
}

const RED: Style = Style { lit: (255, 40, 25), ghost: None, bulbs: false, slant: 0.0 };

const SEGS: [(char, u8); 10] = [
    ('0', 0b1111110),
    ('1', 0b0110000),
    ('2', 0b1101101),
    ('3', 0b1111001),
    ('4', 0b0110011),
    ('5', 0b1011011),
    ('6', 0b1011111),
    ('7', 0b1110000),
    ('8', 0b1111111),
    ('9', 0b1111011),
];

/// Segment rectangles for a digit of height h at (x, y): a b c d e f g.
fn segment_rects(x: f32, y: f32, h: f32) -> [(f32, f32, f32, f32); 7] {
    let w = 0.55 * h;
    let t = 0.13 * h;
    let gap = 0.03 * h;
    let half = h / 2.0;
    [
        (x + t * 0.5 + gap, y, w - t - 2.0 * gap, t),                          // a
        (x + w - t, y + t * 0.5 + gap, t, half - t * 0.5 - 2.0 * gap),         // b
        (x + w - t, y + half + gap, t, half - t * 0.5 - 2.0 * gap),            // c
        (x + t * 0.5 + gap, y + h - t, w - t - 2.0 * gap, t),                  // d
        (x, y + half + gap, t, half - t * 0.5 - 2.0 * gap),                    // e
        (x, y + t * 0.5 + gap, t, half - t * 0.5 - 2.0 * gap),                 // f
        (x + t * 0.5 + gap, y + half - t * 0.5, w - t - 2.0 * gap, t),         // g
    ]
}

fn fill_seg(pm: &mut Pixmap, r: (f32, f32, f32, f32), c: (u8, u8, u8), st: Style, origin_y: f32, h: f32) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(c.0, c.1, c.2, 255));
    paint.anti_alias = true;
    // Lean: rows higher up shift right.
    let k = st.slant.to_radians().tan();
    let t = Transform::from_row(1.0, 0.0, -k, 1.0, k * (origin_y + h), 0.0);
    if st.bulbs {
        let d = r.2.min(r.3);
        let along_x = r.2 > r.3;
        let len = if along_x { r.2 } else { r.3 };
        let n = ((len / (d * 1.05)).round() as usize).max(1);
        for i in 0..n {
            let f = (i as f32 + 0.5) / n as f32;
            let (cx, cy) = if along_x { (r.0 + f * r.2, r.1 + r.3 / 2.0) } else { (r.0 + r.2 / 2.0, r.1 + f * r.3) };
            if let Some(p) = PathBuilder::from_circle(cx, cy, d * 0.34) {
                pm.fill_path(&p, &paint, FillRule::Winding, t, None);
            }
        }
    } else if let Some(rect) = Rect::from_xywh(r.0, r.1, r.2, r.3) {
        pm.fill_rect(rect, &paint, t, None);
    }
}

/// Draw `text` (digits, ':' and '.') with digits `h` tall, left edge at x.
fn draw(pm: &mut Pixmap, text: &str, x: f32, y: f32, h: f32, st: Style) {
    let mut cx = x;
    for ch in text.chars() {
        match ch {
            ':' => {
                let d = 0.13 * h;
                for fy in [0.3, 0.7] {
                    fill_seg(pm, (cx + 0.06 * h, y + fy * h - d / 2.0, d, d), st.lit, st, y, h);
                }
                cx += 0.3 * h;
            }
            '.' => {
                let d = 0.13 * h;
                fill_seg(pm, (cx + 0.02 * h, y + h - d, d, d), st.lit, st, y, h);
                cx += 0.2 * h;
            }
            ' ' | '0'..='9' => {
                let bits = SEGS.iter().find(|(c, _)| *c == ch).map(|(_, b)| *b).unwrap_or(0);
                for (i, r) in segment_rects(cx, y, h).iter().enumerate() {
                    let on = bits & (1 << (6 - i)) != 0;
                    if on {
                        fill_seg(pm, *r, st.lit, st, y, h);
                    } else if let Some(g) = st.ghost {
                        fill_seg(pm, *r, g, st, y, h);
                    }
                }
                cx += 0.55 * h + 0.2 * h;
            }
            _ => {}
        }
    }
}

/// Box-blur, then add noise (a cheap camera).
fn camera(pm: &Pixmap, blur: usize, noise: u8, seed: u32) -> Vec<u8> {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let mut cur: Vec<f32> = pm.data().iter().map(|&v| v as f32).collect();
    if blur > 0 {
        for horizontal in [true, false] {
            let mut next = vec![0f32; cur.len()];
            for y in 0..h {
                for x in 0..w {
                    let (mut s, mut n) = ([0f32; 3], 0f32);
                    for d in 0..=2 * blur {
                        let (xx, yy) = if horizontal { (x as isize + d as isize - blur as isize, y as isize) } else { (x as isize, y as isize + d as isize - blur as isize) };
                        if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize {
                            continue;
                        }
                        let i = (yy as usize * w + xx as usize) * 4;
                        s[0] += cur[i];
                        s[1] += cur[i + 1];
                        s[2] += cur[i + 2];
                        n += 1.0;
                    }
                    let o = (y * w + x) * 4;
                    next[o..o + 3].copy_from_slice(&[s[0] / n, s[1] / n, s[2] / n]);
                }
            }
            cur = next;
        }
    }
    let mut out = vec![255u8; w * h * 4];
    let mut rng = seed;
    for (i, v) in cur.iter().enumerate() {
        if i % 4 == 3 {
            continue;
        }
        rng = rng.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let jitter = if noise > 0 { ((rng >> 16) % (noise as u32 * 2 + 1)) as f32 - noise as f32 } else { 0.0 };
        out[i] = (v + jitter).round().clamp(0.0, 255.0) as u8;
    }
    out
}

struct Board {
    data: Vec<u8>,
    w: usize,
    h: usize,
}

impl Board {
    fn new(items: &[(&str, f32, f32, f32, Style)], blur: usize, noise: u8) -> Board {
        Board::with_face((18, 18, 22), items, blur, noise)
    }

    fn with_face(face: (u8, u8, u8), items: &[(&str, f32, f32, f32, Style)], blur: usize, noise: u8) -> Board {
        let (w, h) = (1280usize, 720usize);
        let mut pm = Pixmap::new(w as u32, h as u32).unwrap();
        pm.fill(Color::from_rgba8(face.0, face.1, face.2, 255));
        for (text, x, y, size, st) in items {
            draw(&mut pm, text, *x, *y, *size, *st);
        }
        Board { data: camera(&pm, blur, noise, 7), w, h }
    }

    fn frame(&self) -> Frame<'_> {
        Frame { data: &self.data, width: self.w, height: self.h, stride: self.w * 4, format: PixelFormat::Rgba }
    }

    fn region(&self, px: (f32, f32, f32, f32), slant: f32) -> Region {
        Region { x: px.0 / self.w as f32, y: px.1 / self.h as f32, w: px.2 / self.w as f32, h: px.3 / self.h as f32, slant, ..Default::default() }
    }

    fn read(&self, px: (f32, f32, f32, f32), slant: f32) -> Option<String> {
        let r = self.region(px, slant);
        let read = read_region(&self.frame(), r).map(|r| r.text);
        if std::env::var_os("READER_DEBUG").is_some() {
            if let Some(g) = studio_reader::crop(&self.frame(), r.x, r.y, r.w, r.h, studio_reader::WORK_HEIGHT) {
                eprintln!("--- read {read:?}\n{}", studio_reader::Prepared::new(&g, slant).explain());
            }
        }
        read
    }

    fn read_all(&self, boxes: &[((f32, f32, f32, f32), f32)]) -> Vec<Option<String>> {
        let regions: Vec<Region> = boxes.iter().map(|(px, slant)| self.region(*px, *slant)).collect();
        read_regions(&self.frame(), &regions).into_iter().map(|r| r.map(|r| r.text)).collect()
    }
}

#[test]
fn every_digit_alone() {
    for (c, _) in SEGS {
        let s = c.to_string();
        let b = Board::new(&[(&s, 100.0, 100.0, 80.0, RED)], 1, 4);
        assert_eq!(b.read((90.0, 90.0, 80.0, 100.0), 0.0).as_deref(), Some(s.as_str()), "digit {c}");
    }
}

#[test]
fn a_full_led_board() {
    let b = Board::new(
        &[
            ("5:58", 400.0, 60.0, 120.0, RED),
            ("33", 80.0, 320.0, 110.0, RED),
            ("103", 900.0, 320.0, 110.0, RED),
            ("3", 610.0, 330.0, 70.0, RED),
            ("4", 120.0, 560.0, 60.0, RED),
            ("10", 1000.0, 560.0, 60.0, RED),
        ],
        2,
        6,
    );
    assert_eq!(b.read((385.0, 45.0, 380.0, 150.0), 0.0).as_deref(), Some("5:58"), "clock");
    assert_eq!(b.read((65.0, 305.0, 200.0, 140.0), 0.0).as_deref(), Some("33"), "home score");
    assert_eq!(b.read((885.0, 305.0, 270.0, 140.0), 0.0).as_deref(), Some("103"), "away score, three digits");
    assert_eq!(b.read((595.0, 315.0, 70.0, 100.0), 0.0).as_deref(), Some("3"), "period");
    assert_eq!(b.read((105.0, 545.0, 70.0, 90.0), 0.0).as_deref(), Some("4"), "fouls");
    assert_eq!(b.read((985.0, 545.0, 120.0, 90.0), 0.0).as_deref(), Some("10"), "a one next to a zero");
}

#[test]
fn ones_colons_points_and_blank_digits() {
    let b = Board::new(
        &[
            ("11", 80.0, 80.0, 100.0, RED),
            ("1:01", 400.0, 80.0, 100.0, RED),
            ("45.3", 800.0, 80.0, 100.0, RED),
            (" 7", 80.0, 400.0, 100.0, RED),
            ("12:00", 500.0, 400.0, 100.0, RED),
        ],
        1,
        4,
    );
    assert_eq!(b.read((60.0, 60.0, 190.0, 140.0), 0.0).as_deref(), Some("11"));
    assert_eq!(b.read((380.0, 60.0, 330.0, 140.0), 0.0).as_deref(), Some("1:01"));
    assert_eq!(b.read((780.0, 60.0, 300.0, 140.0), 0.0).as_deref(), Some("45.3"), "tenths under a minute");
    assert_eq!(b.read((60.0, 380.0, 190.0, 140.0), 0.0).as_deref(), Some("7"), "an unlit leading digit");
    assert_eq!(b.read((480.0, 380.0, 400.0, 140.0), 0.0).as_deref(), Some("12:00"));
}

#[test]
fn bulbs_ghosts_and_slant() {
    let amber_bulbs = Style { lit: (255, 175, 20), ghost: None, bulbs: true, slant: 0.0 };
    let ghosts = Style { lit: (255, 50, 30), ghost: Some((70, 14, 10)), bulbs: false, slant: 0.0 };
    let slanted = Style { slant: 8.0, ..RED };
    let b = Board::new(
        &[
            ("12:00", 80.0, 60.0, 120.0, amber_bulbs),
            ("68", 800.0, 60.0, 120.0, ghosts),
            ("29", 200.0, 400.0, 120.0, slanted),
            ("8:47", 650.0, 400.0, 120.0, Style { slant: 8.0, ghost: Some((60, 12, 8)), ..RED }),
        ],
        2,
        8,
    );
    assert_eq!(b.read((60.0, 45.0, 480.0, 150.0), 0.0).as_deref(), Some("12:00"), "bulb board");
    assert_eq!(b.read((785.0, 45.0, 230.0, 150.0), 0.0).as_deref(), Some("68"), "unlit segments still faintly visible");
    assert_eq!(b.read((180.0, 380.0, 260.0, 160.0), 8.0).as_deref(), Some("29"), "slanted digits");
    assert_eq!(b.read((630.0, 380.0, 400.0, 160.0), 8.0).as_deref(), Some("8:47"), "slanted clock with ghosts");
}

#[test]
fn nothing_lit_reads_blank() {
    let b = Board::new(&[("  ", 100.0, 100.0, 100.0, Style { ghost: Some((60, 12, 8)), ..RED })], 1, 4);
    assert_eq!(b.read((80.0, 80.0, 200.0, 140.0), 0.0).as_deref(), Some(""));
    let empty = Board::new(&[], 1, 4);
    assert_eq!(empty.read((80.0, 80.0, 200.0, 140.0), 0.0).as_deref(), Some(""));
}

#[test]
fn a_dark_shot_clock_beside_a_lit_board() {
    // Bright enough on its own to pass for lit, but far dimmer than the clock.
    let ghost_only = Style { ghost: Some((105, 20, 15)), ..RED };
    let b = Board::new(&[("5:58", 300.0, 80.0, 120.0, RED), ("  ", 500.0, 400.0, 120.0, ghost_only)], 2, 6);
    let clock = ((285.0, 65.0, 380.0, 150.0), 0.0);
    let shot = ((480.0, 385.0, 220.0, 150.0), 0.0);
    assert_eq!(b.read(shot.0, 0.0).as_deref(), Some("88"), "alone, the faint segments look lit");
    assert_eq!(b.read_all(&[clock, shot]), vec![Some("5:58".to_string()), Some(String::new())]);
}

#[test]
fn dark_digits_on_a_light_face() {
    let lcd = Style { lit: (25, 25, 28), ghost: Some((150, 154, 146)), bulbs: false, slant: 0.0 };
    let b = Board::with_face((178, 182, 172), &[("24", 100.0, 100.0, 120.0, lcd), ("4.2", 600.0, 100.0, 120.0, lcd)], 2, 5);
    assert_eq!(b.read((80.0, 85.0, 240.0, 150.0), 0.0).as_deref(), Some("24"));
    assert_eq!(b.read((580.0, 85.0, 260.0, 150.0), 0.0).as_deref(), Some("4.2"));
}

#[test]
fn finds_the_slant() {
    let b = Board::new(&[("29", 200.0, 200.0, 120.0, Style { slant: 9.0, ..RED }), ("47", 700.0, 200.0, 120.0, RED)], 2, 6);
    let f = b.frame();
    let slanted = region_slant(&f, 180.0 / 1280.0, 185.0 / 720.0, 260.0 / 1280.0, 150.0 / 720.0);
    assert!((slanted - 9.0).abs() <= 1.5, "found {slanted}");
    let upright = region_slant(&f, 680.0 / 1280.0, 185.0 / 720.0, 220.0 / 1280.0, 150.0 / 720.0);
    assert!(upright <= 1.0, "found {upright}");
}

/// Many boards at once: sizes from a distant camera to a close one, blur,
/// noise, colours, bulbs, faint unlit segments, slant and sloppy boxes.
#[test]
fn misreads_from_the_sweep() {
    let b = Board::new(&[("7:27", 100.0, 100.0, 64.0, Style { lit: (255, 40, 25), ghost: None, bulbs: false, slant: 0.0 })], 2, 0);
    let width = (0.75 * 3.0 + 0.3) * 64.0;
    assert_eq!(b.read((100.0 - 12.0, 100.0 - 10.0, width + 24.0, 84.0), 0.0).as_deref(), Some("7:27"));
    let bulbs = Style { lit: (255, 170, 20), ghost: None, bulbs: true, slant: 0.0 };
    let b = Board::new(&[("44", 100.0, 100.0, 110.0, bulbs)], 3, 10);
    assert_eq!(b.read((80.0, 85.0, 1.5 * 110.0 + 40.0, 140.0), 0.0).as_deref(), Some("44"));
}

#[test]
fn sweep() {
    // SWEEP_TRIALS and SWEEP_SEED run a bigger or different sweep.
    let trials: u32 = std::env::var("SWEEP_TRIALS").ok().and_then(|v| v.parse().ok()).unwrap_or(24);
    let mut seed: u32 = std::env::var("SWEEP_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(12345);
    let mut rnd = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 8) % n
    };
    let colours = [(255, 40, 25), (255, 170, 20), (240, 240, 230), (60, 255, 90)];
    let (mut total, mut wrong) = (0, Vec::new());
    for size in [28.0f32, 40.0, 64.0, 110.0, 170.0] {
        for trial in 0..trials {
            let lit = colours[rnd(4) as usize];
            let ghost = if rnd(3) == 0 { Some((lit.0 / 4, lit.1 / 4, lit.2 / 4)) } else { None };
            let slant = if rnd(3) == 0 { 7.0 } else { 0.0 };
            let st = Style { lit, ghost, bulbs: size >= 64.0 && rnd(3) == 0, slant };
            let text = match trial % 4 {
                0 => format!("{}:{:02}", rnd(12), rnd(60)),
                1 => format!("{}", rnd(150)),
                2 => format!("{}.{}", rnd(60), rnd(10)),
                _ => format!("{:>2}", rnd(30)),
            };
            let blur = (rnd(4) as f32 * size / 64.0).round() as usize;
            let noise = rnd(12) as u8;
            let b = Board::new(&[(&text, 100.0, 100.0, size, st)], blur, noise);
            // Room around the digits: anywhere from snug to generous.
            let width: f32 = text.chars().map(|c| match c { ':' => 0.3, '.' => 0.2, _ => 0.75 }).sum::<f32>() * size;
            let (mx, my) = ((0.1 + rnd(30) as f32 / 100.0) * size, (0.08 + rnd(25) as f32 / 100.0) * size);
            let lean = if slant > 0.0 { size * 0.13 } else { 0.0 };
            let read = b.read((100.0 - mx, 100.0 - my, width + 2.0 * mx + lean, size + 2.0 * my), slant);
            total += 1;
            if read.as_deref() != Some(text.trim()) {
                if std::env::var_os("SWEEP_DEBUG").is_some() {
                    let r = b.region((100.0 - mx, 100.0 - my, width + 2.0 * mx + lean, size + 2.0 * my), slant);
                    let g = studio_reader::crop(&b.frame(), r.x, r.y, r.w, r.h, studio_reader::WORK_HEIGHT).unwrap();
                    eprintln!("=== {text:?}\n{}", studio_reader::Prepared::new(&g, slant).explain());
                }
                wrong.push(format!("{text:?} at {size}px (blur {blur}, noise {noise}, slant {slant}, bulbs {}, ghosts {}) read {read:?}", st.bulbs, ghost.is_some()));
            }
        }
    }
    for w in &wrong {
        eprintln!("{w}");
    }
    assert!(wrong.is_empty(), "{} of {total} misread", wrong.len());
}

/// A board of LED dots that glows on camera, like a gym's scoreboard shot with
/// the exposure up: lit LEDs bloom past their segments and into the gaps
/// between digits, the unlit dots still show, and the hundreds one sits close
/// to the tens digit.
fn glowing_board(score: &str, h: f32, glow: usize, strength: f32) -> Board {
    let (w, ht) = (1280usize, 720usize);
    let mut pm = Pixmap::new(w as u32, ht as u32).unwrap();
    pm.fill(Color::from_rgba8(40, 30, 60, 255));
    let st = Style { lit: (255, 150, 140), ghost: Some((95, 45, 50)), bulbs: true, slant: 0.0 };
    let (x, y) = (200.0, 200.0);
    // Two full digits, right-aligned; a hundreds one (just segments b and c)
    // set 0.14 of the digit height left of the tens.
    let digits: Vec<char> = score.chars().collect();
    let (hundreds, rest) = if digits.len() == 3 { (digits[0] == '1', &digits[1..]) } else { (false, &digits[..]) };
    let tens_x = x + 0.25 * h;
    let r = segment_rects(tens_x - 0.14 * h - 0.55 * h, y, h);
    for (i, seg) in r.iter().enumerate() {
        let colour = if hundreds && (i == 1 || i == 2) {
            Some(st.lit)
        } else if i == 1 || i == 2 {
            st.ghost
        } else {
            None
        };
        if let Some(c) = colour {
            fill_seg(&mut pm, *seg, c, st, y, h);
        }
    }
    let two: String = if rest.len() == 1 { format!(" {}", rest[0]) } else { rest.iter().collect() };
    for (k, ch) in two.chars().enumerate() {
        draw(&mut pm, &ch.to_string(), tens_x + k as f32 * 0.75 * h, y, h, if ch == ' ' { Style { lit: st.ghost.unwrap(), ..st } } else { st });
        if ch == ' ' {
            draw(&mut pm, "8", tens_x + k as f32 * 0.75 * h, y, h, Style { lit: st.ghost.unwrap(), ..st });
        }
    }
    // The glow: a wide blur of the picture added back on top, saturating.
    let sharp = pm.data().to_vec();
    let halo = camera(&pm, glow, 0, 1);
    let mut data = vec![255u8; w * ht * 4];
    for i in 0..data.len() {
        if i % 4 == 3 {
            continue;
        }
        // Red glows most, as red LEDs do on camera.
        let k = if i % 4 == 0 { strength * 1.4 } else { strength * 0.35 };
        data[i] = (sharp[i] as f32 + (halo[i] as f32 - 40.0).max(0.0) * k).min(255.0) as u8;
    }
    // A little softness and noise from the camera.
    let mut soft = Pixmap::new(w as u32, ht as u32).unwrap();
    soft.data_mut().copy_from_slice(&data);
    Board { data: camera(&soft, 1, 6, 3), w, h: ht }
}

#[test]
fn glowing_leds_and_the_hundreds_one() {
    let h = 120.0;
    // The box: from left of the hundreds one to past the ones digit.
    let bx = (200.0 + 0.25 * h - 0.14 * h - 0.55 * h + 0.3 * h, 200.0 - 0.12 * h, 0.14 * h + 0.25 * h + 1.5 * h + 0.2 * h, 1.24 * h);
    let mut wrong = Vec::new();
    for (glow, strength) in [(0usize, 0.0f32), (6, 1.5), (10, 2.0), (14, 2.5)] {
        for score in ["0", "7", "10", "11", "47", "71", "88", "99", "100", "101", "107", "110", "111", "118", "120", "149", "171", "188", "199"] {
            let b = glowing_board(score, h, glow, strength);
            let read = b.read((bx.0, bx.1, bx.2, bx.3), 0.0);
            // Glow this strong can put a stray mark between the digits, which
            // the scoreboard's cleanup lets through (one stray mark in a score
            // is tolerated): only the digits have to be right.
            let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
            let right = if glow >= 14 { read.as_deref().map(digits).as_deref() == Some(score) } else { read.as_deref() == Some(score) };
            if !right {
                wrong.push(format!("{score} with glow {glow}x{strength} read {read:?}"));
            }
        }
    }
    for w in &wrong {
        eprintln!("{w}");
    }
    assert!(wrong.is_empty(), "{} misread", wrong.len());
}

#[test]
fn hand_set_clean_up() {
    use studio_reader::Tuning;
    // An LCD-style board: dark digits on a light face, read the right way
    // round when told to, whatever the picture suggests.
    let face = (205, 210, 200);
    let dark = Style { lit: (30, 30, 35), ghost: None, bulbs: false, slant: 0.0 };
    let b = Board::with_face(face, &[("47", 100.0, 100.0, 80.0, dark)], 1, 3);
    let px = (88.0, 90.0, 1.5 * 80.0 + 24.0, 100.0);
    let mut r = b.region(px, 0.0);
    r.tuning = Tuning { dark_digits: Some(true), ..Tuning::default() };
    assert_eq!(read_region(&b.frame(), r).map(|r| r.text).as_deref(), Some("47"));
    // Thinning pulls apart digits set so close that they touch.
    let tight = Board::new(&[("8", 100.0, 100.0, 80.0, RED), ("8", 100.0 + 0.58 * 80.0, 100.0, 80.0, RED)], 2, 0);
    let mut r = tight.region(px, 0.0);
    r.tuning = Tuning { erode: 2, ..Tuning::default() };
    assert_eq!(read_region(&tight.frame(), r).map(|r| r.text).as_deref(), Some("88"));
}

/// A dim red board (lit about 110, unlit segments about 45) and its box.
fn dim_board() -> (Board, (f32, f32, f32, f32)) {
    let dim = Style { lit: (110, 20, 15), ghost: Some((45, 12, 10)), bulbs: false, slant: 0.0 };
    (Board::new(&[("63", 100.0, 100.0, 80.0, dim)], 1, 2), (88.0, 90.0, 1.5 * 80.0 + 24.0, 100.0))
}

#[test]
fn black_and_white_levels_cut_where_they_are_set() {
    use studio_reader::Tuning;
    // As in Scoreboard OCR: lit starts halfway between the black level and
    // the white level, and nothing moves it.
    let (b, px) = dim_board();
    let read = |t: Tuning| {
        let mut r = b.region(px, 0.0);
        r.tuning = t;
        read_region(&b.frame(), r).map(|r| r.text)
    };
    let levels = |black, white| Tuning { levels: Some((black, white)), ..Tuning::default() };
    assert_eq!(read(levels(30, 120)).as_deref(), Some("63"), "cut at 75: the digits are lit, the unlit segments aren't");
    assert_eq!(read(levels(0, 255)).as_deref(), Some(""), "cut at 127: the dim digits are below it");
    assert_eq!(read(levels(150, 255)).as_deref(), Some(""), "a black level above the digits drops them");
    assert_eq!(read(levels(0, 60)).as_deref(), Some("88"), "cut at 30: the unlit segments count as lit too");
    // High contrast lifts the dim digits over the same cut.
    assert_eq!(read(Tuning { high_contrast: true, ..levels(0, 255) }).as_deref(), Some("63"));
    // The picture's pixels follow the same cut.
    let t = levels(30, 120);
    assert!(t.lit(80, 0) && !t.lit(70, 255), "lit from halfway (75) up, whatever the automatic cut");
    assert!(Tuning { dark_digits: Some(true), ..t }.lit(170, 0), "dark digits are turned round first");
    assert!(Tuning::default().lit(91, 90) && !Tuning::default().lit(90, 90), "automatic: the box's own cut");
}

#[test]
fn hand_set_levels_start_where_automatic_was() {
    use studio_reader::{auto_cuts, Tuning};
    let (b, px) = dim_board();
    let unlit = Board::new(&[("63", 100.0, 100.0, 80.0, Style { lit: (110, 20, 15), ..RED }), ("  ", 600.0, 100.0, 80.0, Style { ghost: Some((40, 10, 8)), ..RED })], 1, 2);
    let cut = auto_cuts(&b.frame(), &[b.region(px, 0.0)])[0].expect("a lit box has a cut");
    assert!((50..95).contains(&cut), "between the unlit segments (45) and the digits (110): {cut}");
    // Levels set either side of that cut read the same as automatic.
    let mut r = b.region(px, 0.0);
    r.tuning = Tuning { levels: Some((cut.saturating_sub(30), cut + 30)), ..Tuning::default() };
    assert_eq!(read_region(&b.frame(), r).map(|r| r.text).as_deref(), Some("63"));
    // High contrast's cut is given before the lift, the same as the levels.
    let lifted = auto_cuts(&b.frame(), &[Region { tuning: Tuning { high_contrast: true, ..Tuning::default() }, ..b.region(px, 0.0) }])[0].unwrap();
    assert!(lifted.abs_diff(cut) <= 20, "{lifted} against {cut}");
    // A box showing only unlit segments beside a lit one has no say.
    let cuts = auto_cuts(&unlit.frame(), &[unlit.region(px, 0.0), unlit.region((588.0, 90.0, 144.0, 100.0), 0.0)]);
    assert!(cuts[0].is_some() && cuts[1].is_none(), "{cuts:?}");
}

#[test]
fn pixel_connectivity_joins_bulbs_and_italic_straightens() {
    use studio_reader::Tuning;
    let bulbs = Style { lit: (255, 175, 20), ghost: None, bulbs: true, slant: 0.0 };
    let b = Board::new(&[("47", 100.0, 100.0, 120.0, bulbs)], 0, 2);
    let px = (85.0, 85.0, 230.0, 150.0);
    let lit_px = |t: Tuning| {
        let mut r = b.region(px, 0.0);
        r.tuning = t;
        studio_reader::view(&b.frame(), r).unwrap().px.iter().filter(|&&p| p == 255).count()
    };
    let hand = Tuning { levels: Some((60, 200)), ..Tuning::default() };
    // The reader already joins the bulbs of one segment; more connectivity
    // joins what's further apart.
    let (apart, joined) = (lit_px(hand), lit_px(Tuning { connect: 6, ..hand }));
    assert!(joined > apart, "joining fills the gaps between bulbs: {apart} then {joined}");
    let mut r = b.region(px, 0.0);
    r.tuning = Tuning { connect: 2, ..hand };
    assert_eq!(read_region(&b.frame(), r).map(|r| r.text).as_deref(), Some("47"));
    // Italic correction straightens a slanted board the box itself leaves upright.
    let slanted = Board::new(&[("29", 200.0, 200.0, 120.0, Style { slant: 9.0, ..RED })], 2, 6);
    let mut r = slanted.region((180.0, 185.0, 260.0, 150.0), 0.0);
    r.tuning = Tuning { italic: 9.0, ..Tuning::default() };
    assert_eq!(read_region(&slanted.frame(), r).map(|r| r.text).as_deref(), Some("29"));
}
