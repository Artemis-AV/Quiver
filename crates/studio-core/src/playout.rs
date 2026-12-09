//! The show: graphics prepared in a rundown or on buttons, and what's on air
//! on each channel and layer.
//!
//! A graphic is a template plus the values for its fields. Taking one puts it
//! on its layer (replacing what was there); each layer holds one graphic at a
//! time, stacked in [`LAYERS`] order. The cue is the graphic Take puts on air
//! next; taking the cued rundown graphic moves the cue down the list (unless
//! asked to stay, like XPression's Read). A graphic can clear itself after a
//! number of seconds.
//!
//! There are [`CHANNELS`] channels, CG 1 to CG 4 (XPression's framebuffers):
//! each has its own set of layers, and each graphic goes to one of them.
//! Outputs choose which channel they show.
//!
//! Every graphic has a Take ID, a number the operator can type to recall it
//! (XPression's Fast Recall), unique across the scorebug, rundown and buttons.
//! Actions name graphics by id or by Take ID.
//!
//! What's on air is kept with the settings, so graphics come back after a
//! restart. Times are milliseconds on a monotonic clock, passed in.

use crate::lenient::{clean_text, lenient};
use crate::settings::new_id;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The layers, bottom to top: (id, name).
pub const LAYERS: [(&str, &str); 6] = [
    ("scorebug", "Scorebug"),
    ("bug", "Corner bug"),
    ("bug2", "Second bug"),
    ("ticker", "Ticker"),
    ("lower-third", "Lower third"),
    ("fullscreen", "Full screen"),
];

/// The scorebug's own graphic, which the score controls put on and off air.
pub const SCOREBUG: &str = "scorebug";
pub const SCOREBUG_TEMPLATE: &str = "basketball-bold";

/// The highest Take ID (five digits).
pub const MAX_TAKE: u32 = 99_999;

/// How many channels there are: CG 1 to CG 4.
pub const CHANNELS: u32 = 4;

pub fn is_layer(id: &str) -> bool {
    LAYERS.iter().any(|(l, _)| *l == id)
}

pub fn is_channel(n: u32) -> bool {
    (1..=CHANNELS).contains(&n)
}

/// What a channel is called: "CG 1".
pub fn channel_name(n: u32) -> String {
    format!("CG {n}")
}

/// The key a channel's layer is kept under in [`Playout::live`]: CG 1's are
/// the layer alone (as before there were channels, so settings read either
/// way), the others "2:lower-third".
pub fn slot(channel: u32, layer: &str) -> String {
    if channel <= 1 {
        layer.to_string()
    } else {
        format!("{channel}:{layer}")
    }
}

/// The channel and layer a key names, if it names a real one.
pub fn parse_slot(key: &str) -> Option<(u32, &str)> {
    let (channel, layer) = match key.split_once(':') {
        Some((c, l)) => (c.parse().ok()?, l),
        None => (1, key),
    };
    (is_channel(channel) && is_layer(layer)).then_some((channel, layer))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Graphic {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    /// The number typed to recall it (1 to [`MAX_TAKE`]; 0 until one is given).
    #[serde(deserialize_with = "lenient")]
    pub take: u32,
    /// What the rundown or button says (the template's name when empty).
    #[serde(deserialize_with = "lenient")]
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub template: String,
    /// The channel it goes on air on (1 to [`CHANNELS`]).
    #[serde(deserialize_with = "lenient")]
    pub channel: u32,
    #[serde(deserialize_with = "lenient")]
    pub layer: String,
    /// Values for the template's fields; missing ones use the template's defaults.
    #[serde(deserialize_with = "lenient")]
    pub fields: BTreeMap<String, String>,
    /// Seconds on air before it clears itself; 0 stays until cleared.
    #[serde(deserialize_with = "lenient")]
    pub hold: u32,
    /// Moved by this much on the 1920x1080 stage, and scaled (percent).
    #[serde(deserialize_with = "lenient")]
    pub x: i32,
    #[serde(deserialize_with = "lenient")]
    pub y: i32,
    #[serde(deserialize_with = "lenient")]
    pub scale: u32,
}

impl Default for Graphic {
    fn default() -> Self {
        Graphic {
            id: String::new(),
            take: 0,
            name: String::new(),
            template: String::new(),
            channel: 1,
            layer: "lower-third".into(),
            fields: BTreeMap::new(),
            hold: 0,
            x: 0,
            y: 0,
            scale: 100,
        }
    }
}

/// The lowest Take ID above every one in use (or the lowest free one, once
/// the numbers run out).
fn next_free(used: &std::collections::BTreeSet<u32>) -> u32 {
    let next = used.iter().next_back().map_or(1, |t| t + 1);
    if next <= MAX_TAKE {
        return next;
    }
    (1..=MAX_TAKE).find(|t| !used.contains(t)).unwrap_or(MAX_TAKE)
}

/// A channel an action names: 0 (every channel) or a real one.
fn check_channel(n: u32) -> Result<(), String> {
    if n == 0 || is_channel(n) {
        Ok(())
    } else {
        Err(format!("There's no {} (the channels are {} to {}).", channel_name(n), channel_name(1), channel_name(CHANNELS)))
    }
}

/// Text from the app or a phone: no control characters but line breaks, and not too long.
fn clean_field(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    s.trim().chars().take(4000).collect()
}

impl Playout {
    /// Every graphic the show keeps, the copies on air included, to change
    /// in place (as when a roster fills them in).
    pub fn graphics_mut(&mut self) -> impl Iterator<Item = &mut Graphic> {
        self.rundown.iter_mut().chain(self.buttons.iter_mut()).chain(self.live.values_mut().map(|l| &mut l.graphic))
    }
}

impl Graphic {
    pub fn scorebug() -> Graphic {
        Graphic {
            id: SCOREBUG.into(),
            name: "Scorebug".into(),
            template: SCOREBUG_TEMPLATE.into(),
            layer: SCOREBUG.into(),
            ..Graphic::default()
        }
    }

    pub fn normalize(&mut self) {
        if self.id.is_empty() || self.id.len() > 40 || !self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            self.id = new_id();
        }
        self.name = clean_text(&self.name, 80);
        self.template = clean_text(&self.template, 80);
        if !is_channel(self.channel) {
            self.channel = 1;
        }
        if !is_layer(&self.layer) {
            self.layer = Graphic::default().layer;
        }
        self.fields = std::mem::take(&mut self.fields)
            .into_iter()
            .filter(|(k, _)| !k.is_empty() && k.len() <= 40)
            .take(64)
            .map(|(k, v)| (k, clean_field(&v)))
            .collect();
        if self.take > MAX_TAKE {
            self.take = 0;
        }
        self.hold = self.hold.min(3600);
        self.x = self.x.clamp(-3840, 3840);
        self.y = self.y.clamp(-2160, 2160);
        self.scale = if self.scale == 0 { 100 } else { self.scale.clamp(10, 400) };
    }
}

/// A graphic on air.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Live {
    #[serde(deserialize_with = "lenient")]
    pub graphic: Graphic,
    /// Changes each time something is taken, so the same graphic taken again
    /// animates on again.
    #[serde(deserialize_with = "lenient")]
    pub serial: u64,
    /// When it went on air (not kept across restarts).
    #[serde(skip)]
    pub since: u64,
}

impl Default for Live {
    fn default() -> Self {
        Live { graphic: Graphic::default(), serial: 0, since: 0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Playout {
    #[serde(deserialize_with = "lenient")]
    pub rundown: Vec<Graphic>,
    #[serde(deserialize_with = "lenient")]
    pub buttons: Vec<Graphic>,
    #[serde(deserialize_with = "lenient")]
    pub scorebug: Graphic,
    /// The rundown graphic Take puts on air next.
    #[serde(deserialize_with = "lenient")]
    pub cue: String,
    /// On air, by channel and layer (keyed by [`slot`]).
    #[serde(deserialize_with = "lenient")]
    pub live: BTreeMap<String, Live>,
    #[serde(deserialize_with = "lenient")]
    pub serial: u64,
}

/// What the show can be asked to do. `item` names a graphic by its id or its
/// Take ID ("12").
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PlayoutAction {
    /// Put a graphic on air; with no item, the cued one. Taking the cued
    /// rundown graphic moves the cue down, unless `stay`.
    Take {
        #[serde(default)]
        item: String,
        #[serde(default)]
        stay: bool,
    },
    /// Take the cued graphic and move the cue down (XPression's Next).
    Next,
    /// Take a graphic off air; with no item, the cued one.
    Off {
        #[serde(default)]
        item: String,
    },
    /// On air if it isn't, off if it is (buttons).
    Toggle { item: String },
    /// Clear a layer on one channel, or on every channel (channel 0).
    Clear {
        layer: String,
        #[serde(default)]
        channel: u32,
    },
    /// Clear one channel, or every channel (channel 0).
    ClearAll {
        #[serde(default)]
        channel: u32,
    },
    /// Make a graphic the one Take puts on air next (any graphic, by id or Take ID).
    Cue { item: String },
    /// Move the cue down or up the rundown.
    CueNext,
    CuePrevious,
    /// Add a graphic to the rundown or the buttons, or change one (live
    /// graphics change on air).
    Save {
        item: Graphic,
        #[serde(default)]
        list: String,
    },
    Remove { item: String },
    /// Move a graphic to a position in its list.
    Move { item: String, to: usize },
}

/// Which list a graphic is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    Rundown,
    Buttons,
    Scorebug,
}

impl Playout {
    pub fn normalize(&mut self) {
        self.scorebug.id = SCOREBUG.into();
        if self.scorebug.template.is_empty() {
            self.scorebug = Graphic::scorebug();
        }
        self.scorebug.normalize();
        self.scorebug.id = SCOREBUG.into();
        self.scorebug.layer = SCOREBUG.into();
        let mut seen = std::collections::BTreeSet::from([SCOREBUG.to_string()]);
        for list in [&mut self.rundown, &mut self.buttons] {
            list.truncate(500);
            for g in list.iter_mut() {
                g.normalize();
                while !seen.insert(g.id.clone()) {
                    g.id = new_id();
                }
            }
        }
        self.assign_takes();
        // Each graphic on air knows its channel and layer from where it's kept.
        for (key, mut l) in std::mem::take(&mut self.live) {
            let Some((channel, layer)) = parse_slot(&key) else { continue };
            if l.graphic.template.is_empty() {
                continue;
            }
            l.graphic.normalize();
            l.graphic.channel = channel;
            l.graphic.layer = layer.to_string();
            self.serial = self.serial.max(l.serial);
            self.live.insert(slot(channel, layer), l);
        }
        if self.find(&self.cue).is_none() {
            self.cue = self.rundown.first().map(|g| g.id.clone()).unwrap_or_default();
        }
    }

    /// Bring the graphics on air up to date with the lists, after the lists
    /// were replaced (by sync): each changes on air in place, or moves with
    /// its channel or layer, as when it's changed here. One that's gone from
    /// the lists stays on air until it's cleared.
    pub fn refresh_live(&mut self) {
        let keys: Vec<String> = self.live.keys().cloned().collect();
        for key in keys {
            let id = self.live[&key].graphic.id.clone();
            let Some((_, g)) = self.find(&id) else { continue };
            if self.live[&key].graphic == *g {
                continue;
            }
            let g = g.clone();
            let l = self.live.remove(&key).unwrap_or_default();
            let to = slot(g.channel, &g.layer);
            let serial = if key == to {
                l.serial
            } else {
                self.serial += 1;
                self.serial
            };
            self.live.insert(to, Live { graphic: g, serial, since: l.since });
        }
    }

    /// Give every graphic a Take ID of its own, keeping the ones it has:
    /// a missing or repeated one becomes the next free number.
    fn assign_takes(&mut self) {
        let mut used = std::collections::BTreeSet::new();
        let mut missing = Vec::new();
        for (i, g) in std::iter::once(&self.scorebug).chain(&self.rundown).chain(&self.buttons).enumerate() {
            if g.take == 0 || !used.insert(g.take) {
                missing.push(i);
            }
        }
        for i in missing {
            let take = next_free(&used);
            used.insert(take);
            let g = if i == 0 {
                &mut self.scorebug
            } else if i - 1 < self.rundown.len() {
                &mut self.rundown[i - 1]
            } else {
                &mut self.buttons[i - 1 - self.rundown.len()]
            };
            g.take = take;
        }
    }

    fn takes(&self) -> std::collections::BTreeSet<u32> {
        std::iter::once(&self.scorebug).chain(&self.rundown).chain(&self.buttons).map(|g| g.take).filter(|t| *t > 0).collect()
    }

    fn all(&self) -> impl Iterator<Item = &Graphic> {
        std::iter::once(&self.scorebug).chain(&self.rundown).chain(&self.buttons)
    }

    /// The id of the graphic an action names: by id, or by Take ID.
    pub fn resolve(&self, item: &str) -> Option<String> {
        let item = item.trim();
        if item.is_empty() {
            return None;
        }
        if let Some(g) = self.all().find(|g| g.id == item) {
            return Some(g.id.clone());
        }
        let take: u32 = item.trim_start_matches('#').parse().ok()?;
        self.all().find(|g| g.take == take).map(|g| g.id.clone())
    }

    /// The graphic an action names, or the cued one when it names none.
    fn named(&self, item: &str) -> Result<String, String> {
        if item.trim().is_empty() {
            if self.cue.is_empty() {
                return Err("Nothing is cued: the rundown is empty.".into());
            }
            return Ok(self.cue.clone());
        }
        self.resolve(item).ok_or_else(|| {
            if item.trim().trim_start_matches('#').parse::<u32>().is_ok() {
                format!("There's no Take ID {}.", item.trim().trim_start_matches('#'))
            } else {
                "That graphic isn't in the show any more.".into()
            }
        })
    }

    fn find(&self, id: &str) -> Option<(List, &Graphic)> {
        if id == SCOREBUG {
            return Some((List::Scorebug, &self.scorebug));
        }
        if let Some(g) = self.rundown.iter().find(|g| g.id == id) {
            return Some((List::Rundown, g));
        }
        self.buttons.iter().find(|g| g.id == id).map(|g| (List::Buttons, g))
    }

    /// Move the cue `by` places along the rundown (from the top when the cue
    /// isn't in it).
    fn step_cue(&mut self, by: isize) {
        if self.rundown.is_empty() {
            return;
        }
        let i = match self.rundown.iter().position(|g| g.id == self.cue) {
            Some(i) => (i as isize + by).clamp(0, self.rundown.len() as isize - 1) as usize,
            None if by < 0 => self.rundown.len() - 1,
            None => 0,
        };
        self.cue = self.rundown[i].id.clone();
    }

    /// Where a graphic is on air (its [`slot`]), if it is.
    pub fn live_slot(&self, id: &str) -> Option<&str> {
        self.live.iter().find(|(_, l)| l.graphic.id == id).map(|(k, _)| k.as_str())
    }

    pub fn is_live(&self, id: &str) -> bool {
        self.live_slot(id).is_some()
    }

    /// Put a graphic on air. Taking the cued rundown graphic moves the cue to
    /// the next one, unless `stay`.
    fn take(&mut self, id: &str, stay: bool, now: u64) -> Result<(), String> {
        let (list, g) = self.find(id).ok_or("That graphic isn't in the show any more.")?;
        let g = g.clone();
        self.serial += 1;
        self.live.insert(slot(g.channel, &g.layer), Live { graphic: g.clone(), serial: self.serial, since: now });
        if !stay && list == List::Rundown && self.cue == g.id {
            let i = self.rundown.iter().position(|x| x.id == g.id).unwrap_or(0);
            if let Some(next) = self.rundown.get(i + 1) {
                self.cue = next.id.clone();
            }
        }
        Ok(())
    }

    pub fn act(&mut self, a: &PlayoutAction, now: u64) -> Result<(), String> {
        match a {
            PlayoutAction::Take { item, stay } => {
                let id = self.named(item)?;
                self.take(&id, *stay, now)?;
            }
            PlayoutAction::Next => {
                let id = self.named("")?;
                self.take(&id, false, now)?;
            }
            PlayoutAction::Off { item } => {
                let id = self.named(item)?;
                if let Some(key) = self.live_slot(&id).map(str::to_string) {
                    self.live.remove(&key);
                }
            }
            PlayoutAction::Toggle { item } => {
                let id = self.named(item)?;
                match self.live_slot(&id) {
                    Some(key) => {
                        let key = key.to_string();
                        self.live.remove(&key);
                    }
                    None => self.take(&id, true, now)?,
                }
            }
            PlayoutAction::Clear { layer, channel } => {
                check_channel(*channel)?;
                let on = |c: u32| *channel == 0 || c == *channel;
                self.live.retain(|key, _| !parse_slot(key).is_some_and(|(c, l)| l == layer && on(c)));
            }
            PlayoutAction::ClearAll { channel } => {
                check_channel(*channel)?;
                self.live.retain(|key, _| *channel != 0 && !parse_slot(key).is_some_and(|(c, _)| c == *channel));
            }
            PlayoutAction::Cue { item } => {
                if item.trim().is_empty() {
                    return Err("Say which graphic to cue.".into());
                }
                self.cue = self.named(item)?;
            }
            PlayoutAction::CueNext => self.step_cue(1),
            PlayoutAction::CuePrevious => self.step_cue(-1),
            PlayoutAction::Save { item, list } => {
                let mut g = item.clone();
                g.normalize();
                // Take IDs stay unique: a clash is refused, none gets the next free one.
                if g.take != 0 {
                    if let Some(other) = self.all().find(|x| x.take == g.take && x.id != g.id) {
                        let what = if other.name.is_empty() { other.template.clone() } else { other.name.clone() };
                        return Err(format!("Take ID {} is already “{}”.", g.take, what));
                    }
                } else {
                    g.take = match self.all().find(|x| x.id == g.id && !g.id.is_empty()) {
                        Some(x) if x.take != 0 => x.take,
                        _ => next_free(&self.takes()),
                    };
                }
                if item.id == SCOREBUG {
                    g.id = SCOREBUG.into();
                    g.layer = SCOREBUG.into();
                    self.scorebug = g.clone();
                } else if let Some(x) = self.rundown.iter_mut().chain(self.buttons.iter_mut()).find(|x| x.id == item.id && !item.id.is_empty()) {
                    *x = g.clone();
                } else {
                    if g.template.is_empty() {
                        return Err("Pick a template.".into());
                    }
                    if self.find(&g.id).is_some() {
                        g.id = new_id();
                    }
                    if list == "buttons" {
                        self.buttons.push(g.clone());
                    } else {
                        self.rundown.push(g.clone());
                        if self.cue.is_empty() {
                            self.cue = g.id.clone();
                        }
                    }
                }
                // On air: change it in place, or move it if its channel or layer changed.
                if let Some(key) = self.live_slot(&g.id).map(str::to_string) {
                    let l = self.live.remove(&key).unwrap_or_default();
                    let to = slot(g.channel, &g.layer);
                    let serial = if key == to { l.serial } else {
                        self.serial += 1;
                        self.serial
                    };
                    self.live.insert(to, Live { graphic: g, serial, since: l.since });
                }
            }
            PlayoutAction::Remove { item } => {
                if item.trim().is_empty() {
                    return Err("Say which graphic to remove.".into());
                }
                let item = self.named(item)?;
                if item == SCOREBUG {
                    return Err("The scorebug can't be removed.".into());
                }
                let was_at = self.rundown.iter().position(|g| g.id == item);
                self.rundown.retain(|g| g.id != item);
                self.buttons.retain(|g| g.id != item);
                if self.cue == item {
                    // The cue goes to the one that took its place, not back to the top.
                    let next = match was_at {
                        Some(i) => self.rundown.get(i).or(self.rundown.last()),
                        None => self.rundown.first(),
                    };
                    self.cue = next.map(|g| g.id.clone()).unwrap_or_default();
                }
            }
            PlayoutAction::Move { item, to } => {
                if item.trim().is_empty() {
                    return Err("Say which graphic to move.".into());
                }
                let item = self.named(item)?;
                for list in [&mut self.rundown, &mut self.buttons] {
                    if let Some(i) = list.iter().position(|g| g.id == item) {
                        let g = list.remove(i);
                        list.insert((*to).min(list.len()), g);
                    }
                }
            }
        }
        Ok(())
    }

    /// Clear graphics whose time is up. Returns true when anything changed.
    pub fn tick(&mut self, now: u64) -> bool {
        let before = self.live.len();
        self.live.retain(|_, l| l.graphic.hold == 0 || l.since == 0 || now < l.since + l.graphic.hold as u64 * 1000);
        self.live.len() != before
    }

    /// What's on air, for the graphics runtime: each channel's graphics by
    /// layer, `{ "channels": { "1": { "lower-third": {...} }, "2": {} ... } }`.
    /// `scorebug_place` moves and scales the scorebug (its position from the
    /// score controls). `epoch_base` turns the times graphics went on air
    /// into wall-clock times (ms since 1970), for countdowns that started
    /// when they were taken.
    pub fn program(&self, scorebug_place: (i32, i32, u32), epoch_base: u64) -> Value {
        let layers: Vec<Value> = LAYERS.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
        let mut channels: BTreeMap<u32, serde_json::Map<String, Value>> = (1..=CHANNELS).map(|c| (c, serde_json::Map::new())).collect();
        for (key, l) in &self.live {
            let Some((channel, layer)) = parse_slot(key) else { continue };
            let g = &l.graphic;
            let (x, y, scale) = if g.id == SCOREBUG {
                (g.x + scorebug_place.0, g.y + scorebug_place.1, (g.scale as u64 * scorebug_place.2 as u64 / 100) as u32)
            } else {
                (g.x, g.y, g.scale)
            };
            channels.entry(channel).or_default().insert(
                layer.to_string(),
                json!({ "id": g.id, "serial": l.serial, "template": g.template, "fields": g.fields, "x": x, "y": y, "scale": scale, "since": epoch_base + l.since }),
            );
        }
        let channels: serde_json::Map<String, Value> = channels.into_iter().map(|(c, live)| (c.to_string(), Value::Object(live))).collect();
        json!({ "layers": layers, "channels": channels })
    }

    /// What's on air, for the app: each channel's graphics by layer.
    pub fn on_air(&self) -> Value {
        let mut channels: serde_json::Map<String, Value> = (1..=CHANNELS).map(|c| (c.to_string(), json!({}))).collect();
        for (key, l) in &self.live {
            let Some((channel, layer)) = parse_slot(key) else { continue };
            channels[&channel.to_string()][layer] = json!({ "id": l.graphic.id, "serial": l.serial, "template": l.graphic.template });
        }
        Value::Object(channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: &str, layer: &str) -> Graphic {
        Graphic { id: id.into(), name: id.into(), template: "lower-third-name".into(), layer: layer.into(), ..Graphic::default() }
    }

    fn show() -> Playout {
        let mut p = Playout { rundown: vec![g("a", "lower-third"), g("b", "lower-third"), g("c", "fullscreen")], buttons: vec![g("btn", "bug")], ..Playout::default() };
        p.normalize();
        p
    }

    #[test]
    fn take_follows_the_cue_down_the_rundown() {
        let mut p = show();
        assert_eq!(p.cue, "a");
        p.act(&PlayoutAction::Take { item: String::new(), stay: false }, 0).unwrap();
        assert_eq!(p.live["lower-third"].graphic.id, "a");
        assert_eq!(p.cue, "b");
        p.act(&PlayoutAction::Take { item: String::new(), stay: false }, 0).unwrap();
        // b replaces a on the same layer, with a new serial.
        assert_eq!(p.live["lower-third"].graphic.id, "b");
        assert_eq!(p.live["lower-third"].serial, 2);
        p.act(&PlayoutAction::Take { item: String::new(), stay: false }, 0).unwrap();
        assert_eq!(p.live["fullscreen"].graphic.id, "c");
        // The end of the rundown: the cue stays on the last one.
        assert_eq!(p.cue, "c");
        p.act(&PlayoutAction::Cue { item: "a".into() }, 0).unwrap();
        assert_eq!(p.cue, "a");
        // Taking something other than the cue leaves the cue alone.
        p.act(&PlayoutAction::Take { item: "c".into(), stay: false }, 0).unwrap();
        assert_eq!(p.cue, "a");
    }

    #[test]
    fn buttons_toggle_and_layers_clear() {
        let mut p = show();
        p.act(&PlayoutAction::Toggle { item: "btn".into() }, 0).unwrap();
        assert!(p.is_live("btn"));
        p.act(&PlayoutAction::Toggle { item: "btn".into() }, 0).unwrap();
        assert!(!p.is_live("btn"));
        p.act(&PlayoutAction::Take { item: "a".into(), stay: false }, 0).unwrap();
        p.act(&PlayoutAction::Take { item: "c".into(), stay: false }, 0).unwrap();
        p.act(&PlayoutAction::Clear { layer: "fullscreen".into(), channel: 0 }, 0).unwrap();
        assert!(p.is_live("a") && !p.is_live("c"));
        p.act(&PlayoutAction::ClearAll { channel: 0 }, 0).unwrap();
        assert!(p.live.is_empty());
        assert!(p.act(&PlayoutAction::Take { item: "nope".into(), stay: false }, 0).is_err());
    }

    #[test]
    fn saving_a_live_graphic_changes_it_on_air() {
        let mut p = show();
        p.act(&PlayoutAction::Take { item: "a".into(), stay: false }, 0).unwrap();
        let serial = p.live["lower-third"].serial;
        let mut a = g("a", "lower-third");
        a.fields.insert("name".into(), "Pat Jones\u{7}".into());
        p.act(&PlayoutAction::Save { item: a.clone(), list: String::new() }, 0).unwrap();
        let l = &p.live["lower-third"];
        assert_eq!(l.graphic.fields["name"], "Pat Jones");
        assert_eq!(l.serial, serial, "updated in place, not taken again");
        // Moved to another layer: off the old one, on the new one.
        a.layer = "fullscreen".into();
        p.act(&PlayoutAction::Save { item: a, list: String::new() }, 0).unwrap();
        assert!(!p.live.contains_key("lower-third"));
        assert!(p.live["fullscreen"].serial > serial);
    }

    #[test]
    fn new_graphics_go_to_their_list_with_unique_ids() {
        let mut p = show();
        let mut new = g("", "lower-third");
        p.act(&PlayoutAction::Save { item: new.clone(), list: "buttons".into() }, 0).unwrap();
        assert_eq!(p.buttons.len(), 2);
        assert!(!p.buttons[1].id.is_empty());
        new.id = "a".into();
        new.name = "changed".into();
        p.act(&PlayoutAction::Save { item: new, list: String::new() }, 0).unwrap();
        assert_eq!(p.rundown[0].name, "changed", "an existing id changes that graphic");
        p.act(&PlayoutAction::Move { item: "c".into(), to: 0 }, 0).unwrap();
        assert_eq!(p.rundown[0].id, "c");
        p.act(&PlayoutAction::Remove { item: "c".into() }, 0).unwrap();
        assert_eq!(p.rundown.len(), 2);
        assert!(p.act(&PlayoutAction::Remove { item: SCOREBUG.into() }, 0).is_err());
        // Removing the cued one cues the one that took its place, or the new last one.
        let ids = |p: &Playout| p.rundown.iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&p), ["a", "b"]);
        p.act(&PlayoutAction::Cue { item: "a".into() }, 0).unwrap();
        p.act(&PlayoutAction::Remove { item: "a".into() }, 0).unwrap();
        assert_eq!(p.cue, "b");
        p.act(&PlayoutAction::Save { item: g("d", "lower-third"), list: String::new() }, 0).unwrap();
        p.act(&PlayoutAction::Cue { item: "d".into() }, 0).unwrap();
        p.act(&PlayoutAction::Remove { item: "d".into() }, 0).unwrap();
        assert_eq!(p.cue, "b", "the last one gone: the cue goes up to the new last");
        let empty = Graphic { template: String::new(), ..g("", "bug") };
        assert!(p.act(&PlayoutAction::Save { item: empty, list: String::new() }, 0).is_err());
    }

    #[test]
    fn held_graphics_clear_themselves() {
        let mut p = show();
        let mut btn = g("btn", "bug");
        btn.hold = 5;
        p.act(&PlayoutAction::Save { item: btn, list: String::new() }, 0).unwrap();
        p.act(&PlayoutAction::Take { item: "btn".into(), stay: false }, 1_000).unwrap();
        assert!(!p.tick(5_999));
        assert!(p.tick(6_000));
        assert!(!p.is_live("btn"));
    }

    #[test]
    fn the_scorebug_is_placed_by_the_score_controls() {
        let mut p = show();
        p.act(&PlayoutAction::Take { item: SCOREBUG.into(), stay: false }, 0).unwrap();
        let prog = p.program((10, -808, 80), 1_000_000);
        assert_eq!(prog["channels"]["1"]["scorebug"]["template"], SCOREBUG_TEMPLATE);
        assert_eq!(prog["channels"]["1"]["scorebug"]["y"], -808);
        assert_eq!(prog["channels"]["1"]["scorebug"]["scale"], 80);
        assert_eq!(prog["channels"]["2"], json!({}), "every channel is there, empty or not");
        assert_eq!(prog["layers"].as_array().unwrap().len(), LAYERS.len());
    }

    #[test]
    fn every_graphic_gets_its_own_take_id() {
        let mut p = show();
        // The scorebug first, then the rundown, then the buttons.
        assert_eq!(p.scorebug.take, 1);
        assert_eq!(p.rundown.iter().map(|g| g.take).collect::<Vec<_>>(), vec![2, 3, 4]);
        assert_eq!(p.buttons[0].take, 5);
        // A new graphic gets the next number; a clash is refused.
        p.act(&PlayoutAction::Save { item: g("", "lower-third"), list: String::new() }, 0).unwrap();
        assert_eq!(p.rundown[3].take, 6);
        let mut clash = p.rundown[0].clone();
        clash.take = 5;
        let e = p.act(&PlayoutAction::Save { item: clash, list: String::new() }, 0).unwrap_err();
        assert!(e.contains("Take ID 5"), "{e}");
        // Renumbering to a free number is fine, and saving without one keeps it.
        let mut a = p.rundown[0].clone();
        a.take = 1001;
        p.act(&PlayoutAction::Save { item: a.clone(), list: String::new() }, 0).unwrap();
        a.take = 0;
        p.act(&PlayoutAction::Save { item: a, list: String::new() }, 0).unwrap();
        assert_eq!(p.rundown[0].take, 1001);
        // Repeated or missing ones in settings are renumbered after the highest.
        p.rundown[1].take = 1001;
        p.buttons[0].take = 0;
        p.normalize();
        assert_eq!(p.rundown[0].take, 1001);
        assert_eq!((p.rundown[1].take, p.buttons[0].take), (1002, 1003));
    }

    #[test]
    fn fast_recall_and_the_xpression_keys() {
        let mut p = show();
        // Recall by Take ID: cue it, take it and stay (Enter), take it off (minus).
        p.act(&PlayoutAction::Cue { item: "3".into() }, 0).unwrap();
        assert_eq!(p.cue, "b");
        p.act(&PlayoutAction::Take { item: String::new(), stay: true }, 0).unwrap();
        assert!(p.is_live("b"));
        assert_eq!(p.cue, "b", "Read leaves the cue where it is");
        p.act(&PlayoutAction::Off { item: String::new() }, 0).unwrap();
        assert!(!p.is_live("b"));
        // Next takes the cue and moves down; the arrows move the cue.
        p.act(&PlayoutAction::Next, 0).unwrap();
        assert!(p.is_live("b"));
        assert_eq!(p.cue, "c");
        p.act(&PlayoutAction::CuePrevious, 0).unwrap();
        p.act(&PlayoutAction::CuePrevious, 0).unwrap();
        p.act(&PlayoutAction::CuePrevious, 0).unwrap();
        assert_eq!(p.cue, "a", "the cue stops at the top");
        p.act(&PlayoutAction::CueNext, 0).unwrap();
        assert_eq!(p.cue, "b");
        // Buttons and the scorebug can be recalled too; Next doesn't move past them.
        p.act(&PlayoutAction::Cue { item: "5".into() }, 0).unwrap();
        assert_eq!(p.cue, "btn");
        p.act(&PlayoutAction::Next, 0).unwrap();
        assert!(p.is_live("btn"));
        assert_eq!(p.cue, "btn");
        p.act(&PlayoutAction::CueNext, 0).unwrap();
        assert_eq!(p.cue, "a", "from a button, the arrows go back to the rundown");
        // Any action can name a graphic by its Take ID.
        p.act(&PlayoutAction::Take { item: "1".into(), stay: false }, 0).unwrap();
        assert!(p.is_live(SCOREBUG));
        p.act(&PlayoutAction::Toggle { item: "#1".into() }, 0).unwrap();
        assert!(!p.is_live(SCOREBUG));
        let e = p.act(&PlayoutAction::Cue { item: "77".into() }, 0).unwrap_err();
        assert_eq!(e, "There's no Take ID 77.");
        assert!(p.act(&PlayoutAction::Remove { item: String::new() }, 0).is_err(), "removing needs a graphic named");
    }

    #[test]
    fn each_channel_has_its_own_layers() {
        let mut p = show();
        let mut b = g("b", "lower-third");
        b.channel = 2;
        p.act(&PlayoutAction::Save { item: b, list: String::new() }, 0).unwrap();
        // A lower third on CG 1 and another on CG 2, on air together.
        p.act(&PlayoutAction::Take { item: "a".into(), stay: false }, 0).unwrap();
        p.act(&PlayoutAction::Take { item: "b".into(), stay: false }, 0).unwrap();
        assert_eq!(p.live["lower-third"].graphic.id, "a", "CG 1 is kept as before channels");
        assert_eq!(p.live["2:lower-third"].graphic.id, "b");
        let prog = p.program((0, 0, 100), 0);
        assert_eq!(prog["channels"]["1"]["lower-third"]["id"], "a");
        assert_eq!(prog["channels"]["2"]["lower-third"]["id"], "b");
        assert_eq!(p.on_air()["2"]["lower-third"]["id"], "b");
        // Clearing a layer on one channel leaves the other.
        p.act(&PlayoutAction::Clear { layer: "lower-third".into(), channel: 2 }, 0).unwrap();
        assert!(p.is_live("a") && !p.is_live("b"));
        // A channel clears on its own; with no channel, everything clears.
        p.act(&PlayoutAction::Take { item: "b".into(), stay: false }, 0).unwrap();
        p.act(&PlayoutAction::Take { item: "c".into(), stay: false }, 0).unwrap();
        p.act(&PlayoutAction::ClearAll { channel: 1 }, 0).unwrap();
        assert!(!p.is_live("a") && !p.is_live("c") && p.is_live("b"));
        p.act(&PlayoutAction::Take { item: "a".into(), stay: false }, 0).unwrap();
        p.act(&PlayoutAction::Clear { layer: "lower-third".into(), channel: 0 }, 0).unwrap();
        assert!(p.live.is_empty(), "a layer with no channel clears on every channel");
        let e = p.act(&PlayoutAction::ClearAll { channel: 7 }, 0).unwrap_err();
        assert_eq!(e, "There's no CG 7 (the channels are CG 1 to CG 4).");
        // Buttons and Off work on whichever channel a graphic is on.
        p.act(&PlayoutAction::Toggle { item: "b".into() }, 0).unwrap();
        assert!(p.live.contains_key("2:lower-third"));
        p.act(&PlayoutAction::Off { item: "b".into() }, 0).unwrap();
        assert!(p.live.is_empty());
    }

    #[test]
    fn saving_moves_a_live_graphic_to_its_new_channel() {
        let mut p = show();
        p.act(&PlayoutAction::Take { item: "a".into(), stay: false }, 0).unwrap();
        let serial = p.live["lower-third"].serial;
        let mut a = p.rundown[0].clone();
        a.channel = 3;
        p.act(&PlayoutAction::Save { item: a.clone(), list: String::new() }, 0).unwrap();
        assert!(!p.live.contains_key("lower-third"));
        assert!(p.live["3:lower-third"].serial > serial, "off one channel and on the other");
        assert_eq!(p.live["3:lower-third"].graphic.channel, 3);
        // A channel that doesn't exist is CG 1.
        a.channel = 9;
        p.act(&PlayoutAction::Save { item: a, list: String::new() }, 0).unwrap();
        assert_eq!(p.rundown[0].channel, 1);
        assert!(p.live.contains_key("lower-third"));
    }

    #[test]
    fn channels_read_from_settings() {
        let mut p: Playout = serde_json::from_value(json!({
            "rundown": [{ "id": "a", "template": "t", "channel": 2 }, { "id": "b", "template": "t", "channel": "two" }, { "id": "c", "template": "t", "channel": 5 }],
            "live": {
                "lower-third": { "graphic": { "id": "x", "template": "t", "channel": 3 }, "serial": 2 },
                "3:fullscreen": { "graphic": { "id": "y", "template": "t" }, "serial": 9 },
                "1:bug": { "graphic": { "id": "z", "template": "t" } },
                "9:bug": { "graphic": { "id": "w", "template": "t" } },
                "2:nowhere": { "graphic": { "id": "v", "template": "t" } },
            },
        }))
        .unwrap();
        p.normalize();
        assert_eq!(p.rundown.iter().map(|g| g.channel).collect::<Vec<_>>(), vec![2, 1, 1]);
        // Where a graphic is kept says its channel; CG 1's keys are the layer alone.
        assert_eq!(p.live.keys().collect::<Vec<_>>(), vec!["3:fullscreen", "bug", "lower-third"]);
        assert_eq!((p.live["lower-third"].graphic.channel, p.live["3:fullscreen"].graphic.channel), (1, 3));
        assert_eq!(p.serial, 9);
        assert_eq!(parse_slot("4:ticker"), Some((4, "ticker")));
        assert_eq!(parse_slot("0:ticker"), None);
        assert_eq!(slot(1, "ticker"), "ticker");
    }

    #[test]
    fn reads_bad_settings_leniently() {
        let p: Playout = serde_json::from_value(json!({
            "rundown": [{ "id": "x y", "template": "t", "layer": "nowhere", "fields": { "a": 5 } }, { "id": "dup" }, { "id": "dup" }],
            "live": { "nowhere": { "graphic": { "template": "t" } }, "bug": { "graphic": { "template": "t" }, "serial": 7 } },
            "cue": "gone",
        }))
        .unwrap();
        let mut p = p;
        p.normalize();
        assert_ne!(p.rundown[0].id, "x y");
        assert_eq!(p.rundown[0].layer, "lower-third");
        assert_ne!(p.rundown[1].id, p.rundown[2].id);
        assert_eq!(p.live.len(), 1);
        assert_eq!(p.serial, 7);
        assert_eq!(p.cue, p.rundown[0].id);
        assert_eq!(p.scorebug.template, SCOREBUG_TEMPLATE);
    }
}
