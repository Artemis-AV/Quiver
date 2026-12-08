//! The library: what Quiver keeps in someone's Artemis AV account when sync
//! is on, and how a computer's own copy and the account's come together.
//!
//! The library is a list of items, each the SHA-256 of a file: the show's
//! graphics (`show`), the scoreboard's setup (`scoreboard`), each template made
//! or changed in the designer (`template:<id>`), each picture
//! (`picture:<file>`) and each team logo (`logo:<file>`). A computer
//! remembers the list it last agreed with the account on (the base), so it can
//! tell who changed what since: its own changes go up, the account's come down,
//! and an item changed on both sides is merged (the show, graphic by graphic) or
//! kept twice (a template), or the account's wins (the rest).
//!
//! What's on air, the game itself (scores, clock), outputs, the reader and
//! everything else about one computer stay on that computer.

use crate::playout::{Graphic, Playout};
use crate::scoreboard::ScoreboardConfig;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: u32 = 1;

/// One item: the file it is, by SHA-256, and where it last changed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub hash: String,
    pub size: u64,
    /// When it last changed (seconds since 1970), and on which computer.
    pub at: u64,
    pub by: String,
}

/// The library's list of items, by key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub format: u32,
    pub items: BTreeMap<String, Item>,
}

impl List {
    pub fn new(items: BTreeMap<String, Item>) -> List {
        List { format: FORMAT, items }
    }

    /// Each item's hash, by key.
    pub fn hashes(&self) -> BTreeMap<String, String> {
        self.items.iter().map(|(k, i)| (k.clone(), i.hash.clone())).collect()
    }
}

/// The parts a computer can choose to sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// The show's graphics, the templates and the pictures.
    Graphics,
    /// The teams (names, colors, logos), the sport and the scorebug's look.
    Teams,
}

/// The part an item belongs to; None for an item this version of Quiver
/// doesn't know (from a newer one), which it leaves as it is.
pub fn part_of(key: &str) -> Option<Part> {
    match key.split_once(':').map_or(key, |(kind, _)| kind) {
        "show" | "template" | "picture" => Some(Part::Graphics),
        "scoreboard" | "logo" => Some(Part::Teams),
        _ => None,
    }
}

/// What to do here with an item to agree with the account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Use the account's (new or changed here), or delete it here (None).
    Take(Option<Item>),
    /// The show changed on both sides: merge them, graphic by graphic.
    Merge(Item),
    /// A template changed on both sides: keep this computer's as a copy,
    /// and use the account's.
    KeepBoth(Item),
}

/// Compare this computer's items with the account's, against the list they
/// last agreed on (all three as hashes by key), for the parts this computer
/// syncs. Items only this computer changed aren't listed: they go up with the
/// next list.
pub fn plan(base: &BTreeMap<String, String>, local: &BTreeMap<String, String>, remote: &List, parts: &BTreeSet<Part>) -> BTreeMap<String, Step> {
    let keys: BTreeSet<&String> = base.keys().chain(local.keys()).chain(remote.items.keys()).collect();
    let mut steps = BTreeMap::new();
    for key in keys {
        if !part_of(key).is_some_and(|p| parts.contains(&p)) {
            continue;
        }
        let (b, l, r) = (base.get(key), local.get(key), remote.items.get(key));
        let r_hash = r.map(|i| &i.hash);
        if l == r_hash || r_hash == b {
            // The same on both sides, or only changed here.
            continue;
        }
        if l == b {
            steps.insert(key.clone(), Step::Take(r.cloned()));
            continue;
        }
        // Changed on both sides.
        let step = match (l, r) {
            // Deleted here but changed there (or the other way round): the change wins.
            (None, Some(r)) => Step::Take(Some(r.clone())),
            (Some(_), None) => continue,
            (Some(_), Some(r)) if key == "show" => Step::Merge(r.clone()),
            (Some(_), Some(r)) if key.starts_with("template:") => Step::KeepBoth(r.clone()),
            (Some(_), Some(r)) => Step::Take(Some(r.clone())),
            (None, None) => continue,
        };
        steps.insert(key.clone(), step);
    }
    steps
}

/// The list to put in the account once this computer has taken the account's
/// changes: its own items for the parts it syncs, and the account's for the
/// rest (parts it doesn't sync, and items it doesn't know).
pub fn combine(remote: &List, local: &BTreeMap<String, Item>, parts: &BTreeSet<Part>) -> List {
    let synced = |k: &str| part_of(k).is_some_and(|p| parts.contains(&p));
    let mut items: BTreeMap<String, Item> = remote.items.iter().filter(|(k, _)| !synced(k)).map(|(k, i)| (k.clone(), i.clone())).collect();
    for (k, i) in local {
        if synced(k) {
            // Keep the account's note of where it changed when it's the same file.
            let same = remote.items.get(k).filter(|r| r.hash == i.hash);
            items.insert(k.clone(), same.cloned().unwrap_or_else(|| i.clone()));
        }
    }
    List::new(items)
}

/// Whether two lists have the same items (ignoring where they changed).
pub fn same_items(a: &List, b: &List) -> bool {
    a.hashes() == b.hashes()
}

// ----- the show -----

/// The show as it syncs: the rundown, the buttons and the scorebug's settings.
/// What's on air, and what's cued, belong to each computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    pub rundown: Vec<Graphic>,
    pub buttons: Vec<Graphic>,
    pub scorebug: Graphic,
}

impl Show {
    pub fn of(p: &Playout) -> Show {
        Show { rundown: p.rundown.clone(), buttons: p.buttons.clone(), scorebug: p.scorebug.clone() }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("the show serializes")
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Show> {
        serde_json::from_slice(bytes).ok()
    }

    /// Put this show's lists into a playout, keeping what's on air and cued
    /// there. A graphic on air that changed, changes on air.
    pub fn apply_to(&self, p: &mut Playout) {
        p.rundown = self.rundown.clone();
        p.buttons = self.buttons.clone();
        p.scorebug = self.scorebug.clone();
        p.normalize();
        p.refresh_live();
    }
}

/// A graphic and which list it's in (0 the rundown, 1 the buttons).
type Placed<'a> = (u8, &'a Graphic);

fn index(s: &Show) -> BTreeMap<&str, Placed<'_>> {
    let mut m = BTreeMap::new();
    for (list, gs) in [(0u8, &s.rundown), (1u8, &s.buttons)] {
        for g in gs {
            m.insert(g.id.as_str(), (list, g));
        }
    }
    m
}

/// Merge a show changed both here (`local`) and in the account (`remote`)
/// since `base` (None on a computer's first sync), graphic by graphic: each
/// side's additions, deletions and changes are kept. A graphic changed on both
/// sides keeps the account's version, with this computer's added after it as a
/// copy, named by `copy_name`. Returns the merged show (not yet normalized:
/// repeated Take IDs are sorted out when it's applied).
pub fn merge_show(base: Option<&Show>, local: &Show, remote: &Show, copy_name: impl Fn(&Graphic) -> String) -> Show {
    let empty = Show::default();
    let base = base.unwrap_or(&empty);
    let (b, l, r) = (index(base), index(local), index(remote));
    let mut ids: BTreeSet<&str> = b.keys().chain(l.keys()).chain(r.keys()).copied().collect();
    // On a first sync, a graphic made on both computers is kept once (the
    // account's): `same` says which of theirs each of ours is.
    let mut same: BTreeMap<String, String> = BTreeMap::new();
    if b.is_empty() {
        let plain = |g: &Graphic| Graphic { id: String::new(), take: 0, ..g.clone() };
        for (id, (list, g)) in &l {
            if r.contains_key(id) {
                continue;
            }
            if let Some((theirs, _)) = r.iter().find(|(rid, (rl, rg))| rl == list && plain(rg) == plain(g) && !l.contains_key(*rid)) {
                same.insert(id.to_string(), theirs.to_string());
            }
        }
        ids.retain(|id| !same.contains_key(*id));
    }
    let mut kept: BTreeMap<String, (u8, Graphic)> = BTreeMap::new();
    // Copies of graphics changed on both sides: (the original's id, its list, the copy).
    let mut copies: Vec<(String, u8, Graphic)> = Vec::new();
    let mut taken: BTreeSet<String> = ids.iter().map(|s| s.to_string()).collect();
    for id in &ids {
        let (bi, li, ri) = (b.get(id), l.get(id), r.get(id));
        let pick = if li == ri || ri == bi {
            li
        } else if li == bi {
            ri
        } else {
            match (li, ri) {
                (Some((list, g)), Some(_)) => {
                    let mut copy = (*g).clone();
                    copy.id = loop {
                        let fresh = crate::settings::new_id();
                        if taken.insert(fresh.clone()) {
                            break fresh;
                        }
                    };
                    copy.take = 0;
                    copy.name = copy_name(g);
                    copies.push((id.to_string(), *list, copy));
                    ri
                }
                (None, _) => ri,
                (_, None) => li,
            }
        };
        if let Some((list, g)) = pick {
            kept.insert(id.to_string(), (*list, (*g).clone()));
        }
    }
    let order = |list: u8| -> Vec<Graphic> {
        let in_list = |id: &str| kept.get(id).is_some_and(|(l, _)| *l == list);
        let remote_list = if list == 0 { &remote.rundown } else { &remote.buttons };
        let local_list = if list == 0 { &local.rundown } else { &local.buttons };
        // The account's order, then what's new here, each after the graphic it
        // follows here (or first, if nothing does).
        let mut ids: Vec<String> = remote_list.iter().map(|g| g.id.clone()).filter(|id| in_list(id)).collect();
        let mut prev: Option<String> = None;
        for g in local_list {
            let id = same.get(&g.id).unwrap_or(&g.id);
            if in_list(id) && !ids.contains(id) {
                let at = prev.as_ref().and_then(|p| ids.iter().position(|x| x == p)).map_or(0, |i| i + 1);
                ids.insert(at, id.clone());
            }
            if ids.contains(id) {
                prev = Some(id.clone());
            }
        }
        for (id, (l, _)) in &kept {
            if *l == list && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        let mut out: Vec<Graphic> = ids.iter().map(|id| kept[id].1.clone()).collect();
        for (orig, l, copy) in &copies {
            if *l == list {
                let at = out.iter().position(|g| &g.id == orig).map_or(out.len(), |i| i + 1);
                out.insert(at, copy.clone());
            }
        }
        out
    };
    let (bs, ls, rs) = (&base.scorebug, &local.scorebug, &remote.scorebug);
    let scorebug = if ls == rs || rs == bs { ls.clone() } else { rs.clone() };
    Show { rundown: order(0), buttons: order(1), scorebug }
}

// ----- the scoreboard's setup -----

/// The scoreboard settings that sync: the sport, the teams (with their logos),
/// the scorebug's caption, placement and what it shows, and the game's rules.
/// Not the game itself, which fields the reader reads, or whether the scorebug
/// is on air.
const SETUP_KEYS: [&str; 8] = ["sport", "teams", "caption", "bonusAt", "resetFoulsEachPeriod", "periodLength", "layout", "timeouts"];

/// The scoreboard's setup, as it syncs.
pub fn setup_of(cfg: &ScoreboardConfig) -> Value {
    let all = serde_json::to_value(cfg).expect("the scoreboard serializes");
    let mut out = serde_json::Map::new();
    for k in SETUP_KEYS {
        if let Some(v) = all.get(k) {
            out.insert(k.to_string(), v.clone());
        }
    }
    let mut show = all.get("show").cloned().unwrap_or_else(|| json!({}));
    if let Some(o) = show.as_object_mut() {
        o.remove("bug");
    }
    out.insert("show".into(), show);
    Value::Object(out)
}

pub fn setup_bytes(cfg: &ScoreboardConfig) -> Vec<u8> {
    serde_json::to_vec(&setup_of(cfg)).expect("the setup serializes")
}

/// The teams' logo files a setup uses (home, away), empty for none.
pub fn setup_logos(setup: &Value) -> [String; 2] {
    let logo = |side: &str| setup.pointer(&format!("/teams/{side}/logo")).and_then(Value::as_str).unwrap_or_default().to_string();
    [logo("home"), logo("away")]
}

/// A setup from the account, as a change for the scoreboard (only the keys
/// that sync, and nothing it doesn't know).
pub fn setup_patch(setup: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for k in SETUP_KEYS.iter().chain(["show"].iter()) {
        if let Some(v) = setup.get(*k) {
            out.insert(k.to_string(), v.clone());
        }
    }
    if let Some(o) = out.get_mut("show").and_then(Value::as_object_mut) {
        o.remove("bug");
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scoreboard::Side;

    fn item(h: &str) -> Item {
        Item { hash: h.repeat(64 / h.len()), ..Item::default() }
    }

    fn hashes(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, h)| (k.to_string(), h.repeat(64 / h.len()))).collect()
    }

    fn list(pairs: &[(&str, &str)]) -> List {
        List::new(pairs.iter().map(|(k, h)| (k.to_string(), item(h))).collect())
    }

    fn both() -> BTreeSet<Part> {
        [Part::Graphics, Part::Teams].into()
    }

    #[test]
    fn each_side_keeps_its_own_changes() {
        let base = hashes(&[("show", "a"), ("template:x", "b"), ("picture:p.png", "c"), ("scoreboard", "d")]);
        // Here: the show changed. There: a template changed, a picture was deleted, a logo added.
        let local = hashes(&[("show", "e"), ("template:x", "b"), ("picture:p.png", "c"), ("scoreboard", "d")]);
        let remote = list(&[("show", "a"), ("template:x", "f"), ("scoreboard", "d"), ("logo:home-0123456789abcdef.png", "9")]);
        let steps = plan(&base, &local, &remote, &both());
        assert_eq!(steps.len(), 3, "{steps:?}");
        assert_eq!(steps["template:x"], Step::Take(Some(item("f"))));
        assert_eq!(steps["picture:p.png"], Step::Take(None));
        assert_eq!(steps["logo:home-0123456789abcdef.png"], Step::Take(Some(item("9"))));
        assert!(!steps.contains_key("show"), "changed only here: it goes up");
    }

    #[test]
    fn changes_on_both_sides() {
        let base = hashes(&[("show", "a"), ("template:x", "b"), ("template:y", "c"), ("scoreboard", "d"), ("template:z", "7")]);
        let local = hashes(&[("show", "1"), ("template:x", "2"), ("scoreboard", "4"), ("template:z", "8")]);
        let remote = list(&[("show", "5"), ("template:x", "6"), ("template:y", "3"), ("scoreboard", "0")]);
        let steps = plan(&base, &local, &remote, &both());
        assert_eq!(steps["show"], Step::Merge(item("5")));
        assert_eq!(steps["template:x"], Step::KeepBoth(item("6")));
        // Deleted here, changed there: the change wins.
        assert_eq!(steps["template:y"], Step::Take(Some(item("3"))));
        // The account's setup wins.
        assert_eq!(steps["scoreboard"], Step::Take(Some(item("0"))));
        // Changed here, deleted there: it stays, and goes up again.
        assert!(!steps.contains_key("template:z"));
    }

    #[test]
    fn a_first_sync_deletes_nothing() {
        let local = hashes(&[("show", "1"), ("template:mine", "2"), ("scoreboard", "3")]);
        let remote = list(&[("show", "4"), ("template:theirs", "5"), ("scoreboard", "6")]);
        let steps = plan(&BTreeMap::new(), &local, &remote, &both());
        assert_eq!(steps["show"], Step::Merge(item("4")));
        assert_eq!(steps["template:theirs"], Step::Take(Some(item("5"))));
        assert_eq!(steps["scoreboard"], Step::Take(Some(item("6"))));
        assert!(!steps.contains_key("template:mine"));
        assert!(steps.values().all(|s| !matches!(s, Step::Take(None))));
    }

    #[test]
    fn parts_not_synced_here_are_left_alone_and_kept() {
        let base = hashes(&[("show", "a"), ("scoreboard", "b")]);
        let local = hashes(&[("show", "a"), ("scoreboard", "c")]);
        let remote = list(&[("show", "d"), ("scoreboard", "e"), ("outputs", "f")]);
        let graphics: BTreeSet<Part> = [Part::Graphics].into();
        let steps = plan(&base, &local, &remote, &graphics);
        assert_eq!(steps.keys().collect::<Vec<_>>(), vec!["show"]);
        // The list that goes up keeps the account's teams and the item this version doesn't know.
        let mine: BTreeMap<String, Item> = [("show".to_string(), item("d")), ("scoreboard".to_string(), item("c")), ("template:t".to_string(), item("7"))].into();
        let up = combine(&remote, &mine, &graphics);
        assert_eq!(up.hashes(), hashes(&[("show", "d"), ("scoreboard", "e"), ("outputs", "f"), ("template:t", "7")]));
        assert!(!same_items(&up, &remote));
        assert_eq!(up.format, FORMAT);
        assert_eq!(part_of("outputs"), None);
        assert_eq!(part_of("logo:x.png"), Some(Part::Teams));
    }

    fn g(id: &str, name: &str) -> Graphic {
        Graphic { id: id.into(), name: name.into(), template: "lower-third-name".into(), ..Graphic::default() }
    }

    fn names(gs: &[Graphic]) -> Vec<&str> {
        gs.iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn shows_merge_graphic_by_graphic() {
        let base = Show { rundown: vec![g("a", "Coach"), g("b", "Starters"), g("c", "Sponsor")], buttons: vec![g("d", "Timeout")], ..Show::default() };
        // Here: renamed Coach, added Halftime after Starters, deleted Sponsor.
        let mut local = base.clone();
        local.rundown[0].name = "Head coach".into();
        local.rundown.insert(2, g("e", "Halftime"));
        local.rundown.retain(|g| g.id != "c");
        // There: moved Starters to the top, added a Score button, changed Timeout's hold.
        let mut remote = base.clone();
        remote.rundown.swap(0, 1);
        remote.buttons.push(g("f", "Score"));
        remote.buttons[0].hold = 8;
        let m = merge_show(Some(&base), &local, &remote, |g| format!("{} (copy)", g.name));
        assert_eq!(names(&m.rundown), vec!["Starters", "Halftime", "Head coach"]);
        assert_eq!(names(&m.buttons), vec!["Timeout", "Score"]);
        assert_eq!(m.buttons[0].hold, 8);
    }

    #[test]
    fn a_graphic_changed_on_both_sides_is_kept_twice() {
        let base = Show { rundown: vec![g("a", "Coach"), g("b", "Starters")], ..Show::default() };
        let mut local = base.clone();
        local.rundown[0].fields.insert("name".into(), "Dana Price".into());
        local.rundown[0].take = 4;
        let mut remote = base.clone();
        remote.rundown[0].fields.insert("name".into(), "Sam Ortiz".into());
        let m = merge_show(Some(&base), &local, &remote, |g| format!("{} (copy)", g.name));
        assert_eq!(names(&m.rundown), vec!["Coach", "Coach (copy)", "Starters"]);
        assert_eq!(m.rundown[0].fields["name"], "Sam Ortiz");
        assert_eq!(m.rundown[1].fields["name"], "Dana Price");
        assert_ne!(m.rundown[1].id, "a");
        assert_eq!(m.rundown[1].take, 0, "the copy gets a Take ID of its own");
    }

    #[test]
    fn a_first_merge_keeps_both_shows() {
        let local = Show { rundown: vec![g("a", "Mine")], buttons: vec![g("s", "Same")], ..Show::default() };
        let remote = Show { rundown: vec![g("b", "Theirs")], buttons: vec![g("s", "Same")], ..Show::default() };
        let m = merge_show(None, &local, &remote, |g| g.name.clone());
        assert_eq!(names(&m.rundown), vec!["Mine", "Theirs"]);
        assert_eq!(names(&m.buttons), vec!["Same"]);
        // The same graphic made on both computers (each with an id of its own) is kept once.
        let local = Show { rundown: vec![g("a", "Coach"), g("b", "Mine")], ..Show::default() };
        let remote = Show { rundown: vec![Graphic { take: 7, ..g("c", "Coach") }], ..Show::default() };
        let m = merge_show(None, &local, &remote, |g| g.name.clone());
        assert_eq!(names(&m.rundown), vec!["Coach", "Mine"]);
        assert_eq!(m.rundown[0].id, "c");
        // The scorebug: the account's wins when both changed.
        let mut local = Show::default();
        local.scorebug.x = 10;
        let mut remote = Show::default();
        remote.scorebug.x = 20;
        assert_eq!(merge_show(Some(&Show::default()), &local, &remote, |g| g.name.clone()).scorebug.x, 20);
        assert_eq!(merge_show(Some(&Show::default()), &local, &Show::default(), |g| g.name.clone()).scorebug.x, 10);
    }

    #[test]
    fn a_show_round_trips_and_keeps_whats_on_air() {
        let mut p = Playout::default();
        p.normalize();
        p.act(&crate::playout::PlayoutAction::Toggle { item: crate::playout::SCOREBUG.into() }, 1).unwrap();
        let mut s = Show::of(&p);
        s.rundown.push(g("a", "Coach"));
        let back = Show::from_bytes(&s.to_bytes()).unwrap();
        assert_eq!(back, s);
        back.apply_to(&mut p);
        assert_eq!(p.rundown.len(), 1);
        assert!(p.is_live(crate::playout::SCOREBUG), "still on air");
        assert!(p.rundown[0].take > 0, "given a Take ID");
        // A graphic on air that changes elsewhere changes on air here.
        p.act(&crate::playout::PlayoutAction::Take { item: "a".into(), stay: true }, 2).unwrap();
        let serial = p.live.values().find(|l| l.graphic.id == "a").unwrap().serial;
        let mut changed = Show::of(&p);
        changed.rundown[0].fields.insert("name".into(), "Dana Price".into());
        changed.apply_to(&mut p);
        let live = p.live.values().find(|l| l.graphic.id == "a").unwrap();
        assert_eq!((live.graphic.fields["name"].as_str(), live.serial), ("Dana Price", serial), "changed in place");
        let mut moved = Show::of(&p);
        moved.rundown[0].channel = 2;
        moved.apply_to(&mut p);
        let live = p.live.iter().find(|(_, l)| l.graphic.id == "a").unwrap();
        assert!(live.0.starts_with('2') || live.1.graphic.channel == 2, "moved to its new channel: {}", live.0);
        // Gone from the lists: still on air until it's cleared.
        let mut gone = Show::of(&p);
        gone.rundown.clear();
        gone.apply_to(&mut p);
        assert!(p.live.values().any(|l| l.graphic.id == "a"));
    }

    #[test]
    fn the_setup_leaves_the_game_out() {
        let mut cfg = ScoreboardConfig::default();
        cfg.teams.home.name = "HORNETS".into();
        cfg.teams.home.logo = "home-0123456789abcdef.png".into();
        cfg.manual.home_score = 42;
        cfg.show.bug = true;
        cfg.show.fouls = true;
        let setup = setup_of(&cfg);
        assert_eq!(setup["teams"]["home"]["name"], "HORNETS");
        assert_eq!(setup["show"]["fouls"], true);
        assert!(setup.get("manual").is_none() && setup.get("mode").is_none() && setup["show"].get("bug").is_none());
        assert_eq!(setup_logos(&setup), ["home-0123456789abcdef.png".to_string(), String::new()]);
        // Applied elsewhere, the game there stays its own.
        let mut there = crate::Scoreboard::new(ScoreboardConfig::default());
        there.act(&crate::Action::Score { team: Side::Away, delta: 3 }, 1).unwrap();
        there.update(&setup_patch(&setup), 2).unwrap();
        assert_eq!(there.cfg.teams.home.name, "HORNETS");
        assert_eq!(there.cfg.manual.away_score, 3);
        assert!(there.cfg.show.fouls && !there.cfg.show.bug);
        assert_eq!(there.cfg.teams.home.logo, "", "logos come separately, once their files are here");
        there.set_logo(Side::Home, "home-0123456789abcdef.png");
        assert_eq!(setup_of(&there.cfg), setup);
        assert_eq!(setup_bytes(&there.cfg), setup_bytes(&cfg));
    }
}
