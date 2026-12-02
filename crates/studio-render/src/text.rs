//! Text for the scorebug: Roboto, shaped with kerning (and tabular digits
//! where numbers shouldn't jiggle), drawn as vector outlines.

use crate::blur::blur;
use crate::color::Rgb;
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder, Tag};
use std::sync::OnceLock;
use tiny_skia::{Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Transform};

static BOLD: &[u8] = include_bytes!("../fonts/Roboto-700Bold.ttf");
static EXTRA_BOLD: &[u8] = include_bytes!("../fonts/Roboto-800ExtraBold.ttf");
static BLACK: &[u8] = include_bytes!("../fonts/Roboto-900Black.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Bold,
    ExtraBold,
    Black,
}

struct Fonts {
    faces: [rustybuzz::Face<'static>; 3],
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| Fonts {
        faces: [BOLD, EXTRA_BOLD, BLACK].map(|data| rustybuzz::Face::from_slice(data, 0).expect("bundled font")),
    })
}

fn face(w: Weight) -> &'static rustybuzz::Face<'static> {
    &fonts().faces[w as usize]
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub weight: Weight,
    /// Pixels (in stage units).
    pub size: f32,
    /// Extra space after each character, in em (CSS letter-spacing).
    pub spacing: f32,
    /// Digits all the same width (CSS tabular-nums).
    pub tabular: bool,
}

impl Style {
    pub fn new(weight: Weight, size: f32) -> Style {
        Style { weight, size, spacing: 0.0, tabular: false }
    }
    pub fn spacing(mut self, em: f32) -> Style {
        self.spacing = em;
        self
    }
    pub fn tabular(mut self) -> Style {
        self.tabular = true;
        self
    }

    /// Distance from the top of a one-line box (CSS line-height: 1) to the baseline.
    pub fn baseline(&self) -> f32 {
        let f = face(self.weight);
        let upem = f.units_per_em() as f32;
        let a = f.ascender() as f32 / upem * self.size;
        let d = -(f.descender() as f32) / upem * self.size;
        (self.size - (a + d)) / 2.0 + a
    }
}

/// A line of text laid out from x = 0, with its baseline at y = 0.
pub struct Line {
    pub path: Option<Path>,
    pub width: f32,
}

struct Outline<'a> {
    pb: &'a mut PathBuilder,
    k: f32,
    x: f32,
    y: f32,
}

impl OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(self.x + x * self.k, self.y - y * self.k);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(self.x + x * self.k, self.y - y * self.k);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.pb.quad_to(self.x + x1 * self.k, self.y - y1 * self.k, self.x + x * self.k, self.y - y * self.k);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            self.x + x1 * self.k,
            self.y - y1 * self.k,
            self.x + x2 * self.k,
            self.y - y2 * self.k,
            self.x + x * self.k,
            self.y - y * self.k,
        );
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

pub fn layout(text: &str, style: Style) -> Line {
    let f = face(style.weight);
    let k = style.size / f.units_per_em() as f32;
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(text);
    let mut features = vec![];
    if style.tabular {
        features.push(rustybuzz::Feature::new(Tag::from_bytes(b"tnum"), 1, ..));
    }
    let shaped = rustybuzz::shape(f, &features, buf);
    let spacing = style.spacing * style.size;
    let mut pb = PathBuilder::new();
    let mut pen = 0.0f32;
    for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
        let mut o = Outline { pb: &mut pb, k, x: pen + pos.x_offset as f32 * k, y: -(pos.y_offset as f32) * k };
        f.outline_glyph(GlyphId(info.glyph_id as u16), &mut o);
        pen += pos.x_advance as f32 * k + spacing;
    }
    Line { path: pb.finish(), width: pen.max(0.0) }
}

/// A soft shadow under text or a shape (CSS text-shadow / box-shadow).
#[derive(Clone, Copy, Debug)]
pub struct Shadow {
    pub dx: f32,
    pub dy: f32,
    /// CSS blur radius, in stage units.
    pub blur: f32,
    pub color: Rgb,
    pub alpha: f32,
}

/// Fill `path` (already in pixmap coordinates via `t`) as a blurred shadow.
pub fn draw_shadow(pm: &mut PixmapMut, path: &Path, t: Transform, sh: Shadow) {
    let scale = t.sx.abs().max(t.sy.abs()).max(1e-3);
    let sigma = sh.blur / 2.0 * scale;
    let Some(b) = path.clone().transform(t).map(|p| p.bounds()) else { return };
    let pad = (sigma * 3.0).ceil() + 2.0;
    let x0 = (b.left() + sh.dx * scale - pad).floor();
    let y0 = (b.top() + sh.dy * scale - pad).floor();
    let w = (b.width() + pad * 2.0).ceil() as u32 + 2;
    let h = (b.height() + pad * 2.0).ceil() as u32 + 2;
    let Some(mut tmp) = Pixmap::new(w, h) else { return };
    let mut paint = Paint::default();
    paint.set_color_rgba8(0, 0, 0, 255);
    paint.anti_alias = true;
    let shift = Transform::from_translate(sh.dx * scale - x0, sh.dy * scale - y0);
    tmp.fill_path(path, &paint, tiny_skia::FillRule::Winding, t.post_concat(shift), None);
    colorize_blurred(&mut tmp, sigma, sh.color, sh.alpha);
    pm.draw_pixmap(x0 as i32, y0 as i32, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// Turn a pixmap's alpha into a blurred, colored shadow, in place.
pub fn colorize_blurred(tmp: &mut Pixmap, sigma: f32, color: Rgb, alpha: f32) {
    let (w, h) = (tmp.width() as usize, tmp.height() as usize);
    let mut a: Vec<u8> = tmp.data().chunks_exact(4).map(|p| p[3]).collect();
    blur(&mut a, w, h, sigma);
    for (px, &av) in tmp.data_mut().chunks_exact_mut(4).zip(a.iter()) {
        let fa = av as f32 / 255.0 * alpha;
        px[0] = (color.0 as f32 * fa).round() as u8;
        px[1] = (color.1 as f32 * fa).round() as u8;
        px[2] = (color.2 as f32 * fa).round() as u8;
        px[3] = (fa * 255.0).round() as u8;
    }
}

/// Draw a line of text centered on `cx`, baseline at `y` (stage units, mapped
/// by `t`), squeezed horizontally by `sx` about its center.
pub fn draw_centered(pm: &mut PixmapMut, line: &Line, cx: f32, y: f32, sx: f32, color: tiny_skia::Color, shadow: Option<Shadow>, t: Transform) {
    let Some(path) = &line.path else { return };
    let placed = t.pre_translate(cx, y).pre_scale(sx, 1.0).pre_translate(-line.width / 2.0, 0.0);
    if let Some(sh) = shadow {
        draw_shadow(pm, path, placed, sh);
    }
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pm.fill_path(path, &paint, tiny_skia::FillRule::Winding, placed, None);
}

/// Draw text starting at `x` (left edge), baseline at `y`.
pub fn draw_left(pm: &mut PixmapMut, line: &Line, x: f32, y: f32, color: tiny_skia::Color, t: Transform) {
    let Some(path) = &line.path else { return };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pm.fill_path(path, &paint, tiny_skia::FillRule::Winding, t.pre_translate(x, y), None);
}

/// How much to squeeze text that doesn't fit `room` (never below half width).
pub fn squeeze(width: f32, room: f32) -> f32 {
    if width > room && width > 0.0 {
        (room / width).max(0.5)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_measures_and_tabular_digits_line_up() {
        let s = Style::new(Weight::ExtraBold, 82.0).tabular();
        let a = layout("11", s).width;
        let b = layout("88", s).width;
        assert!((a - b).abs() < 0.01, "tabular digits are all the same width ({a} vs {b})");
        let name = layout("HORNETS", Style::new(Weight::Bold, 64.0));
        assert!(name.width > 200.0 && name.width < 300.0, "{}", name.width);
        assert!(layout("", s).path.is_none());
        let bl = Style::new(Weight::Bold, 64.0).baseline();
        assert!(bl > 40.0 && bl < 64.0, "baseline {bl}");
        assert_eq!(squeeze(100.0, 200.0), 1.0);
        assert_eq!(squeeze(400.0, 100.0), 0.5);
    }
}
