//! Read boxes off a raw RGBA picture, for working out misreads:
//!   cargo run --release --example read_raw -- picture.rgba WIDTH HEIGHT name:x:y:w:h[:slant] ...
//! Boxes are in pixels. READER_DEBUG=1 prints each box's mask. The picture
//! controls, as the reader tab has them: READER_LEVELS=black,white (levels by
//! hand; otherwise automatic), READER_HC=1 (high contrast), READER_INVERT=0|1
//! (otherwise each box works it out), READER_ITALIC, READER_CONNECT,
//! READER_ERODE and READER_DILATE.
use studio_reader::{auto_cuts, crop, read_regions, Frame, PixelFormat, Prepared, Region, Tuning, WORK_HEIGHT};

fn env_num<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

fn tuning() -> Tuning {
    let levels = std::env::var("READER_LEVELS").ok().and_then(|v| {
        let (b, w) = v.split_once(',')?;
        Some((b.trim().parse().ok()?, w.trim().parse().ok()?))
    });
    Tuning {
        levels,
        high_contrast: env_num::<u8>("READER_HC").unwrap_or(0) != 0,
        dark_digits: env_num::<u8>("READER_INVERT").map(|v| v != 0),
        connect: env_num("READER_CONNECT").unwrap_or(0),
        erode: env_num("READER_ERODE").unwrap_or(0),
        dilate: env_num("READER_DILATE").unwrap_or(0),
        italic: env_num("READER_ITALIC").unwrap_or(0.0),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&args[1]).expect("picture");
    let (w, h): (usize, usize) = (args[2].parse().unwrap(), args[3].parse().unwrap());
    let frame = Frame { data: &data, width: w, height: h, stride: w * 4, format: PixelFormat::Rgba };
    let mut names = Vec::new();
    let mut regions = Vec::new();
    for a in &args[4..] {
        let p: Vec<&str> = a.split(':').collect();
        let n: Vec<f32> = p[1..].iter().map(|v| v.parse().unwrap()).collect();
        names.push(p[0].to_string());
        regions.push(Region {
            x: n[0] / w as f32,
            y: n[1] / h as f32,
            w: n[2] / w as f32,
            h: n[3] / h as f32,
            slant: n.get(4).copied().unwrap_or(0.0),
            tuning: tuning(),
        });
    }
    let cuts = auto_cuts(&frame, &regions);
    for (((name, r), reading), cut) in names.iter().zip(&regions).zip(read_regions(&frame, &regions)).zip(cuts) {
        println!("{name}: {reading:?} (automatic cut {cut:?})");
        if std::env::var_os("READER_DEBUG").is_some() {
            if let Some(g) = crop(&frame, r.x, r.y, r.w, r.h, WORK_HEIGHT) {
                println!("{}", Prepared::tuned(&g, r.slant, r.tuning).explain());
            }
        }
    }
}
