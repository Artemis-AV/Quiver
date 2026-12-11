//! Quiver's scoreboard reader: the score, clock, period and fouls,
//! read off a camera or capture of the gym's scoreboard.
//!
//! Each field has a box drawn around it on the video. Seven-segment boards
//! (LED or bulb) are read here, segment by segment; printed or matrix
//! displays go to Apple's text recognition on the Mac. The raw text is then
//! cleaned up and steadied by the scoreboard (see studio-core).

pub mod image;
pub mod segments;

pub use image::{crop, Frame, Gray, PixelFormat};
pub use segments::{estimate_slant, Prepared, Reading, Tuning};

/// Crop height the digit reader works at: enough detail, and quick.
pub const WORK_HEIGHT: usize = 80;

/// A box around one field, in fractions of the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How far the digits lean right, in degrees.
    pub slant: f32,
    /// How the box's picture is cleaned up before it's read.
    pub tuning: Tuning,
}

/// Read the seven-segment digits in each region of one frame. `None` means
/// unreadable (keep the last value); an empty reading means nothing is lit.
///
/// The regions are judged together: a region much dimmer than the brightest
/// one is showing only unlit segments, so it reads as blank.
pub fn read_regions(frame: &Frame, regions: &[Region]) -> Vec<Option<Reading>> {
    let prepared: Vec<Option<Prepared>> =
        regions.iter().map(|r| crop(frame, r.x, r.y, r.w, r.h, WORK_HEIGHT).map(|g| Prepared::tuned(&g, r.slant, r.tuning))).collect();
    let reference = prepared.iter().flatten().map(Prepared::contrast).max();
    prepared.iter().map(|p| p.as_ref().and_then(|p| p.read(reference))).collect()
}

/// Where lit starts in each region when the levels are automatic (see
/// [`Prepared::auto_cut`]): for hand-set levels to start from, and for showing
/// the whole picture as the reader sees it. `None` for a region with nothing
/// lit, or one much dimmer than the brightest (only unlit segments).
pub fn auto_cuts(frame: &Frame, regions: &[Region]) -> Vec<Option<u8>> {
    let prepared: Vec<Option<Prepared>> = regions
        .iter()
        .map(|r| crop(frame, r.x, r.y, r.w, r.h, WORK_HEIGHT).map(|g| Prepared::tuned(&g, r.slant, Tuning { levels: None, ..r.tuning })))
        .collect();
    let reference = prepared.iter().flatten().map(Prepared::contrast).max().unwrap_or(0) as f32;
    prepared
        .iter()
        .map(|p| p.as_ref().filter(|p| p.contrast() as f32 >= reference * segments::DIM_FRACTION).and_then(Prepared::auto_cut))
        .collect()
}

/// Read one region on its own.
pub fn read_region(frame: &Frame, r: Region) -> Option<Reading> {
    let g = crop(frame, r.x, r.y, r.w, r.h, WORK_HEIGHT)?;
    Prepared::tuned(&g, r.slant, r.tuning).read(None)
}

/// What the reader sees in a region: its picture after the clean-up, lit
/// (255) or not (0), upright, `WORK_HEIGHT` pixels tall. For showing on the
/// video while setting a box up.
pub fn view(frame: &Frame, r: Region) -> Option<Gray> {
    let g = crop(frame, r.x, r.y, r.w, r.h, WORK_HEIGHT)?;
    Some(Prepared::tuned(&g, r.slant, r.tuning).view())
}

/// The lean of the digits in a region, for setting a box up.
pub fn region_slant(frame: &Frame, x: f32, y: f32, w: f32, h: f32) -> f32 {
    crop(frame, x, y, w, h, WORK_HEIGHT).map(|g| estimate_slant(&g)).unwrap_or(0.0)
}
