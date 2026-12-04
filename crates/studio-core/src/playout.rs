//! The show: graphics prepared in a rundown or on buttons, and what's on air
//! on each layer.
//!
//! A graphic is a template plus the values for its fields. Taking one puts it
//! on its layer (replacing what was there); each layer holds one graphic at a
//! time, stacked in [`LAYERS`] order. The cue is the graphic Take puts on air
//! next; taking the cued rundown graphic moves the cue down the list (unless
//! asked to stay, like XPression's Read). A graphic can clear itself after a
//! number of seconds.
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

pub fn is_layer(id: &str) -> bool {
    LAYERS.iter().any(|(l, _)| *l == id)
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

/// Text from the app or a phone: no control characters but line breaks, and not too long.
fn clean_field(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    s.trim().chars().take(4000).collect()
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
    /// On air, by layer.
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
    Clear { layer: String },
    ClearAll,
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
        self.live.retain(|layer, l| is_layer(layer) && !l.graphic.template.is_empty());
        for (layer, l) in self.live.iter_mut() {
            l.graphic.normalize();
            l.graphic.layer = layer.clone();
            self.serial = self.serial.max(l.serial);
        }
        if self.find(&self.cue).is_none() {
            self.cue = self.rundown.first().map(|g| g.id.clone()).unwrap_or_default();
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

    /// The layer a graphic is on air on, if it is.
    pub fn live_layer(&self, id: &str) -> Option<&str> {
        self.live.iter().find(|(_, l)| l.graphic.id == id).map(|(k, _)| k.as_str())
    }

    pub fn is_live(&self, id: &str) -> bool {
        self.live_layer(id).is_some()
    }

    /// Put a graphic on air. Taking the cued rundown graphic moves the cue to
    /// the next one, unless `stay`.
    fn take(&mut self, id: &str, stay: bool, now: u64) -> Result<(), String> {
        let (list, g) = self.find(id).ok_or("That graphic isn't in the show any more.")?;
        let g = g.clone();
        self.serial += 1;
        self.live.insert(g.layer.clone(), Live { graphic: g.clone(), serial: self.serial, since: now });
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
                if let Some(layer) = self.live_layer(&id).map(str::to_string) {
                    self.live.remove(&layer);
                }
            }
            PlayoutAction::Toggle { item } => {
                let id = self.named(item)?;
                match self.live_layer(&id) {
                    Some(layer) => {
                        let layer = layer.to_string();
                        self.live.remove(&layer);
                    }
                    None => self.take(&id, true, now)?,
                }
            }
            PlayoutAction::Clear { layer } => {
                self.live.remove(layer);
            }
            PlayoutAction::ClearAll => self.live.clear(),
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
                // On air: change it in place, or move it if its layer changed.
                if let Some(layer) = self.live_layer(&g.id).map(str::to_string) {
                    let l = self.live.remove(&layer).unwrap_or_default();
                    let serial = if layer == g.layer { l.serial } else {
                        self.serial += 1;
                        self.serial
                    };
                    self.live.insert(g.layer.clone(), Live { graphic: g, serial, since: l.since });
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

    /// What's on air, for the graphics runtime. `scorebug_place` moves and
    /// scales the scorebug (its position from the score controls).
    /// `epoch_base` turns the times graphics went on air into wall-clock
    /// times (ms since 1970), for countdowns that started when they were taken.
    pub fn program(&self, scorebug_place: (i32, i32, u32), epoch_base: u64) -> Value {
        let layers: Vec<Value> = LAYERS.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
        let mut live = serde_json::Map::new();
        for (layer, l) in &self.live {
            let g = &l.graphic;
            let (x, y, scale) = if g.id == SCOREBUG {
                (g.x + scorebug_place.0, g.y + scorebug_place.1, (g.scale as u64 * scorebug_place.2 as u64 / 100) as u32)
            } else {
                (g.x, g.y, g.scale)
            };
            live.insert(
                layer.clone(),
                json!({ "id": g.id, "serial": l.serial, "template": g.template, "fields": g.fields, "x": x, "y": y, "scale": scale, "since": epoch_base + l.since }),
            );
        }
        json!({ "layers": layers, "live": live })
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
        p.act(&PlayoutAction::Clear { layer: "fullscreen".into() }, 0).unwrap();
        assert!(p.is_live("a") && !p.is_live("c"));
        p.act(&PlayoutAction::ClearAll, 0).unwrap();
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
        assert_eq!(prog["live"]["scorebug"]["template"], SCOREBUG_TEMPLATE);
        assert_eq!(prog["live"]["scorebug"]["y"], -808);
        assert_eq!(prog["live"]["scorebug"]["scale"], 80);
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
