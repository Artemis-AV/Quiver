//! A feed's frame: its layers (the scorebug and web overlays) stacked on a
//! transparent canvas, bottom to top.

use crate::ease::{Bezier, Tween};
use crate::scorebug::Scorebug;
use std::path::PathBuf;
use std::sync::Arc;
use studio_core::scoreboard::Display;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

/// A captured web overlay frame, premultiplied RGBA.
pub struct WebFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

enum Source {
    Scorebug(Box<Scorebug>),
    Web { frame: Option<Arc<WebFrame>>, shown: Tween },
}

pub struct Layer {
    pub id: String,
    source: Source,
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
    /// their state; `web` says which are web overlays.
    pub fn set_layers(&mut self, list: &[(String, bool)], logo_dir: Option<PathBuf>) {
        let mut old: Vec<Layer> = std::mem::take(&mut self.layers);
        for (id, web) in list {
            if let Some(i) = old.iter().position(|l| &l.id == id && matches!(l.source, Source::Web { .. }) == *web) {
                self.layers.push(old.remove(i));
            } else {
                let source = if *web {
                    Source::Web { frame: None, shown: Tween::at(1.0) }
                } else {
                    Source::Scorebug(Box::new(Scorebug::new(logo_dir.clone())))
                };
                self.layers.push(Layer { id: id.clone(), source });
            }
        }
    }

    /// A new scoreboard state for every scorebug layer.
    pub fn set_display(&mut self, d: &Display, now: f64) {
        for l in &mut self.layers {
            if let Source::Scorebug(bug) = &mut l.source {
                bug.set(d, now);
            }
        }
    }

    pub fn reload_logos(&mut self) {
        for l in &mut self.layers {
            if let Source::Scorebug(bug) = &mut l.source {
                bug.reload_logos();
            }
        }
    }

    /// The latest frame of a web overlay.
    pub fn set_web_frame(&mut self, id: &str, frame: Arc<WebFrame>) {
        for l in &mut self.layers {
            if l.id == id {
                if let Source::Web { frame: f, .. } = &mut l.source {
                    *f = Some(frame.clone());
                }
            }
        }
    }

    /// Fade a web overlay in or out.
    pub fn set_web_visible(&mut self, id: &str, visible: bool, now: f64) {
        for l in &mut self.layers {
            if l.id == id {
                if let Source::Web { shown, .. } = &mut l.source {
                    shown.go(if visible { 1.0 } else { 0.0 }, now, 0.3, 0.0, Bezier::LINEAR);
                }
            }
        }
    }

    pub fn animating(&self, now: f64) -> bool {
        self.layers.iter().any(|l| match &l.source {
            Source::Scorebug(b) => b.animating(now),
            Source::Web { shown, .. } => shown.moving(now),
        })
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
            match &mut l.source {
                Source::Scorebug(bug) => {
                    if std::mem::take(&mut clear) {
                        self.canvas.fill(tiny_skia::Color::TRANSPARENT);
                    }
                    bug.draw(&mut self.canvas.as_mut(), now)
                }
                Source::Web { frame, shown } => {
                    let opacity = shown.value(now) as f32;
                    let Some(f) = frame else { continue };
                    if opacity <= 0.0 {
                        continue;
                    }
                    let Some(pm) = PixmapRef::from_bytes(&f.rgba, f.width, f.height) else { continue };
                    if clear && opacity >= 1.0 && (f.width, f.height) == (cw, ch) {
                        // Bottom layer, full strength, same size: over a clear
                        // canvas that's an exact copy.
                        self.canvas.data_mut().copy_from_slice(&f.rgba);
                        clear = false;
                        continue;
                    }
                    if std::mem::take(&mut clear) {
                        self.canvas.fill(tiny_skia::Color::TRANSPARENT);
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
            }
        }
        if clear {
            self.canvas.fill(tiny_skia::Color::TRANSPARENT);
        }
        &self.canvas
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_web_frames_and_fades_them() {
        let mut c = Compositor::new(4, 2);
        c.set_layers(&[("w".into(), true)], None);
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
        c.set_layers(&[("w".into(), true), ("bug".into(), false)], None);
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
        c.set_layers(&[("w".into(), true), ("bug".into(), false)], None);
        c.set_web_frame("w", frame.clone());
        let copied = c.compose(0.0).data().to_vec();
        let mut drawn = Pixmap::new(w, h).unwrap();
        drawn.draw_pixmap(0, 0, PixmapRef::from_bytes(&frame.rgba, w, h).unwrap(), &PixmapPaint::default(), Transform::identity(), None);
        assert_eq!(copied, drawn.data(), "same pixels as source-over onto a clear canvas");
        // Nothing visible at all: a clear canvas, not the last frame.
        c.set_layers(&[], None);
        assert!(c.compose(0.0).data().iter().all(|&b| b == 0));
    }
}
