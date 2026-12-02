//! Turning composed frames (RGBA, premultiplied alpha) into what each output
//! wants: NDI takes BGRA with straight alpha; the encoder and display outputs
//! take opaque BGRA over the feed's background; a fill + key display takes the
//! alpha as black and white.

use crate::color::Rgb;

/// Premultiplied RGBA -> premultiplied BGRA.
pub fn to_bgra(src: &[u8], dst: &mut [u8], width: usize, height: usize, dst_stride: usize) {
    for y in 0..height {
        let s = &src[y * width * 4..(y + 1) * width * 4];
        let d = &mut dst[y * dst_stride..y * dst_stride + width * 4];
        for (o, i) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            o[0] = i[2];
            o[1] = i[1];
            o[2] = i[0];
            o[3] = i[3];
        }
    }
}

/// Premultiplied RGBA -> straight-alpha BGRA (NDI).
pub fn to_bgra_straight(src: &[u8], dst: &mut [u8], width: usize, height: usize, dst_stride: usize) {
    for y in 0..height {
        let s = &src[y * width * 4..(y + 1) * width * 4];
        let d = &mut dst[y * dst_stride..y * dst_stride + width * 4];
        for (o, i) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            let a = i[3];
            match a {
                0 => o.copy_from_slice(&[0, 0, 0, 0]),
                255 => {
                    o[0] = i[2];
                    o[1] = i[1];
                    o[2] = i[0];
                    o[3] = 255;
                }
                _ => {
                    let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                    o[0] = un(i[2]);
                    o[1] = un(i[1]);
                    o[2] = un(i[0]);
                    o[3] = a;
                }
            }
        }
    }
}

/// Premultiplied RGBA over an opaque background -> opaque BGRA.
pub fn to_bgra_over(src: &[u8], dst: &mut [u8], width: usize, height: usize, dst_stride: usize, bg: Rgb) {
    for y in 0..height {
        let s = &src[y * width * 4..(y + 1) * width * 4];
        let d = &mut dst[y * dst_stride..y * dst_stride + width * 4];
        for (o, i) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            let inv = 255 - i[3] as u32;
            let over = |c: u8, b: u8| (c as u32 + (b as u32 * inv + 127) / 255).min(255) as u8;
            o[0] = over(i[2], bg.2);
            o[1] = over(i[1], bg.1);
            o[2] = over(i[0], bg.0);
            o[3] = 255;
        }
    }
}

/// The alpha as an opaque black-and-white key signal, BGRA.
pub fn to_bgra_key(src: &[u8], dst: &mut [u8], width: usize, height: usize, dst_stride: usize) {
    for y in 0..height {
        let s = &src[y * width * 4..(y + 1) * width * 4];
        let d = &mut dst[y * dst_stride..y * dst_stride + width * 4];
        for (o, i) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            o[0] = i[3];
            o[1] = i[3];
            o[2] = i[3];
            o[3] = 255;
        }
    }
}

/// Premultiplied BGRA (as captured from a web page) -> premultiplied RGBA.
pub fn bgra_to_rgba(src: &[u8], src_stride: usize, dst: &mut [u8], width: usize, height: usize) {
    for y in 0..height {
        let s = &src[y * src_stride..y * src_stride + width * 4];
        let d = &mut dst[y * width * 4..(y + 1) * width * 4];
        for (o, i) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            o[0] = i[2];
            o[1] = i[1];
            o[2] = i[0];
            o[3] = i[3];
        }
    }
}

/// What a preview shows behind see-through areas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PreviewBackdrop {
    Checkerboard,
    Color(Rgb),
}

/// A small JPEG of a frame for the app and phones to show, at most `max_w`
/// pixels wide.
pub fn preview_jpeg(src: &[u8], width: u32, height: u32, max_w: u32, quality: u8, backdrop: PreviewBackdrop) -> Vec<u8> {
    let step = ((width + max_w - 1) / max_w.max(1)).max(1) as usize;
    let (w, h) = ((width as usize).div_ceil(step), (height as usize).div_ceil(step));
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            // Average a step x step block.
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for yy in y * step..((y + 1) * step).min(height as usize) {
                for xx in x * step..((x + 1) * step).min(width as usize) {
                    let i = (yy * width as usize + xx) * 4;
                    r += src[i] as u32;
                    g += src[i + 1] as u32;
                    b += src[i + 2] as u32;
                    a += src[i + 3] as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            let (r, g, b, a) = (r / n, g / n, b / n, a / n);
            let bg = match backdrop {
                PreviewBackdrop::Color(c) => c,
                PreviewBackdrop::Checkerboard => {
                    if ((x / 12) + (y / 12)) % 2 == 0 {
                        Rgb(0x2c, 0x2f, 0x33)
                    } else {
                        Rgb(0x23, 0x26, 0x2a)
                    }
                }
            };
            let inv = 255 - a;
            let o = (y * w + x) * 3;
            rgb[o] = (r + (bg.0 as u32 * inv) / 255).min(255) as u8;
            rgb[o + 1] = (g + (bg.1 as u32 * inv) / 255).min(255) as u8;
            rgb[o + 2] = (b + (bg.2 as u32 * inv) / 255).min(255) as u8;
        }
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    if image::ImageEncoder::write_image(enc, &rgb, w as u32, h as u32, image::ExtendedColorType::Rgb8).is_err() {
        out.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // One pixel each: opaque red, 50% red, transparent.
    const SRC: [u8; 12] = [255, 0, 0, 255, 128, 0, 0, 128, 0, 0, 0, 0];

    #[test]
    fn conversions() {
        let mut d = [0u8; 12];
        to_bgra(&SRC, &mut d, 3, 1, 12);
        assert_eq!(&d[..8], &[0, 0, 255, 255, 0, 0, 128, 128]);
        to_bgra_straight(&SRC, &mut d, 3, 1, 12);
        assert_eq!(&d, &[0, 0, 255, 255, 0, 0, 255, 128, 0, 0, 0, 0], "straight alpha: 50% red is full red at half alpha");
        to_bgra_over(&SRC, &mut d, 3, 1, 12, Rgb(0, 255, 0));
        assert_eq!(&d, &[0, 0, 255, 255, 0, 127, 128, 255, 0, 255, 0, 255], "over chroma green");
        to_bgra_key(&SRC, &mut d, 3, 1, 12);
        assert_eq!(&d, &[255, 255, 255, 255, 128, 128, 128, 255, 0, 0, 0, 255]);
        let mut back = [0u8; 12];
        to_bgra(&SRC, &mut d, 3, 1, 12);
        bgra_to_rgba(&d, 12, &mut back, 3, 1);
        assert_eq!(back, SRC);
    }

    #[test]
    fn padded_rows_and_previews() {
        let src = [200u8; 4 * 4 * 2];
        let mut d = vec![9u8; 20 * 2];
        to_bgra(&src, &mut d, 4, 2, 20);
        assert_eq!(&d[16..20], &[9, 9, 9, 9], "row padding left alone");
        let frame = vec![0u8; 64 * 36 * 4];
        let jpg = preview_jpeg(&frame, 64, 36, 32, 70, PreviewBackdrop::Checkerboard);
        assert_eq!(&jpg[..2], &[0xff, 0xd8]);
        let img = image::load_from_memory(&jpg).unwrap();
        assert_eq!((img.width(), img.height()), (32, 18));
    }
}
