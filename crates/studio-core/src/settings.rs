//! Everything Quiver remembers, stored as `settings.json` in the app's
//! data folder. Loaded leniently: anything missing or invalid falls back to a
//! sensible default.

use crate::fields::Field;
use crate::lenient::{clean_text, is_hex_color, lenient, random_hex};
use crate::playout::{is_channel, is_layer, Live, Playout};
use crate::scoreboard::ScoreboardConfig;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const DEFAULT_REPO: &str = "Artemis-AV/overlay-studio";
/// 3: the scorebug became one of the show's graphics.
pub const SETTINGS_VERSION: u32 = 3;
pub const FPS_CHOICES: [&str; 8] = ["23.976", "24", "25", "29.97", "30", "50", "59.94", "60"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerKind {
    /// The show's graphics (the scorebug, lower thirds and the rest).
    #[default]
    #[serde(alias = "scorebug")]
    Graphics,
    Web,
}

/// One picture in a feed, stacked bottom to top: the show's graphics, or a web page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layer {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub kind: LayerKind,
    #[serde(deserialize_with = "lenient")]
    pub name: String,
    /// For web layers: the overlay's output URL.
    #[serde(deserialize_with = "lenient")]
    pub url: String,
    /// Web layers can be taken off air without unloading them.
    #[serde(deserialize_with = "lenient")]
    pub visible: bool,
    /// For the graphics: only these of the show's layers (all when empty).
    #[serde(deserialize_with = "lenient")]
    pub only: Vec<String>,
    /// For the graphics: which channel (CG 1 to CG 4).
    #[serde(deserialize_with = "lenient")]
    pub channel: u32,
}

impl Default for Layer {
    fn default() -> Self {
        Layer { id: new_id(), kind: LayerKind::Graphics, name: String::new(), url: String::new(), visible: true, only: Vec::new(), channel: 1 }
    }
}

/// A video feed: graphics rendered at one size and frame rate, sent to any of
/// NDI, SRT, RTMP and a display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Feed {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub width: u32,
    #[serde(deserialize_with = "lenient")]
    pub height: u32,
    #[serde(deserialize_with = "lenient")]
    pub fps: String,
    #[serde(deserialize_with = "lenient")]
    pub layers: Vec<Layer>,
    #[serde(deserialize_with = "lenient")]
    pub ndi: bool,
    #[serde(deserialize_with = "lenient")]
    pub ndi_groups: String,
    #[serde(deserialize_with = "lenient")]
    pub srt: bool,
    #[serde(deserialize_with = "lenient")]
    pub srt_port: u16,
    /// Milliseconds.
    #[serde(deserialize_with = "lenient")]
    pub srt_latency: u32,
    #[serde(deserialize_with = "lenient")]
    pub srt_passphrase: String,
    #[serde(deserialize_with = "lenient")]
    pub rtmp: bool,
    #[serde(deserialize_with = "lenient")]
    pub rtmp_key: String,
    /// Full screen on a display (HDMI into a switcher).
    #[serde(deserialize_with = "lenient")]
    pub display: bool,
    /// Which display; empty means the first one that isn't the main screen.
    #[serde(deserialize_with = "lenient")]
    pub display_screen: String,
    /// A second display showing the key (alpha as black and white) for a
    /// switcher's fill + key input. Empty turns it off.
    #[serde(deserialize_with = "lenient")]
    pub key_screen: String,
    /// What's behind see-through areas where there's no transparency:
    /// RTMP, SRT and the display (and NDI with `ndi_background`).
    #[serde(deserialize_with = "lenient")]
    pub background: String,
    #[serde(deserialize_with = "lenient")]
    pub ndi_background: bool,
    /// kbps for SRT and RTMP; 0 picks one from the size and frame rate.
    #[serde(deserialize_with = "lenient")]
    pub bitrate: u32,
}

impl Default for Feed {
    fn default() -> Self {
        Feed {
            id: new_id(),
            name: "Scorebug".into(),
            width: 1920,
            height: 1080,
            fps: "29.97".into(),
            layers: vec![Layer::default()],
            ndi: true,
            ndi_groups: String::new(),
            srt: false,
            srt_port: 9000,
            srt_latency: 120,
            srt_passphrase: String::new(),
            rtmp: false,
            rtmp_key: String::new(),
            display: false,
            display_screen: String::new(),
            key_screen: String::new(),
            background: "#000000".into(),
            ndi_background: false,
            bitrate: 0,
        }
    }
}

impl Feed {
    /// Frames per second as a fraction (30000/1001 for 29.97).
    pub fn frame_rate(&self) -> (u32, u32) {
        match self.fps.as_str() {
            "23.976" => (24000, 1001),
            "29.97" => (30000, 1001),
            "59.94" => (60000, 1001),
            other => (other.parse().unwrap_or(30), 1),
        }
    }

    /// The bitrate to encode at, in kbps.
    pub fn bitrate_kbps(&self) -> u32 {
        if self.bitrate > 0 {
            return self.bitrate;
        }
        // About 0.1 bits per pixel: roughly 6 Mbps for 1080p30.
        let (n, d) = self.frame_rate();
        let bps = self.width as f64 * self.height as f64 * (n as f64 / d as f64) * 0.1;
        ((bps / 1000.0).round() as u32).clamp(1000, 50_000)
    }

    pub fn has_destination(&self) -> bool {
        self.ndi || self.srt || self.rtmp || self.display
    }

    pub fn normalize(&mut self) {
        let d = Feed::default();
        if self.id.is_empty() || !self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            self.id = new_id();
        }
        self.name = clean_text(&self.name, 64);
        let even = |v: u32, lo: u32, hi: u32| v.clamp(lo, hi) & !1;
        self.width = if self.width == 0 { d.width } else { even(self.width, 16, 7680) };
        self.height = if self.height == 0 { d.height } else { even(self.height, 16, 4320) };
        if !FPS_CHOICES.contains(&self.fps.as_str()) {
            self.fps = d.fps;
        }
        for l in &mut self.layers {
            if l.id.is_empty() {
                l.id = new_id();
            }
            l.name = clean_text(&l.name, 64);
            l.url = l.url.trim().to_string();
            l.only.retain(|x| is_layer(x));
            l.only.dedup();
            if !is_channel(l.channel) {
                l.channel = 1;
            }
        }
        self.ndi_groups = clean_text(&self.ndi_groups, 200);
        if self.srt_port == 0 {
            self.srt_port = d.srt_port;
        }
        self.srt_latency = if self.srt_latency == 0 { d.srt_latency } else { self.srt_latency.clamp(20, 8000) };
        self.srt_passphrase = self.srt_passphrase.chars().take(79).collect();
        self.rtmp_key = slugify(if self.rtmp_key.is_empty() { &self.name } else { &self.rtmp_key });
        self.background = if is_hex_color(&self.background) { self.background.to_lowercase() } else { d.background };
        self.bitrate = self.bitrate.min(100_000);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReaderSourceKind {
    #[default]
    None,
    /// A camera or capture card.
    Camera,
    Ndi,
    /// A video file, played on a loop (for practice and testing).
    File,
    /// A ScoreSight-style XML or JSON feed over HTTP.
    Feed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DigitStyle {
    /// Seven-segment digits (LED or bulb scoreboards).
    #[default]
    Segments,
    /// Ordinary printed or LED-matrix text, read with the system's text
    /// recognition (Apple's on the Mac, Windows' own on Windows).
    Text,
}

/// How the reader turns the video into lit and unlit before reading, the way
/// Scoreboard OCR's picture controls work: one set for the whole board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Picture {
    /// The reader works out where lit starts in each box. Off, `black` and
    /// `white` set it for every box.
    #[serde(deserialize_with = "lenient")]
    pub auto_levels: bool,
    /// Brightness at or below this is black (0 to 255); lit starts halfway
    /// between `black` and `white`.
    #[serde(deserialize_with = "lenient")]
    pub black: u8,
    /// Brightness at or above this is white.
    #[serde(deserialize_with = "lenient")]
    pub white: u8,
    /// Lift dim light first, so dim or thin digits come out bolder.
    #[serde(deserialize_with = "lenient")]
    pub high_contrast: bool,
    /// Dark digits on a light face (LCD and printed boards) for the whole picture.
    #[serde(deserialize_with = "lenient")]
    pub invert: bool,
    /// Each box works out on its own whether its digits are light or dark.
    #[serde(deserialize_with = "lenient")]
    pub auto_invert: bool,
    /// Lean to straighten, in degrees, on top of each box's own.
    #[serde(deserialize_with = "lenient")]
    pub italic: i8,
    /// Joins lit pixels this close together: a bulb board's dots become solid bars.
    #[serde(deserialize_with = "lenient")]
    pub connectivity: u8,
    /// Thins what's lit by this many pixels.
    #[serde(deserialize_with = "lenient")]
    pub erode: u8,
    /// Thickens what's lit by this many pixels.
    #[serde(deserialize_with = "lenient")]
    pub dilate: u8,
}

impl Default for Picture {
    fn default() -> Self {
        Picture {
            auto_levels: true,
            black: 0,
            white: 255,
            high_contrast: false,
            invert: false,
            auto_invert: true,
            italic: 0,
            connectivity: 0,
            erode: 0,
            dilate: 0,
        }
    }
}

impl Picture {
    pub fn normalize(&mut self) {
        self.black = self.black.min(254);
        self.white = self.white.max(self.black + 1);
        self.italic = self.italic.clamp(-30, 30);
        self.connectivity = self.connectivity.min(10);
        self.erode = self.erode.min(10);
        self.dilate = self.dilate.min(10);
    }
}

/// A box drawn around one field on the scoreboard, in fractions of the frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReadBox {
    pub field: Option<Field>,
    #[serde(deserialize_with = "lenient")]
    pub x: f32,
    #[serde(deserialize_with = "lenient")]
    pub y: f32,
    #[serde(deserialize_with = "lenient")]
    pub w: f32,
    #[serde(deserialize_with = "lenient")]
    pub h: f32,
    #[serde(deserialize_with = "lenient")]
    pub style: DigitStyle,
    /// How many digit positions the box holds; 0 works it out.
    #[serde(deserialize_with = "lenient")]
    pub digits: u8,
    /// Seven-segment digits leaning to the right, in degrees.
    #[serde(deserialize_with = "lenient")]
    pub slant: f32,
}

impl Default for ReadBox {
    fn default() -> Self {
        ReadBox {
            field: None,
            x: 0.4,
            y: 0.4,
            w: 0.2,
            h: 0.15,
            style: DigitStyle::Segments,
            digits: 0,
            slant: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReaderSettings {
    #[serde(deserialize_with = "lenient")]
    pub enabled: bool,
    #[serde(deserialize_with = "lenient")]
    pub kind: ReaderSourceKind,
    /// Camera unique ID, or NDI source name.
    #[serde(deserialize_with = "lenient")]
    pub device: String,
    /// Video file path.
    #[serde(deserialize_with = "lenient")]
    pub path: String,
    /// Feed URL (ScoreSight serves http://127.0.0.1:18099/xml).
    #[serde(deserialize_with = "lenient")]
    pub url: String,
    /// Feed field names for each scorebug field.
    #[serde(deserialize_with = "lenient")]
    pub feed_map: BTreeMap<Field, String>,
    #[serde(deserialize_with = "lenient")]
    pub boxes: Vec<ReadBox>,
    /// How often to read, in readings per second (every frame at 30).
    #[serde(deserialize_with = "lenient")]
    pub rate: u32,
    /// How the picture is cleaned up before it's read, for every box.
    #[serde(deserialize_with = "lenient")]
    pub picture: Picture,
}

impl Default for ReaderSettings {
    fn default() -> Self {
        ReaderSettings {
            enabled: false,
            kind: ReaderSourceKind::None,
            device: String::new(),
            path: String::new(),
            url: "http://127.0.0.1:18099/xml".into(),
            feed_map: Field::ALL.iter().map(|f| (*f, f.scoresight_name().to_string())).collect(),
            boxes: Vec::new(),
            rate: 30,
            picture: Picture::default(),
        }
    }
}

impl ReaderSettings {
    pub fn normalize(&mut self) {
        self.rate = self.rate.clamp(1, 30);
        self.url = self.url.trim().to_string();
        for f in Field::ALL {
            self.feed_map.entry(f).or_insert_with(|| f.scoresight_name().to_string());
        }
        // One box per field; boxes without a field are dropped.
        let mut seen = Vec::new();
        self.boxes.retain(|b| match b.field {
            Some(f) if !seen.contains(&f) => {
                seen.push(f);
                true
            }
            _ => false,
        });
        for b in &mut self.boxes {
            b.w = b.w.clamp(0.005, 1.0);
            b.h = b.h.clamp(0.005, 1.0);
            b.x = b.x.clamp(0.0, 1.0 - b.w);
            b.y = b.y.clamp(0.0, 1.0 - b.h);
            b.digits = b.digits.min(6);
            b.slant = b.slant.clamp(-20.0, 20.0);
        }
        self.picture.normalize();
    }

    pub fn box_for(&self, f: Field) -> Option<&ReadBox> {
        self.boxes.iter().find(|b| b.field == Some(f))
    }

    /// Home and away swapped: each box now reads the other team's field.
    pub fn swap_sides(&mut self) {
        for b in &mut self.boxes {
            b.field = b.field.map(Field::swapped);
        }
        let map = self.feed_map.clone();
        for (f, name) in map {
            self.feed_map.insert(f.swapped(), name);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhoneSettings {
    /// Phones and tablets on the network can open the controls.
    #[serde(deserialize_with = "lenient")]
    pub enabled: bool,
    #[serde(deserialize_with = "lenient")]
    pub port: u16,
    /// In the control link, so only people given the link can change the score.
    #[serde(deserialize_with = "lenient")]
    pub key: String,
}

impl Default for PhoneSettings {
    fn default() -> Self {
        PhoneSettings { enabled: true, port: 18120, key: random_hex(12) }
    }
}

/// Web control: other computers on the network run Quiver in a web
/// browser, from its whole window. It's served with the phone controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WebSettings {
    #[serde(deserialize_with = "lenient")]
    pub enabled: bool,
    /// In the web control link, and typed as its access code: only people
    /// given one can run Quiver from another computer. Not the phone key, so
    /// the phone link alone can't do everything.
    #[serde(deserialize_with = "lenient")]
    pub key: String,
}

impl Default for WebSettings {
    fn default() -> Self {
        WebSettings { enabled: false, key: random_hex(12) }
    }
}

/// A key in the form keys are kept in: 16 to 64 hex digits.
fn key_ok(key: &str) -> bool {
    (16..=64).contains(&key.len()) && key.chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateSettings {
    #[serde(deserialize_with = "lenient")]
    pub auto: bool,
    #[serde(deserialize_with = "lenient")]
    pub repo: String,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings { auto: true, repo: DEFAULT_REPO.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    #[serde(deserialize_with = "lenient")]
    pub version: u32,
    #[serde(deserialize_with = "lenient")]
    pub scoreboard: ScoreboardConfig,
    /// The show: rundown, buttons, and what's on air.
    #[serde(deserialize_with = "lenient")]
    pub playout: Playout,
    #[serde(deserialize_with = "lenient")]
    pub feeds: Vec<Feed>,
    #[serde(deserialize_with = "lenient")]
    pub reader: ReaderSettings,
    #[serde(deserialize_with = "lenient")]
    pub phone: PhoneSettings,
    /// Web control (this computer's own: it isn't synced).
    #[serde(deserialize_with = "lenient")]
    pub web: WebSettings,
    /// The RTMP server's port; each feed with RTMP on is a stream key on it.
    #[serde(deserialize_with = "lenient")]
    pub rtmp_port: u16,
    /// Where to find the NDI runtime, if not in a standard place.
    #[serde(deserialize_with = "lenient")]
    pub ndi_lib_path: String,
    #[serde(deserialize_with = "lenient")]
    pub open_at_login: bool,
    #[serde(deserialize_with = "lenient")]
    pub updates: UpdateSettings,
    /// "Overlay Relay" when these settings came from it.
    #[serde(deserialize_with = "lenient")]
    pub imported_from: String,
    /// Each team's roster spreadsheet (this computer's own: it isn't synced).
    #[serde(deserialize_with = "lenient")]
    pub rosters: crate::roster::RosterLinks,
}

impl Default for Settings {
    fn default() -> Self {
        let mut feed = Feed::default();
        feed.normalize();
        let mut playout = Playout::default();
        playout.normalize();
        Settings {
            version: SETTINGS_VERSION,
            scoreboard: ScoreboardConfig::default(),
            playout,
            feeds: vec![feed],
            reader: ReaderSettings::default(),
            phone: PhoneSettings::default(),
            web: WebSettings::default(),
            rtmp_port: 1935,
            ndi_lib_path: String::new(),
            open_at_login: false,
            updates: UpdateSettings::default(),
            imported_from: String::new(),
            rosters: crate::roster::RosterLinks::default(),
        }
    }
}

pub fn new_id() -> String {
    random_hex(6)
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(48).collect();
    if out.is_empty() {
        "feed".into()
    } else {
        out
    }
}

/// Problems that keep a feed from being saved, by setting name.
pub type FeedErrors = BTreeMap<&'static str, String>;

impl Settings {
    pub fn normalize(&mut self) {
        if self.version < 3 {
            // 2.0 drew the scorebug itself, on air when the scoreboard said so;
            // now it's one of the show's graphics.
            if self.scoreboard.show.bug {
                self.playout.normalize();
                let g = self.playout.scorebug.clone();
                self.playout.serial += 1;
                self.playout.live.insert(g.layer.clone(), Live { graphic: g, serial: self.playout.serial, since: 0 });
            }
        }
        self.version = SETTINGS_VERSION;
        self.scoreboard.normalize();
        self.playout.normalize();
        for f in &mut self.feeds {
            f.normalize();
        }
        self.reader.normalize();
        self.rosters.normalize();
        if self.phone.port < 1024 {
            self.phone.port = 18120;
        }
        if !key_ok(&self.phone.key) {
            self.phone.key = random_hex(12);
        }
        if !key_ok(&self.web.key) || self.web.key.eq_ignore_ascii_case(&self.phone.key) {
            self.web.key = random_hex(12);
        }
        self.web.key.make_ascii_lowercase();
        if self.rtmp_port == 0 {
            self.rtmp_port = 1935;
        }
        if self.updates.repo.trim().is_empty() || self.updates.repo.eq_ignore_ascii_case("Artemis-AV/overlay-relay") {
            self.updates.repo = DEFAULT_REPO.into();
        }
    }

    pub fn load(path: &Path) -> Option<Settings> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut s: Settings = serde_json::from_str(&text).ok()?;
        s.normalize();
        Some(s)
    }

    /// Write atomically (a temporary file, then rename).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("settings serialize"))?;
        std::fs::rename(tmp, path)
    }

    /// Check a feed against the others before saving it.
    pub fn validate_feed(&self, f: &Feed) -> FeedErrors {
        let mut e = FeedErrors::new();
        let others = || self.feeds.iter().filter(|x| x.id != f.id);
        if f.name.is_empty() {
            e.insert("name", "Give the feed a name.".into());
        } else if others().any(|x| x.name.eq_ignore_ascii_case(&f.name)) {
            e.insert("name", "Another feed already uses this name.".into());
        }
        for l in &f.layers {
            if l.kind == LayerKind::Web && !(l.url.starts_with("https://") || l.url.starts_with("http://") || l.url.starts_with("file://")) {
                e.insert("layers", "Enter each web overlay's full URL, starting with https://.".into());
            }
        }
        if f.layers.is_empty() {
            e.insert("layers", "Add the scorebug or a web overlay.".into());
        }
        if f.srt {
            if let Some(o) = others().find(|x| x.srt && x.srt_port == f.srt_port) {
                e.insert("srtPort", format!("{} already uses port {}.", o.name, f.srt_port));
            } else if f.srt_port == self.rtmp_port || f.srt_port == self.phone.port {
                e.insert("srtPort", format!("Port {} is in use by the app. Try another.", f.srt_port));
            }
            let n = f.srt_passphrase.chars().count();
            if n > 0 && !(10..=79).contains(&n) {
                e.insert("srtPassphrase", "Use 10 to 79 characters, or leave it empty.".into());
            }
        }
        if f.rtmp && others().any(|x| x.rtmp && x.rtmp_key == f.rtmp_key) {
            e.insert("rtmpKey", "Another feed already uses this stream key.".into());
        }
        if f.display && !f.key_screen.is_empty() && f.key_screen == f.display_screen {
            e.insert("keyScreen", "Pick a different display for the key.".into());
        }
        e
    }

    /// A port for a new SRT feed.
    pub fn next_srt_port(&self, except: &str) -> u16 {
        let used: Vec<u16> = self.feeds.iter().filter(|x| x.id != except && x.srt).map(|x| x.srt_port).collect();
        (9000..=65535).find(|p| !used.contains(p)).unwrap_or(9000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_have_one_scorebug_feed_on_ndi() {
        let s = Settings::default();
        assert_eq!(s.feeds.len(), 1);
        assert_eq!(s.feeds[0].layers[0].kind, LayerKind::Graphics);
        assert!(s.feeds[0].ndi);
        assert_eq!(s.feeds[0].frame_rate(), (30000, 1001));
        assert_eq!(s.phone.key.len(), 24);
    }

    #[test]
    fn version_2_scorebug_becomes_a_live_graphic() {
        let mut s: Settings = serde_json::from_value(json!({
            "version": 2,
            "scoreboard": { "show": { "bug": true } },
            "feeds": [{ "name": "Main", "layers": [{ "kind": "scorebug" }, { "kind": "web", "url": "https://x.test/o" }] }],
        }))
        .unwrap();
        s.normalize();
        assert_eq!(s.version, SETTINGS_VERSION);
        assert_eq!(s.feeds[0].layers[0].kind, LayerKind::Graphics);
        let live = &s.playout.live["scorebug"];
        assert_eq!(live.graphic.template, crate::playout::SCOREBUG_TEMPLATE);
        assert!(live.serial > 0);
        // Once moved, going on and off air is the show's business.
        s.scoreboard.show.bug = false;
        s.normalize();
        assert!(s.playout.live.contains_key("scorebug"));
        let saved = serde_json::to_value(&s).unwrap();
        assert_eq!(saved["feeds"][0]["layers"][0]["kind"], "graphics");
    }

    #[test]
    fn the_reader_picture_loads_with_its_limits_and_old_box_clean_up_is_dropped() {
        // Boxes saved by Wednesday's test build carried their own clean-up;
        // they load as plain boxes, and the picture starts automatic.
        let mut r: ReaderSettings = serde_json::from_value(json!({
            "boxes": [{ "field": "homeScore", "x": 0.1, "y": 0.1, "w": 0.2, "h": 0.1, "black": 40, "white": 20, "level": 150, "erode": 9, "invert": "on", "ignoreGlow": false }]
        }))
        .unwrap();
        r.normalize();
        assert_eq!(r.boxes.len(), 1);
        assert_eq!(r.picture, Picture::default());
        assert_eq!(r.rate, 30);
        let mut r: ReaderSettings = serde_json::from_value(json!({
            "picture": { "autoLevels": false, "black": 200, "white": 100, "italic": 99, "connectivity": 40, "erode": "lots", "dilate": 3, "highContrast": true }
        }))
        .unwrap();
        r.normalize();
        let p = &r.picture;
        assert_eq!((p.auto_levels, p.black, p.white, p.italic, p.connectivity, p.erode, p.dilate, p.high_contrast), (false, 200, 201, 30, 10, 0, 3, true));
        assert!(p.auto_invert, "settings it doesn't name keep their defaults");
    }

    #[test]
    fn lenient_load_keeps_what_it_can() {
        let mut s: Settings = serde_json::from_value(json!({
            "feeds": [{ "name": " Main ", "fps": "31", "width": 1921, "srtLatency": 99999, "background": "green", "layers": [{ "kind": "web", "url": " https://x.test/o " }] }],
            "rtmpPort": "nope",
            "updates": { "repo": "Artemis-AV/overlay-relay" },
            "phone": { "key": "short" },
        }))
        .unwrap();
        s.normalize();
        let f = &s.feeds[0];
        assert_eq!(f.name, "Main");
        assert_eq!(f.fps, "29.97");
        assert_eq!(f.width, 1920);
        assert_eq!(f.srt_latency, 8000);
        assert_eq!(f.background, "#000000");
        assert_eq!(f.layers[0].url, "https://x.test/o");
        assert_eq!(f.rtmp_key, "main");
        assert_eq!(s.rtmp_port, 1935);
        assert_eq!(s.updates.repo, DEFAULT_REPO);
        assert_eq!(s.phone.key.len(), 24);
    }

    #[test]
    fn graphics_layers_show_a_channel() {
        let mut s: Settings = serde_json::from_value(json!({
            "feeds": [{ "name": "Board", "layers": [{ "kind": "graphics" }, { "kind": "graphics", "channel": 3 }, { "kind": "graphics", "channel": 9 }] }],
        }))
        .unwrap();
        s.normalize();
        // Settings from before channels show CG 1.
        assert_eq!(s.feeds[0].layers.iter().map(|l| l.channel).collect::<Vec<_>>(), vec![1, 3, 1]);
        assert_eq!(Feed::default().layers[0].channel, 1);
    }

    #[test]
    fn feed_validation() {
        let mut s = Settings::default();
        let mut b = Feed { name: "scorebug".into(), srt: true, srt_port: 9000, ..Feed::default() };
        b.normalize();
        let mut a = s.feeds[0].clone();
        a.srt = true;
        s.feeds[0] = a;
        let e = s.validate_feed(&b);
        assert!(e.contains_key("name"));
        assert!(e.contains_key("srtPort"));
        b.srt_passphrase = "short".into();
        assert!(s.validate_feed(&b).contains_key("srtPassphrase"));
        assert_eq!(s.next_srt_port(&b.id), 9001);
        let web = Feed { name: "Lower thirds".into(), layers: vec![Layer { kind: LayerKind::Web, url: "example.com".into(), ..Layer::default() }], ..Feed::default() };
        assert!(s.validate_feed(&web).contains_key("layers"));
    }

    #[test]
    fn bitrate_and_reader_boxes() {
        let f = Feed::default();
        assert_eq!(f.bitrate_kbps(), 6215);
        let mut r = ReaderSettings {
            boxes: vec![
                ReadBox { field: Some(Field::HomeScore), x: 0.95, w: 0.2, ..ReadBox::default() },
                ReadBox { field: Some(Field::HomeScore), ..ReadBox::default() },
                ReadBox { field: None, ..ReadBox::default() },
            ],
            ..ReaderSettings::default()
        };
        r.normalize();
        assert_eq!(r.boxes.len(), 1);
        assert!((r.boxes[0].x - 0.8).abs() < 1e-6);
        r.swap_sides();
        assert_eq!(r.boxes[0].field, Some(Field::AwayScore));
        assert_eq!(r.feed_map[&Field::HomeScore], "Away Score");
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("studio-settings-{}", random_hex(4)));
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        s.scoreboard.teams.home.name = "Hornets".into();
        s.save(&path).unwrap();
        let back = Settings::load(&path).unwrap();
        assert_eq!(back, s);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn web_control_starts_off_with_a_key_of_its_own() {
        let s = Settings::default();
        assert!(!s.web.enabled, "off until it's turned on");
        assert_eq!(s.web.key.len(), 24);
        assert_ne!(s.web.key, s.phone.key);
        // Settings from before web control load with it off and a new key.
        let mut old: Settings = serde_json::from_value(serde_json::json!({ "phone": { "enabled": true, "port": 18121, "key": "0123456789abcdef0123" } })).unwrap();
        old.normalize();
        assert!(!old.web.enabled);
        assert!(key_ok(&old.web.key));
        // A key that's missing, too short, not hex or the phone's own is replaced.
        for bad in ["", "abc", "zzzzzzzzzzzzzzzzzzzz", "0123456789ABCDEF0123"] {
            let mut s: Settings = serde_json::from_value(serde_json::json!({ "phone": { "key": "0123456789abcdef0123" }, "web": { "enabled": "yes", "key": bad } })).unwrap();
            s.normalize();
            assert!(key_ok(&s.web.key) && s.web.key != s.phone.key, "{bad:?} gave {:?}", s.web.key);
        }
        let mut s: Settings = serde_json::from_value(serde_json::json!({ "web": { "enabled": true, "key": "00112233445566778899AABB" } })).unwrap();
        s.normalize();
        assert!(s.web.enabled);
        assert_eq!(s.web.key, "00112233445566778899aabb", "kept, in the form it's typed");
    }
}
