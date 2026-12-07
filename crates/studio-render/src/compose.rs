//! A feed's frame: its layers (the show's graphics and web overlays, each a
//! captured web page) stacked on a transparent canvas, bottom to top.

use crate::ease::{Bezier, Tween};
use std::sync::Arc;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

/// A captured web overlay frame, premultiplied RGBA.
pub struct WebFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Layer {
    pub id: String,
    frame: Option<Arc<WebFrame>>,
    shown: Tween,
}

pub struct Compositor {
    canvas: Pixmap,
    layers: Vec<Layer>,
}

impl Compositor {
    pub fn new(width: u32, height: u32) -> Compositor {
        Compositor { canvas: Pixmap::new(width.max(2), height.max(2)).expect("frame size"), layers: Vec::new() }
    }

    pub fn width(&self) -> u32 {
        self.canvas.width()
    }

    pub fn height(&self) -> u32 {
        self.canvas.height()
    }

    /// Set the layer list (ids in order, bottom to top). Existing layers keep
    /// their state.
    pub fn set_layers(&mut self, list: &[String]) {
        let mut old: Vec<Layer> = std::mem::take(&mut self.layers);
        for id in list {
            if let Some(i) = old.iter().position(|l| &l.id == id) {
                self.layers.push(old.remove(i));
            } else {
                self.layers.push(Layer { id: id.clone(), frame: None, shown: Tween::at(1.0) });
            }
        }
    }

    /// The latest frame of a web overlay.
    pub fn set_web_frame(&mut self, id: &str, frame: Arc<WebFrame>) {
        for l in &mut self.layers {
            if l.id == id {
                l.frame = Some(frame.clone());
            }
        }
    }

    /// Fade a web overlay in or out.
    pub fn set_web_visible(&mut self, id: &str, visible: bool, now: f64) {
        for l in &mut self.layers {
            if l.id == id {
                l.shown.go(if visible { 1.0 } else { 0.0 }, now, 0.3, 0.0, Bezier::LINEAR);
            }
        }
    }

    pub fn animating(&self, now: f64) -> bool {
        self.layers.iter().any(|l| l.shown.moving(now))
    }

    /// The last frame drawn.
    pub fn canvas(&self) -> &Pixmap {
        &self.canvas
    }

    /// Draw the frame for time `now` (seconds).
    pub fn compose(&mut self, now: f64) -> &Pixmap {
        let (cw, ch) = (self.canvas.width(), self.canvas.height());
        // The canvas is cleared just before the first layer that draws, unless
        // that layer covers it outright (then it's simply copied in).
        let mut clear = true;
        for l in &mut self.layers {
            let opacity = l.shown.value(now) as f32;
            let Some(f) = &l.frame else { continue };
            if opacity <= 0.0 {
                continue;
            }
            let Some(pm) = PixmapRef::from_bytes(&f.rgba, f.width, f.height) else { continue };
            if clear && opacity >= 1.0 && (f.width, f.height) == (cw, ch) {
                // Bottom layer, full strength, same size: over a clear canvas
                // that's an exact copy.
                self.canvas.data_mut().copy_from_slice(&f.rgba);
                clear = false;
                continue;
            }
            if std::mem::take(&mut clear) {
                self.canvas.fill(tiny_skia::Color::TRANSPARENT);
            }
            if opacity >= 1.0 && (f.width, f.height) == (cw, ch) {
                // The usual case for an overlay on top: drawn straight over,
                // skipping the see-through parts.
                over(self.canvas.data_mut(), &f.rgba);
                continue;
            }
            let (sx, sy) = (cw as f32 / f.width as f32, ch as f32 / f.height as f32);
            let same = (sx - 1.0).abs() < 1e-6 && (sy - 1.0).abs() < 1e-6;
            let paint = PixmapPaint {
                opacity,
                quality: if same { FilterQuality::Nearest } else { FilterQuality::Bilinear },
                ..PixmapPaint::default()
            };
            self.canvas.draw_pixmap(0, 0, pm, &paint, Transform::from_scale(sx, sy), None);
        }
        if clear {
            self.canvas.fill(tiny_skia::Color::TRANSPARENT);
        }
        &self.canvas
    }
}

/// Premultiplied source-over of a whole frame onto one the same size: what
/// `draw_pixmap` does there, several times faster. Overlays are mostly clear,
/// so four pixels at a time are skipped while clear and copied while solid.
fn over(dst: &mut [u8], src: &[u8]) {
    const ALPHA: u128 = 0xff00_0000_ff00_0000_ff00_0000_ff00_0000;
    for (d, s) in dst.chunks_exact_mut(16).zip(src.chunks_exact(16)) {
        let v = u128::from_le_bytes(s.try_into().unwrap());
        if v & ALPHA == 0 {
            continue;
        }
        if v & ALPHA == ALPHA {
            d.copy_from_slice(s);
            continue;
        }
        over_pixels(d, s);
    }
    let tail = dst.len() / 16 * 16;
    over_pixels(&mut dst[tail..], &src[tail..]);
}

fn over_pixels(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let keep = 255 - s[3] as u32;
        if keep == 255 {
            continue;
        }
        for (d, &s) in d.iter_mut().zip(s) {
            // d * keep / 255, rounded
            let x = *d as u32 * keep + 128;
            *d = (s as u32 + ((x + (x >> 8)) >> 8)).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_web_frames_and_fades_them() {
        let mut c = Compositor::new(4, 2);
        c.set_layers(&["w".into()]);
        let mut rgba = vec![0u8; 4 * 2 * 4];
        rgba[..4].copy_from_slice(&[255, 0, 0, 255]);
        c.set_web_frame("w", Arc::new(WebFrame { width: 4, height: 2, rgba }));
        let f = c.compose(0.0);
        assert_eq!(f.pixel(0, 0).unwrap().red(), 255);
        assert_eq!(f.pixel(1, 0).unwrap().alpha(), 0);
        c.set_web_visible("w", false, 0.0);
        assert!(c.animating(0.1));
        assert_eq!(c.compose(1.0).pixel(0, 0).unwrap().alpha(), 0, "faded out");
        // Shown in full, a frame is copied in; half faded, the canvas is
        // cleared first rather than drawn over the last picture.
        let mut lit = vec![0u8; 4 * 2 * 4];
        lit[4..8].copy_from_slice(&[0, 0, 255, 255]);
        c.set_web_frame("w", Arc::new(WebFrame { width: 4, height: 2, rgba: lit }));
        c.set_web_visible("w", true, 1.0);
        assert_eq!(c.compose(2.0).pixel(1, 0).unwrap().blue(), 255);
        c.set_web_frame("w", Arc::new(WebFrame { width: 4, height: 2, rgba: vec![0; 32] }));
        c.set_web_visible("w", false, 2.0);
        assert_eq!(c.compose(2.15).pixel(1, 0).unwrap().alpha(), 0, "the old picture is gone");
        // Re-setting the same layers keeps their state.
        c.set_layers(&["w".into(), "other".into()]);
        assert_eq!(c.compose(1.0).pixel(0, 0).unwrap().alpha(), 0);
    }

    #[test]
    fn copying_the_bottom_layer_matches_drawing_it() {
        // A frame with every alpha level, premultiplied.
        let (w, h) = (16u32, 16u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for i in 0..w * h {
            let a = (i % 256) as u8;
            rgba.extend_from_slice(&[a / 2, a / 3, a, a]);
        }
        let frame = Arc::new(WebFrame { width: w, height: h, rgba });
        let mut c = Compositor::new(w, h);
        c.set_layers(&["w".into(), "other".into()]);
        c.set_web_frame("w", frame.clone());
        let copied = c.compose(0.0).data().to_vec();
        let mut drawn = Pixmap::new(w, h).unwrap();
        drawn.draw_pixmap(0, 0, PixmapRef::from_bytes(&frame.rgba, w, h).unwrap(), &PixmapPaint::default(), Transform::identity(), None);
        assert_eq!(copied, drawn.data(), "same pixels as source-over onto a clear canvas");
        // Nothing visible at all: a clear canvas, not the last frame.
        c.set_layers(&[]);
        assert!(c.compose(0.0).data().iter().all(|&b| b == 0));
    }

    #[test]
    fn layers_on_top_match_drawing_them() {
        // Premultiplied pixels of every kind (clear, solid and in between),
        // in runs so whole groups of four are clear or solid too.
        let (w, h) = (37u32, 23u32);
        let mut seed = 7u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as u8
        };
        let mut frame = |runs: bool| {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            let mut a = 0u8;
            for i in 0..w * h {
                if !runs || i % 9 == 0 {
                    a = match next() % 4 {
                        0 => 0,
                        1 => 255,
                        _ => next(),
                    };
                }
                let c = |v: u8| (v as u32 * a as u32 / 255) as u8;
                rgba.extend_from_slice(&[c(next()), c(next()), c(next()), a]);
            }
            Arc::new(WebFrame { width: w, height: h, rgba })
        };
        let (bottom, top) = (frame(false), frame(true));
        let mut c = Compositor::new(w, h);
        c.set_layers(&["bottom".into(), "top".into()]);
        c.set_web_frame("bottom", bottom.clone());
        c.set_web_frame("top", top.clone());
        let fast = c.compose(0.0).data().to_vec();
        let mut drawn = Pixmap::new(w, h).unwrap();
        for f in [&bottom, &top] {
            drawn.draw_pixmap(0, 0, PixmapRef::from_bytes(&f.rgba, w, h).unwrap(), &PixmapPaint::default(), Transform::identity(), None);
        }
        let worst = fast.iter().zip(drawn.data()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
        assert!(worst <= 1, "off by {worst}");
    }
}
