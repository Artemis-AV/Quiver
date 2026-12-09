//! Read boxes off a raw RGBA picture, for working out misreads:
//!   cargo run --release --example read_raw -- picture.rgba WIDTH HEIGHT name:x:y:w:h[:slant] ...
//! Boxes are in pixels. READER_DEBUG=1 prints each box's mask.
use studio_reader::{crop, read_regions, Frame, PixelFormat, Prepared, Region, WORK_HEIGHT};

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
            ..Default::default()
        });
    }
    for ((name, r), reading) in names.iter().zip(&regions).zip(read_regions(&frame, &regions)) {
        println!("{name}: {reading:?}");
        if std::env::var_os("READER_DEBUG").is_some() {
            if let Some(g) = crop(&frame, r.x, r.y, r.w, r.h, WORK_HEIGHT) {
                println!("{}", Prepared::new(&g, r.slant).explain());
            }
        }
    }
}
