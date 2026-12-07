//! BGRA to NV12 (BT.709, studio range), the encoder's input: Y for every
//! pixel, then U and V interleaved for every 2×2 block. Portable, so it's
//! tested everywhere; split across a few threads at HD sizes.

/// Fixed-point (×65536) BT.709 coefficients, scaled to 16–235 and 16–240.
const Y: [i32; 3] = [11966, 40254, 4064];
const U: [i32; 3] = [-6596, -22189, 28785];
const V: [i32; 3] = [28784, -26145, -2639];

/// Bytes NV12 needs for a frame.
pub fn size(width: usize, height: usize) -> usize {
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    width * height + cw * ch * 2
}

/// Convert `bgra` (rows `stride` bytes apart) into `out`, which is resized
/// to fit: the Y plane (`width` bytes a row), then the UV plane.
pub fn from_bgra(bgra: &[u8], width: usize, height: usize, stride: usize, out: &mut Vec<u8>) {
    out.resize(size(width, height), 0);
    let (luma, chroma) = out.split_at_mut(width * height);
    let cw = width.div_ceil(2);
    // Bands of row pairs, one per thread.
    let pairs = height.div_ceil(2);
    let threads = if width * height >= 640 * 360 { 4.min(pairs.max(1)) } else { 1 };
    let per = pairs.div_ceil(threads);
    std::thread::scope(|s| {
        let mut luma_rest = luma;
        let mut chroma_rest = chroma;
        for t in 0..threads {
            let first_pair = t * per;
            if first_pair >= pairs {
                break;
            }
            let last_pair = ((t + 1) * per).min(pairs);
            let rows = (last_pair * 2).min(height) - first_pair * 2;
            let (l, lr) = luma_rest.split_at_mut(rows * width);
            let (c, cr) = chroma_rest.split_at_mut((last_pair - first_pair) * cw * 2);
            luma_rest = lr;
            chroma_rest = cr;
            s.spawn(move || band(bgra, width, height, stride, first_pair, last_pair, l, c));
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn band(bgra: &[u8], width: usize, height: usize, stride: usize, first_pair: usize, last_pair: usize, luma: &mut [u8], chroma: &mut [u8]) {
    let cw = width.div_ceil(2);
    for pair in first_pair..last_pair {
        let y0 = pair * 2;
        let y1 = (y0 + 1).min(height - 1);
        for (row, y) in [y0, y1].into_iter().enumerate() {
            if row == 1 && y == y0 {
                break;
            }
            let src = &bgra[y * stride..y * stride + width * 4];
            let dst = &mut luma[(y - first_pair * 2) * width..(y - first_pair * 2 + 1) * width];
            for (d, p) in dst.iter_mut().zip(src.chunks_exact(4)) {
                let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
                *d = (16 + ((Y[0] * r + Y[1] * g + Y[2] * b + 32768) >> 16)) as u8;
            }
        }
        let uv = &mut chroma[(pair - first_pair) * cw * 2..(pair - first_pair + 1) * cw * 2];
        for cx in 0..cw {
            let x0 = cx * 2;
            let x1 = (x0 + 1).min(width - 1);
            let (mut b, mut g, mut r) = (0i32, 0i32, 0i32);
            for (y, x) in [(y0, x0), (y0, x1), (y1, x0), (y1, x1)] {
                let p = &bgra[y * stride + x * 4..y * stride + x * 4 + 3];
                b += p[0] as i32;
                g += p[1] as i32;
                r += p[2] as i32;
            }
            // The four pixels' sum: divide by four inside the rounding.
            uv[cx * 2] = (128 + ((U[0] * r + U[1] * g + U[2] * b + 131072) >> 18)).clamp(0, 255) as u8;
            uv[cx * 2 + 1] = (128 + ((V[0] * r + V[1] * g + V[2] * b + 131072) >> 18)).clamp(0, 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, bgr: [u8; 3]) -> Vec<u8> {
        (0..w * h).flat_map(|_| [bgr[0], bgr[1], bgr[2], 255]).collect()
    }

    #[test]
    fn colors_land_where_bt709_puts_them() {
        let mut out = Vec::new();
        for (bgr, y, u, v) in [
            ([0, 0, 0], 16, 128, 128),
            ([255, 255, 255], 235, 128, 128),
            ([0, 0, 255], 63, 102, 240),   // red
            ([0, 255, 0], 173, 42, 26),    // green
            ([255, 0, 0], 32, 240, 118),   // blue
        ] {
            from_bgra(&solid(4, 2, bgr), 4, 2, 16, &mut out);
            assert_eq!(out.len(), 4 * 2 + 2 * 2);
            let (ly, lu, lv) = (out[0] as i32, out[8] as i32, out[9] as i32);
            assert!((ly - y).abs() <= 1 && (lu - u).abs() <= 1 && (lv - v).abs() <= 1, "{bgr:?}: {ly} {lu} {lv}");
        }
    }

    #[test]
    fn hd_frames_split_across_threads_match_one_pass() {
        let (w, h) = (1280, 720);
        let frame: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, (i % 241) as u8, (i % 239) as u8, 255]).collect();
        let mut threaded = Vec::new();
        from_bgra(&frame, w, h, w * 4, &mut threaded);
        let mut single = vec![0u8; size(w, h)];
        let (l, c) = single.split_at_mut(w * h);
        band(&frame, w, h, w * 4, 0, h / 2, l, c);
        assert!(threaded == single);
        // Odd sizes and padded rows work too.
        let mut out = Vec::new();
        from_bgra(&vec![200u8; 64 * 7], 15, 7, 64, &mut out);
        assert_eq!(out.len(), size(15, 7));
    }
}
