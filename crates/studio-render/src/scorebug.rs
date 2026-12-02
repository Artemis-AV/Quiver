//! The basketball scorebug, "Bold" style: logo tiles and name panels in team
//! colors, white score boxes, a charcoal period box and a black clock, with a
//! caption that slides up from behind the bar and fouls strips that drop down
//! below it. Laid out on a 1920x1080 stage and scaled to the feed.
//!
//! The bar is drawn into a cached picture whenever its content changes or a
//! part of it is animating; each frame then only places that picture, with
//! the wipe on and off air applied.

use crate::color::Rgb;
use crate::ease::{Bezier, Tween};
use crate::text::{colorize_blurred, draw_centered, draw_shadow, layout, squeeze, Shadow, Style, Weight};
use std::collections::HashMap;
use std::path::PathBuf;
use studio_core::scoreboard::{Display, Position};
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, IntRect, LinearGradient, Mask, Paint, PathBuilder, Pixmap, PixmapMut,
    PixmapPaint, Point, Rect, Shader, SpreadMode, Transform,
};

const BAR_W: f32 = 1376.0;
const BAR_H: f32 = 96.0;
const SHOT_W: f32 = 108.0;
const LOGO_W: f32 = 132.0;
const NAME_W: f32 = 264.0;
const SCORE_W: f32 = 120.0;
const TEAM_W: f32 = LOGO_W + NAME_W + SCORE_W;
const PERIOD_X: f32 = 2.0 * TEAM_W;
const PERIOD_W: f32 = 134.0;
const CLOCK_X: f32 = PERIOD_X + PERIOD_W;
const CLOCK_W: f32 = 210.0;
const CAPTION_H: f32 = 48.0;
const STRIP_H: f32 = 42.0;
const STRIP_W: f32 = NAME_W + SCORE_W;
const YELLOW: Rgb = Rgb(0xff, 0xc6, 0x29);

// What the cached picture covers around the bar, in stage units.
const LX0: f32 = -48.0;
const LX1: f32 = BAR_W + SHOT_W + 48.0;
const LY0: f32 = -CAPTION_H - 16.0;
const LY1: f32 = BAR_H + STRIP_H + 48.0;

const FLASH_SECS: f64 = 0.7;
const POP_SECS: f64 = 0.55;

struct Anim {
    wipe: Tween,
    opacity: Tween,
    caption: Tween,
    fouls: Tween,
    shot: Tween,
    flash: [Option<f64>; 2],
}

struct Cached {
    key: String,
    pixmap: Pixmap,
}

pub struct Scorebug {
    logo_dir: Option<PathBuf>,
    logos: HashMap<String, Option<Pixmap>>,
    d: Option<Display>,
    shot_text: String,
    a: Anim,
    cache: Option<Cached>,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Option<Rect> {
    Rect::from_xywh(x, y, w.max(0.0), h.max(0.0))
}

fn solid(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.color(1.0));
    p.anti_alias = true;
    p
}

fn vgradient(y0: f32, y1: f32, stops: &[(f32, Rgb)]) -> Paint<'static> {
    let stops = stops.iter().map(|(pos, c)| GradientStop::new(*pos, c.color(1.0))).collect();
    let shader = LinearGradient::new(Point::from_xy(0.0, y0), Point::from_xy(0.0, y1), stops, SpreadMode::Pad, Transform::identity())
        .unwrap_or(Shader::SolidColor(Color::BLACK));
    let mut p = Paint::default();
    p.shader = shader;
    p.anti_alias = true;
    p
}

fn fill(pm: &mut PixmapMut, r: Option<Rect>, paint: &Paint, t: Transform, mask: Option<&Mask>) {
    if let Some(r) = r {
        pm.fill_rect(r, paint, t, mask);
    }
}

fn clip_mask(w: u32, h: u32, rects: &[Rect], t: Transform) -> Option<Mask> {
    let mut m = Mask::new(w, h)?;
    for r in rects {
        let path = PathBuilder::from_rect(*r);
        m.fill_path(&path, FillRule::Winding, true, t);
    }
    Some(m)
}

fn number(s: &str) -> Option<f32> {
    s.trim().parse().ok()
}

impl Scorebug {
    pub fn new(logo_dir: Option<PathBuf>) -> Scorebug {
        Scorebug {
            logo_dir,
            logos: HashMap::new(),
            d: None,
            shot_text: String::new(),
            a: Anim {
                wipe: Tween::at(0.0),
                opacity: Tween::at(0.0),
                caption: Tween::at(0.0),
                fouls: Tween::at(0.0),
                shot: Tween::at(0.0),
                flash: [None, None],
            },
            cache: None,
        }
    }

    /// Forget loaded logos (a logo file was replaced).
    pub fn reload_logos(&mut self) {
        self.logos.clear();
        self.cache = None;
    }

    /// Show a new scoreboard state, starting any transitions it calls for.
    pub fn set(&mut self, d: &Display, now: f64) {
        let first = self.d.is_none();
        let a = &mut self.a;
        let on = if d.visible { 1.0 } else { 0.0 };
        if first || (a.wipe.target() - on).abs() > 0.5 {
            if d.visible {
                a.wipe.go(1.0, now, 0.6, 0.0, Bezier::ARRIVE);
                a.opacity.go(1.0, now, 0.12, 0.0, Bezier::LINEAR);
            } else {
                a.wipe.go(0.0, now, 0.55, 0.0, Bezier::LEAVE);
                a.opacity.go(0.0, now, 0.2, 0.35, Bezier::LINEAR);
            }
        }
        let cap = if d.show_caption { 1.0 } else { 0.0 };
        let fouls = if d.show_fouls { 1.0 } else { 0.0 };
        let shot = if d.shot_clock.is_empty() { 0.0 } else { 1.0 };
        if first {
            a.caption.set(cap);
            a.fouls.set(fouls);
            a.shot.set(shot);
        } else {
            if d.show_caption {
                a.caption.go(1.0, now, 0.5, 0.1, Bezier::ARRIVE);
            } else {
                a.caption.go(0.0, now, 0.45, 0.0, Bezier::LEAVE);
            }
            if d.show_fouls {
                a.fouls.go(1.0, now, 0.45, 0.1, Bezier::ARRIVE);
            } else {
                a.fouls.go(0.0, now, 0.4, 0.0, Bezier::LEAVE);
            }
            a.shot.go(shot, now, 0.35, 0.0, Bezier::ARRIVE);
        }
        if !d.shot_clock.is_empty() {
            self.shot_text = d.shot_clock.clone();
        }
        if let Some(prev) = &self.d {
            for (i, (before, after)) in [(&prev.home.score, &d.home.score), (&prev.away.score, &d.away.score)].into_iter().enumerate() {
                if let (Some(b), Some(n)) = (number(before), number(after)) {
                    if n > b {
                        self.a.flash[i] = Some(now);
                    }
                }
            }
        }
        self.d = Some(d.clone());
    }

    /// Is anything moving (so frames differ even without a new state)?
    pub fn animating(&self, now: f64) -> bool {
        let a = &self.a;
        a.wipe.moving(now)
            || a.opacity.moving(now)
            || a.caption.moving(now)
            || a.fouls.moving(now)
            || a.shot.moving(now)
            || a.flash.iter().flatten().any(|t| now - t < FLASH_SECS)
    }

    /// Draw onto a feed frame (any size; the 1920x1080 stage is fitted to it).
    pub fn draw(&mut self, frame: &mut PixmapMut, now: f64) {
        let Some(d) = self.d.clone() else { return };
        let wipe = self.a.wipe.value(now) as f32;
        let opacity = self.a.opacity.value(now) as f32;
        if wipe <= 0.0 || opacity <= 0.0 {
            return;
        }
        let (fw, fh) = (frame.width() as f32, frame.height() as f32);
        let k = (fw / 1920.0).min(fh / 1080.0);
        let (ox, oy) = ((fw - 1920.0 * k) / 2.0, (fh - 1080.0 * k) / 2.0);
        let s = k * d.layout.scale as f32 / 100.0;
        let top = match d.layout.position {
            Position::Bottom => 920.0,
            Position::Top => 112.0,
            Position::Center => 492.0,
        };
        // The bar scales about its middle (CSS transform-origin), then moves by the offsets.
        let ax = ox + k * (960.0 + d.layout.offset_x as f32) - s * (BAR_W / 2.0);
        let ay = oy + k * (top + BAR_H / 2.0 + d.layout.offset_y as f32) - s * (BAR_H / 2.0);
        let (px, py) = (ax + s * LX0, ay + s * LY0);
        let (ix, iy) = (px.floor(), py.floor());
        let (fx, fy) = (px - ix, py - iy);

        let cap = self.a.caption.value(now) as f32;
        let fouls = self.a.fouls.value(now) as f32;
        let shot = self.a.shot.value(now) as f32;
        let flash = self.a.flash.map(|t| t.map(|t| (now - t) as f32).filter(|p| *p < FLASH_SECS as f32));
        let key = format!(
            "{:?}|{}|{s:.4}|{fx:.3}|{fy:.3}|{cap:.4}|{fouls:.4}|{shot:.4}|{:?}",
            (&d.home, &d.away, &d.period, &d.clock, &d.caption, d.show_caption, d.show_fouls),
            self.shot_text,
            flash.map(|f| f.map(|p| (p * 1000.0).round() as i32)),
        );
        if self.cache.as_ref().map(|c| c.key != key).unwrap_or(true) {
            if let Some(pixmap) = self.render(&d, s, fx, fy, cap, fouls, shot, flash) {
                self.cache = Some(Cached { key, pixmap });
            }
        }
        let Some(cache) = &self.cache else { return };
        let pm = &cache.pixmap;

        // The wipe: a window opening from the middle of the bar.
        let w_bug = BAR_W + SHOT_W * shot;
        let inset = 0.5 * w_bug + (-200.0 - 0.5 * w_bug) * wipe;
        let (l, r) = (inset, w_bug - inset);
        if r <= l {
            return;
        }
        let c0 = ((ax + s * l) - ix).round().clamp(0.0, pm.width() as f32) as u32;
        let c1 = ((ax + s * r) - ix).round().clamp(0.0, pm.width() as f32) as u32;
        if c1 <= c0 {
            return;
        }
        let paint = PixmapPaint { opacity, ..PixmapPaint::default() };
        if c0 == 0 && c1 == pm.width() {
            frame.draw_pixmap(ix as i32, iy as i32, pm.as_ref(), &paint, Transform::identity(), None);
        } else if let Some(part) = pm.clone_rect(IntRect::from_xywh(c0 as i32, 0, c1 - c0, pm.height()).unwrap()) {
            frame.draw_pixmap(ix as i32 + c0 as i32, iy as i32, part.as_ref(), &paint, Transform::identity(), None);
        }
    }

    fn logo(&mut self, name: &str) -> Option<&Pixmap> {
        if name.is_empty() {
            return None;
        }
        if !self.logos.contains_key(name) {
            let loaded = self.logo_dir.as_ref().and_then(|dir| load_logo(&dir.join(name)));
            self.logos.insert(name.to_string(), loaded);
        }
        self.logos.get(name).and_then(|l| l.as_ref())
    }

    #[allow(clippy::too_many_arguments)]
    fn render(&mut self, d: &Display, s: f32, fx: f32, fy: f32, cap: f32, fouls: f32, shot: f32, flash: [Option<f32>; 2]) -> Option<Pixmap> {
        let w = ((LX1 - LX0) * s).ceil() as u32 + 2;
        let h = ((LY1 - LY0) * s).ceil() as u32 + 2;
        let mut pixmap = Pixmap::new(w, h)?;
        let t = Transform::from_row(s, 0.0, 0.0, s, fx - LX0 * s, fy - LY0 * s);
        {
            let mut pm = pixmap.as_mut();
            let pm = &mut pm;
            if cap > 0.0 && !d.caption.is_empty() {
                draw_caption(pm, &d.caption, cap, t, w, h);
            }
            let bar_w = BAR_W + SHOT_W * shot;
            if let Some(r) = rect(0.0, 0.0, bar_w, BAR_H) {
                let shadow = Shadow { dx: 0.0, dy: 6.0, blur: 18.0, color: Rgb::BLACK, alpha: 0.35 };
                draw_shadow(pm, &PathBuilder::from_rect(r), t, shadow);
            }
            if fouls > 0.0 {
                draw_strips(pm, d, fouls, t, w, h);
            }
        }
        for (i, team) in [&d.home, &d.away].into_iter().enumerate() {
            let x0 = i as f32 * TEAM_W;
            let c = Rgb::hex(&team.color).unwrap_or(Rgb(0x66, 0x66, 0x66));
            let ink = c.ink();
            let mut pm = pixmap.as_mut();
            fill(&mut pm, rect(x0, 0.0, LOGO_W, BAR_H), &solid(c.mix(Rgb::BLACK, 0.68)), t, None);
            drop(pm);
            let logo = self.logo(&team.logo).cloned();
            let mut pm = pixmap.as_mut();
            match logo {
                Some(img) => draw_logo(&mut pm, &img, x0, t),
                None => {
                    let mono: String = team.name.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                    let st = Style::new(Weight::Black, 64.0);
                    let line = layout(&mono, st);
                    let sh = Shadow { dx: 0.0, dy: 2.0, blur: 3.0, color: Rgb::BLACK, alpha: 0.3 };
                    draw_centered(&mut pm, &line, x0 + LOGO_W / 2.0, (BAR_H - 64.0) / 2.0 + st.baseline(), 1.0, ink.color(0.9), Some(sh), t);
                }
            }
            // Name panel.
            let nx = x0 + LOGO_W;
            let g = vgradient(
                0.0,
                BAR_H,
                &[
                    (0.0, c.mix(Rgb::WHITE, 0.62)),
                    (0.03, c.mix(Rgb::WHITE, 0.88)),
                    (0.09, c),
                    (0.82, c),
                    (0.95, c.mix(Rgb::BLACK, 0.82)),
                    (1.0, c.mix(Rgb::BLACK, 0.52)),
                ],
            );
            fill(&mut pm, rect(nx, 0.0, NAME_W, BAR_H), &g, t, None);
            let st = Style::new(Weight::Bold, 64.0).spacing(-0.005);
            let line = layout(&team.name.to_uppercase(), st);
            let sx = squeeze(line.width, NAME_W - 28.0);
            let sh = Shadow { dx: 0.0, dy: 2.0, blur: 2.0, color: Rgb::BLACK, alpha: 0.28 };
            draw_centered(&mut pm, &line, nx + NAME_W / 2.0, (BAR_H - 64.0) / 2.0 + st.baseline(), sx, ink.color(1.0), Some(sh), t);
            // Score box.
            draw_score(&mut pm, &team.score, x0 + LOGO_W + NAME_W, flash[i], t, w, h);
        }
        let mut pm = pixmap.as_mut();
        // Period.
        let g = vgradient(
            0.0,
            BAR_H,
            &[(0.0, Rgb(0x2a, 0x2a, 0x2a)), (0.04, Rgb(0x2d, 0x2f, 0x2c)), (0.94, Rgb(0x2d, 0x2f, 0x2c)), (1.0, Rgb(0x31, 0x33, 0x30))],
        );
        fill(&mut pm, rect(PERIOD_X, 0.0, PERIOD_W, BAR_H), &g, t, None);
        let st = Style::new(Weight::Bold, 58.0);
        let line = layout(&d.period, st);
        let sx = squeeze(line.width, PERIOD_W - 16.0);
        draw_centered(&mut pm, &line, PERIOD_X + PERIOD_W / 2.0, (BAR_H - 58.0) / 2.0 + st.baseline(), sx, Rgb(0xeb, 0xeb, 0xeb).color(1.0), None, t);
        // Clock.
        fill(&mut pm, rect(CLOCK_X, 0.0, CLOCK_W, BAR_H), &solid(Rgb(0x0a, 0x0a, 0x0a)), t, None);
        let st = Style::new(Weight::ExtraBold, 60.0).spacing(-0.01).tabular();
        let line = layout(&d.clock, st);
        draw_centered(&mut pm, &line, CLOCK_X + CLOCK_W / 2.0, (BAR_H - 60.0) / 2.0 + st.baseline(), 1.0, Rgb::WHITE.color(1.0), None, t);
        // Shot clock, growing out to the right.
        if shot > 0.0 {
            let sw = SHOT_W * shot;
            let sx0 = BAR_W;
            fill(&mut pm, rect(sx0, 0.0, sw, BAR_H), &solid(Rgb(0x16, 0x16, 0x16)), t, None);
            fill(&mut pm, rect(sx0, 0.0, 3.0f32.min(sw), BAR_H), &solid(Rgb::BLACK), t, None);
            let low = number(&self.shot_text).map(|v| v <= 5.0).unwrap_or(false);
            let color = if low { Rgb(0xff, 0x4a, 0x3d) } else { YELLOW };
            let st = Style::new(Weight::ExtraBold, 58.0).tabular();
            let line = layout(&self.shot_text, st);
            if let Some(r) = rect(sx0, 0.0, sw, BAR_H) {
                let mask = clip_mask(w, h, &[r], t);
                draw_text_masked(&mut pm, &line, sx0 + sw / 2.0, (BAR_H - 58.0) / 2.0 + st.baseline(), color, t, mask.as_ref());
            }
        }
        Some(pixmap)
    }
}

fn draw_text_masked(pm: &mut PixmapMut, line: &crate::text::Line, cx: f32, y: f32, color: Rgb, t: Transform, mask: Option<&Mask>) {
    let Some(path) = &line.path else { return };
    let mut paint = Paint::default();
    paint.set_color(color.color(1.0));
    paint.anti_alias = true;
    pm.fill_path(path, &paint, FillRule::Winding, t.pre_translate(cx - line.width / 2.0, y), mask);
}

fn draw_caption(pm: &mut PixmapMut, caption: &str, p: f32, t: Transform, w: u32, h: u32) {
    let st = Style::new(Weight::Bold, 34.0).spacing(0.02);
    let line = layout(&caption.to_uppercase(), st);
    let cw = line.width + 48.0;
    let x = LOGO_W;
    // Slides up from behind the bar: hidden at y = 0, in place at y = -48.
    let y = -CAPTION_H * p;
    let Some(wrap) = rect(x, -CAPTION_H, cw, CAPTION_H) else { return };
    let mask = clip_mask(w, h, &[wrap], t);
    let g = vgradient(y, y + CAPTION_H, &[(0.0, Rgb::WHITE), (0.55, Rgb(0xf1, 0xf1, 0xf1)), (1.0, Rgb(0xdd, 0xdd, 0xdd))]);
    fill(pm, rect(x, y, cw, CAPTION_H), &g, t, mask.as_ref());
    if let Some(path) = &line.path {
        let mut paint = Paint::default();
        paint.set_color(Rgb(0x0a, 0x0a, 0x0a).color(1.0));
        paint.anti_alias = true;
        pm.fill_path(path, &paint, FillRule::Winding, t.pre_translate(x + 24.0, y + (CAPTION_H - 34.0) / 2.0 + st.baseline()), mask.as_ref());
    }
}

fn draw_strips(pm: &mut PixmapMut, d: &Display, p: f32, t: Transform, w: u32, h: u32) {
    let wraps: Vec<Rect> = (0..2).filter_map(|i| rect(i as f32 * TEAM_W + LOGO_W, BAR_H, STRIP_W, STRIP_H)).collect();
    let mask = clip_mask(w, h, &wraps, t);
    // Drops down from behind the bar.
    let y = BAR_H - STRIP_H * (1.0 - p);
    for (i, team) in [&d.home, &d.away].into_iter().enumerate() {
        let x = i as f32 * TEAM_W + LOGO_W;
        let c = Rgb::hex(&team.color).unwrap_or(Rgb(0x66, 0x66, 0x66));
        let g = vgradient(y, y + STRIP_H, &[(0.0, c.mix(Rgb::BLACK, 0.45)), (1.0, c.mix(Rgb::BLACK, 0.6))]);
        fill(pm, rect(x, y, STRIP_W, STRIP_H), &g, t, mask.as_ref());
        let label = Style::new(Weight::Bold, 27.0).spacing(0.04);
        let base = y + (STRIP_H - 27.0) / 2.0 + label.baseline();
        let fouls_word = layout("FOULS ", label);
        let mut paint = Paint::default();
        paint.set_color(Rgb::WHITE.color(1.0));
        paint.anti_alias = true;
        if let Some(path) = &fouls_word.path {
            pm.fill_path(path, &paint, FillRule::Winding, t.pre_translate(x + 18.0, base), mask.as_ref());
        }
        let n = layout(&team.fouls, Style::new(Weight::ExtraBold, 27.0).spacing(0.04).tabular());
        if let Some(path) = &n.path {
            pm.fill_path(path, &paint, FillRule::Winding, t.pre_translate(x + 18.0 + fouls_word.width + 10.0, base), mask.as_ref());
        }
        if team.bonus {
            let bst = Style::new(Weight::Bold, 22.0).spacing(0.06);
            let word = layout("BONUS", bst);
            let bw = word.width + 20.0;
            let bh = 22.0 + 7.0;
            let bx = x + STRIP_W - 18.0 - bw;
            let by = y + (STRIP_H - bh) / 2.0;
            if let Some(r) = rect(bx, by, bw, bh) {
                if let Some(path) = rounded(r, 3.0) {
                    pm.fill_path(&path, &solid(YELLOW), FillRule::Winding, t, mask.as_ref());
                }
            }
            if let Some(path) = &word.path {
                let mut ink = Paint::default();
                ink.set_color(Rgb(0x11, 0x11, 0x11).color(1.0));
                ink.anti_alias = true;
                pm.fill_path(path, &ink, FillRule::Winding, t.pre_translate(bx + 10.0, by + 4.0 + bst.baseline()), mask.as_ref());
            }
        }
    }
}

fn rounded(r: Rect, radius: f32) -> Option<tiny_skia::Path> {
    let (x, y, w, h) = (r.left(), r.top(), r.width(), r.height());
    let rr = radius.min(w / 2.0).min(h / 2.0);
    let k = 0.5523 * rr;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rr, y);
    pb.line_to(x + w - rr, y);
    pb.cubic_to(x + w - rr + k, y, x + w, y + rr - k, x + w, y + rr);
    pb.line_to(x + w, y + h - rr);
    pb.cubic_to(x + w, y + h - rr + k, x + w - rr + k, y + h, x + w - rr, y + h);
    pb.line_to(x + rr, y + h);
    pb.cubic_to(x + rr - k, y + h, x, y + h - rr + k, x, y + h - rr);
    pb.line_to(x, y + rr);
    pb.cubic_to(x, y + rr - k, x + rr - k, y, x + rr, y);
    pb.close();
    pb.finish()
}

fn draw_score(pm: &mut PixmapMut, score: &str, x: f32, flash: Option<f32>, t: Transform, w: u32, h: u32) {
    let g = vgradient(
        0.0,
        BAR_H,
        &[
            (0.0, Rgb(0xe9, 0xe9, 0xe9)),
            (0.05, Rgb(0xcb, 0xcb, 0xcb)),
            (0.18, Rgb(0xd4, 0xd4, 0xd4)),
            (0.34, Rgb(0xe2, 0xe2, 0xe2)),
            (0.50, Rgb(0xf2, 0xf2, 0xf2)),
            (0.62, Rgb(0xfa, 0xfa, 0xfa)),
            (0.74, Rgb(0xec, 0xec, 0xec)),
            (0.84, Rgb(0xde, 0xde, 0xde)),
            (0.94, Rgb(0xcf, 0xcf, 0xcf)),
            (1.0, Rgb(0x95, 0x95, 0x95)),
        ],
    );
    fill(pm, rect(x, 0.0, SCORE_W, BAR_H), &g, t, None);
    let size = if score.chars().count() >= 3 { 68.0 } else { 82.0 };
    let st = Style::new(Weight::ExtraBold, size).spacing(-0.02).tabular();
    let line = layout(score, st);
    let cx = x + SCORE_W / 2.0;
    // A point scored: the number pops in.
    let pop = match flash {
        Some(p) if (p as f64) < POP_SECS => 0.6 + 0.4 * Bezier::POP.ease(p as f64 / POP_SECS) as f32,
        _ => 1.0,
    };
    let tt = t.pre_translate(cx, BAR_H / 2.0).pre_scale(pop, pop).pre_translate(-cx, -BAR_H / 2.0);
    let mask = rect(x, 0.0, SCORE_W, BAR_H).and_then(|r| clip_mask(w, h, &[r], t));
    draw_text_masked(pm, &line, cx, (BAR_H - size) / 2.0 + st.baseline(), Rgb::BLACK, tt, mask.as_ref());
    // ...and a sheen sweeps across.
    if let Some(p) = flash {
        let e = Bezier::EASE_OUT.ease((p as f64 / FLASH_SECS).min(1.0)) as f32;
        let shift = (-1.2 + 2.4 * e) * SCORE_W;
        let (sin, cos) = (100f32.to_radians().sin(), 100f32.to_radians().cos());
        let half = (SCORE_W * sin.abs() + BAR_H * cos.abs()) / 2.0;
        let (mx, my) = (cx + shift, BAR_H / 2.0);
        let start = Point::from_xy(mx - half * sin, my + half * cos);
        let end = Point::from_xy(mx + half * sin, my - half * cos);
        let clear = Color::from_rgba8(255, 255, 255, 0);
        let stops = vec![
            GradientStop::new(0.2, clear),
            GradientStop::new(0.5, Color::from_rgba8(255, 255, 255, 242)),
            GradientStop::new(0.8, clear),
        ];
        if let Some(shader) = LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity()) {
            let mut paint = Paint::default();
            paint.shader = shader;
            fill(pm, rect(x, 0.0, SCORE_W, BAR_H), &paint, t, None);
        }
    }
}

fn draw_logo(pm: &mut PixmapMut, img: &Pixmap, tile_x: f32, t: Transform) {
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let f = (116.0 / iw).min(86.0 / ih);
    let (w, h) = (iw * f, ih * f);
    let place = t.pre_translate(tile_x + (LOGO_W - w) / 2.0, (BAR_H - h) / 2.0).pre_scale(f, f);
    let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
    // A soft drop shadow first.
    let scale = t.sx;
    let pad = (4.5 * scale).ceil() + 2.0;
    let (x0, y0) = ((t.tx + (tile_x + (LOGO_W - w) / 2.0) * scale - pad).floor(), (t.ty + ((BAR_H - h) / 2.0 + 2.0) * scale - pad).floor());
    if let Some(mut tmp) = Pixmap::new((w * scale + pad * 2.0).ceil() as u32 + 2, (h * scale + pad * 2.0).ceil() as u32 + 2) {
        let shifted = place.post_translate(-x0, -y0 + 2.0 * scale);
        tmp.draw_pixmap(0, 0, img.as_ref(), &paint, shifted, None);
        colorize_blurred(&mut tmp, 1.5 * scale, Rgb::BLACK, 0.35);
        pm.draw_pixmap(x0 as i32, y0 as i32, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    pm.draw_pixmap(0, 0, img.as_ref(), &paint, place, None);
}

/// Load a team logo, scaled down if it's large, as a premultiplied pixmap.
pub fn load_logo(path: &std::path::Path) -> Option<Pixmap> {
    let img = match image::open(path) {
        Ok(i) => i,
        Err(e) => {
            log::warn!("logo {}: {e}", path.display());
            return None;
        }
    };
    let img = if img.width() > 512 || img.height() > 512 { img.resize(512, 512, image::imageops::FilterType::Lanczos3) } else { img };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut data = rgba.into_raw();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::scoreboard::{Action, ScoreboardConfig, Side};
    use studio_core::Scoreboard;

    pub(crate) fn sample() -> Display {
        let mut cfg = ScoreboardConfig::default();
        cfg.teams.home.name = "Hornets".into();
        cfg.teams.away.name = "Tigers".into();
        cfg.manual.home_score = 33;
        cfg.manual.away_score = 59;
        cfg.manual.clock = "5:58".into();
        cfg.manual.period = "3rd".into();
        cfg.manual.shot_clock = "14".into();
        cfg.show.bug = true;
        Scoreboard::new(cfg).display(0)
    }

    fn px(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = p.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn draws_the_bar_in_place_after_the_wipe() {
        let mut bug = Scorebug::new(None);
        let d = sample();
        bug.set(&d, 0.0);
        let mut frame = Pixmap::new(1920, 1080).unwrap();
        bug.draw(&mut frame.as_mut(), 0.0);
        assert_eq!(px(&frame, 960, 968)[3], 0, "nothing at the very start of the wipe");
        bug.draw(&mut frame.as_mut(), 2.0);
        // Bar at x 272..1648 (+ shot clock), y 920..1016.
        assert_eq!(px(&frame, 100, 968)[3], 0, "transparent left of the bar");
        let clock = px(&frame, 272 + 1166 + 8, 925);
        assert!(clock[3] == 255 && clock[0] < 20, "clock box is black: {clock:?}");
        let score = px(&frame, 272 + 396 + 4, 968);
        assert!(score[0] > 200 && score[3] == 255, "score box is light: {score:?}");
        let name = px(&frame, 272 + 140, 968);
        assert!(name[3] == 255 && name[0] > 100 && name[2] > 120, "home name panel is purple: {name:?}");
        assert!(!bug.animating(2.0));
    }

    #[test]
    fn goes_off_air_and_reacts_to_scores() {
        let mut bug = Scorebug::new(None);
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        sb.act(&Action::OnAir { on: true }, 0).unwrap();
        bug.set(&sb.display(0), 0.0);
        sb.act(&Action::Score { team: Side::Home, delta: 2 }, 0).unwrap();
        bug.set(&sb.display(0), 5.0);
        assert!(bug.animating(5.1), "the score flashes");
        sb.act(&Action::OnAir { on: false }, 0).unwrap();
        bug.set(&sb.display(0), 10.0);
        let mut frame = Pixmap::new(1280, 720).unwrap();
        bug.draw(&mut frame.as_mut(), 11.0);
        assert!(frame.data().chunks_exact(4).all(|p| p[3] == 0), "off air: nothing drawn");
    }
}
