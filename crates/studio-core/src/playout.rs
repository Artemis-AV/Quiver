//! The show: graphics prepared in a rundown or on buttons, and what's on air
//! on each layer.
//!
//! A graphic is a template plus the values for its fields. Taking one puts it
//! on its layer (replacing what was there); each layer holds one graphic at a
//! time, stacked in [`LAYERS`] order. The rundown has a cue: the graphic Take
//! puts on air next, which then moves down the list. A graphic can clear
//! itself after a number of seconds.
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

pub fn is_layer(id: &str) -> bool {
    LAYERS.iter().any(|(l, _)| *l == id)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Graphic {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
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

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PlayoutAction {
    /// Put a graphic on air; with no id, the cued rundown graphic.
    Take {
        #[serde(default)]
        item: String,
    },
    /// On air if it isn't, off if it is (buttons).
    Toggle { item: String },
    Clear { layer: String },
    ClearAll,
    Cue { item: String },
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
        self.live.retain(|layer, l| is_layer(layer) && !l.graphic.template.is_empty());
        for (layer, l) in self.live.iter_mut() {
            l.graphic.normalize();
            l.graphic.layer = layer.clone();
            self.serial = self.serial.max(l.serial);
        }
        if !self.rundown.iter().any(|g| g.id == self.cue) {
            self.cue = self.rundown.first().map(|g| g.id.clone()).unwrap_or_default();
        }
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

    /// The layer a graphic is on air on, if it is.
    pub fn live_layer(&self, id: &str) -> Option<&str> {
        self.live.iter().find(|(_, l)| l.graphic.id == id).map(|(k, _)| k.as_str())
    }

    pub fn is_live(&self, id: &str) -> bool {
        self.live_layer(id).is_some()
    }

    fn take(&mut self, id: &str, now: u64) -> Result<(), String> {
        let (list, g) = self.find(id).ok_or("That graphic isn't in the show any more.")?;
        let g = g.clone();
        self.serial += 1;
        self.live.insert(g.layer.clone(), Live { graphic: g.clone(), serial: self.serial, since: now });
        if list == List::Rundown && self.cue == g.id {
            let i = self.rundown.iter().position(|x| x.id == g.id).unwrap_or(0);
            if let Some(next) = self.rundown.get(i + 1) {
                self.cue = next.id.clone();
            }
        }
        Ok(())
    }

    pub fn act(&mut self, a: &PlayoutAction, now: u64) -> Result<(), String> {
        match a {
            PlayoutAction::Take { item } => {
                let id = if item.is_empty() { self.cue.clone() } else { item.clone() };
                if id.is_empty() {
                    return Err("The rundown is empty.".into());
                }
                self.take(&id, now)?;
            }
            PlayoutAction::Toggle { item } => match self.live_layer(item) {
                Some(layer) => {
                    let layer = layer.to_string();
                    self.live.remove(&layer);
                }
                None => self.take(item, now)?,
            },
            PlayoutAction::Clear { layer } => {
                self.live.remove(layer);
            }
            PlayoutAction::ClearAll => self.live.clear(),
            PlayoutAction::Cue { item } => {
                if !self.rundown.iter().any(|g| &g.id == item) {
                    return Err("That graphic isn't in the rundown.".into());
                }
                self.cue = item.clone();
            }
            PlayoutAction::Save { item, list } => {
                let mut g = item.clone();
                g.normalize();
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
                if item == SCOREBUG {
                    return Err("The scorebug can't be removed.".into());
                }
                self.rundown.retain(|g| &g.id != item);
                self.buttons.retain(|g| &g.id != item);
                if &self.cue == item {
                    self.cue = self.rundown.first().map(|g| g.id.clone()).unwrap_or_default();
                }
            }
            PlayoutAction::Move { item, to } => {
                for list in [&mut self.rundown, &mut self.buttons] {
                    if let Some(i) = list.iter().position(|g| &g.id == item) {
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
    pub fn program(&self, scorebug_place: (i32, i32, u32)) -> Value {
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
                json!({ "id": g.id, "serial": l.serial, "template": g.template, "fields": g.fields, "x": x, "y": y, "scale": scale }),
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
        p.act(&PlayoutAction::Take { item: String::new() }, 0).unwrap();
        assert_eq!(p.live["lower-third"].graphic.id, "a");
        assert_eq!(p.cue, "b");
        p.act(&PlayoutAction::Take { item: String::new() }, 0).unwrap();
        // b replaces a on the same layer, with a new serial.
        assert_eq!(p.live["lower-third"].graphic.id, "b");
        assert_eq!(p.live["lower-third"].serial, 2);
        p.act(&PlayoutAction::Take { item: String::new() }, 0).unwrap();
        assert_eq!(p.live["fullscreen"].graphic.id, "c");
        // The end of the rundown: the cue stays on the last one.
        assert_eq!(p.cue, "c");
        p.act(&PlayoutAction::Cue { item: "a".into() }, 0).unwrap();
        assert_eq!(p.cue, "a");
        // Taking something other than the cue leaves the cue alone.
        p.act(&PlayoutAction::Take { item: "c".into() }, 0).unwrap();
        assert_eq!(p.cue, "a");
    }

    #[test]
    fn buttons_toggle_and_layers_clear() {
        let mut p = show();
        p.act(&PlayoutAction::Toggle { item: "btn".into() }, 0).unwrap();
        assert!(p.is_live("btn"));
        p.act(&PlayoutAction::Toggle { item: "btn".into() }, 0).unwrap();
        assert!(!p.is_live("btn"));
        p.act(&PlayoutAction::Take { item: "a".into() }, 0).unwrap();
        p.act(&PlayoutAction::Take { item: "c".into() }, 0).unwrap();
        p.act(&PlayoutAction::Clear { layer: "fullscreen".into() }, 0).unwrap();
        assert!(p.is_live("a") && !p.is_live("c"));
        p.act(&PlayoutAction::ClearAll, 0).unwrap();
        assert!(p.live.is_empty());
        assert!(p.act(&PlayoutAction::Take { item: "nope".into() }, 0).is_err());
    }

    #[test]
    fn saving_a_live_graphic_changes_it_on_air() {
        let mut p = show();
        p.act(&PlayoutAction::Take { item: "a".into() }, 0).unwrap();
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
        let empty = Graphic { template: String::new(), ..g("", "bug") };
        assert!(p.act(&PlayoutAction::Save { item: empty, list: String::new() }, 0).is_err());
    }

    #[test]
    fn held_graphics_clear_themselves() {
        let mut p = show();
        let mut btn = g("btn", "bug");
        btn.hold = 5;
        p.act(&PlayoutAction::Save { item: btn, list: String::new() }, 0).unwrap();
        p.act(&PlayoutAction::Take { item: "btn".into() }, 1_000).unwrap();
        assert!(!p.tick(5_999));
        assert!(p.tick(6_000));
        assert!(!p.is_live("btn"));
    }

    #[test]
    fn the_scorebug_is_placed_by_the_score_controls() {
        let mut p = show();
        p.act(&PlayoutAction::Take { item: SCOREBUG.into() }, 0).unwrap();
        let prog = p.program((10, -808, 80));
        assert_eq!(prog["live"]["scorebug"]["template"], SCOREBUG_TEMPLATE);
        assert_eq!(prog["live"]["scorebug"]["y"], -808);
        assert_eq!(prog["live"]["scorebug"]["scale"], 80);
        assert_eq!(prog["layers"].as_array().unwrap().len(), LAYERS.len());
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
