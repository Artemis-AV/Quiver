//! Soft shadows: three box blurs approximate a Gaussian blur.

/// Box widths for three passes approximating a Gaussian with this sigma.
fn boxes(sigma: f32) -> [usize; 3] {
    let n = 3.0;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i64;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma - n * (wl * wl) as f32 - 4.0 * n * wl as f32 - 3.0 * n) / (-4.0 * wl as f32 - 4.0);
    let m = m_ideal.round() as i64;
    let mut out = [0usize; 3];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (if (i as i64) < m { wl } else { wu }).max(1) as usize;
    }
    out
}

fn pass_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let div = (2 * r + 1) as u32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut dst[y * w..(y + 1) * w];
        let mut sum: u32 = 0;
        for i in 0..=r.min(w - 1) {
            sum += row[i] as u32;
        }
        for x in 0..w {
            out[x] = (sum / div) as u8;
            let add = x + r + 1;
            if add < w {
                sum += row[add] as u32;
            }
            if x >= r {
                sum -= row[x - r] as u32;
            }
        }
    }
}

fn pass_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let div = (2 * r + 1) as u32;
    for x in 0..w {
        let mut sum: u32 = 0;
        for i in 0..=r.min(h - 1) {
            sum += src[i * w + x] as u32;
        }
        for y in 0..h {
            dst[y * w + x] = (sum / div) as u8;
            let add = y + r + 1;
            if add < h {
                sum += src[add * w + x] as u32;
            }
            if y >= r {
                sum -= src[(y - r) * w + x] as u32;
            }
        }
    }
}

/// Blur a single-channel image in place. Keep a margin of about 3 sigma
/// around the shape so the blur has room.
pub fn blur(data: &mut [u8], w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; data.len()];
    for b in boxes(sigma) {
        let r = (b - 1) / 2;
        pass_h(data, &mut tmp, w, h, r);
        pass_v(&tmp, data, w, h, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreads_a_square_into_a_soft_falloff() {
        let (w, h) = (40, 40);
        let mut a = vec![0u8; w * h];
        for y in 15..25 {
            for x in 15..25 {
                a[y * w + x] = 255;
            }
        }
        let total_before: u32 = a.iter().map(|&v| v as u32).sum();
        blur(&mut a, w, h, 3.0);
        let total_after: u32 = a.iter().map(|&v| v as u32).sum();
        assert!(a[20 * w + 20] > 150, "the middle stays strong");
        assert!(a[20 * w + 10] > 0 && a[20 * w + 10] < 60, "the edge fades out");
        assert!((total_after as f64 / total_before as f64) > 0.9, "the blur keeps the ink");
    }
}
