//! A computer and its account's library, brought together. Each round takes
//! a snapshot of what this computer has, compares it with the account's list
//! and the list the two last agreed on (the base, in sync.json), takes the
//! account's changes here, then puts this computer's up. The rules for what
//! wins are in studio_core::library.

use crate::cloud::{Cloud, CloudError, Got, Remote, Saved};
use crate::studio::Studio;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use studio_core::library::{self, Item, List, Part, Show, Step};
use studio_core::scoreboard::is_logo_name;

/// What this computer and the account last agreed on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Base {
    /// The account it's for (its email): another account starts afresh.
    pub account: String,
    /// The library's id and revision (a library deleted and started again has a new id).
    pub library: Option<String>,
    pub revision: i64,
    /// The parts this computer synced then: a part turned on since starts afresh.
    pub parts: BTreeSet<Part>,
    pub list: List,
    /// The show as it was, to merge with when it changes on both sides.
    pub show: Option<Show>,
    /// Items from the account this version of Quiver couldn't use (by their
    /// hash), so it doesn't try again until they change.
    pub refused: BTreeMap<String, String>,
}

impl Base {
    pub fn load(path: &Path) -> Base {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_file(path, &serde_json::to_vec(self).expect("the sync state serializes"))
    }

    /// The hashes this computer agreed on, for the parts it synced then.
    pub fn agreed(&self) -> BTreeMap<String, String> {
        let mut h = self.list.hashes();
        h.retain(|k, _| library::part_of(k).is_some_and(|p| self.parts.contains(&p)));
        h
    }
}

pub fn sha_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Write a file whole: a temporary file beside it, then a rename.
pub fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| std::io::Error::other("no folder"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".sync-{}.tmp", studio_core::lenient::random_hex(4)));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Where an item's contents are on this computer.
#[derive(Clone, Debug)]
pub enum Source {
    Bytes(Vec<u8>),
    File(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Local {
    pub hash: String,
    pub size: u64,
    pub source: Source,
}

impl Local {
    fn bytes(b: Vec<u8>) -> Local {
        Local { hash: sha_hex(&b), size: b.len() as u64, source: Source::Bytes(b) }
    }
}

/// Files' hashes, kept while their size and time don't change.
#[derive(Default)]
pub struct Hashes(HashMap<PathBuf, (u64, SystemTime, String)>);

impl Hashes {
    pub fn of(&mut self, path: &Path) -> Option<(String, u64)> {
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let (len, modified) = (meta.len(), meta.modified().ok()?);
        if let Some((l, m, h)) = self.0.get(path) {
            if *l == len && *m == modified {
                return Some((h.clone(), len));
            }
        }
        let bytes = std::fs::read(path).ok()?;
        let h = sha_hex(&bytes);
        self.0.insert(path.to_path_buf(), (len, modified, h.clone()));
        Some((h, len))
    }
}

/// A template file's id (its name without .json), if it's one Quiver wrote.
pub fn template_id(file: &str) -> Option<&str> {
    let id = file.strip_suffix(".json")?;
    (!id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !id.starts_with('-')).then_some(id)
}

/// A picture's file name in the media folder.
pub fn is_picture_name(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    !name.is_empty()
        && name.len() <= 150
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && ["png", "jpg", "jpeg", "gif", "webp", "svg"].contains(&ext.as_str())
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    names.sort();
    names
}

/// Everything this computer syncs, for the parts it syncs.
pub fn snapshot(studio: &Studio, parts: &BTreeSet<Part>, hashes: &mut Hashes) -> BTreeMap<String, Local> {
    let paths = &studio.paths;
    let mut items = BTreeMap::new();
    let mut file = |key: String, path: PathBuf, hashes: &mut Hashes| {
        if let Some((hash, size)) = hashes.of(&path).filter(|(_, size)| *size <= crate::cloud::FILE_MAX) {
            items.insert(key, Local { hash, size, source: Source::File(path) });
        }
    };
    if parts.contains(&Part::Graphics) {
        for name in files_in(&paths.templates()) {
            if let Some(id) = template_id(&name) {
                file(format!("template:{id}"), paths.templates().join(&name), hashes);
            }
        }
        for name in files_in(&paths.media()) {
            if is_picture_name(&name) {
                file(format!("picture:{name}"), paths.media().join(&name), hashes);
            }
        }
    }
    let cfg = studio.library_setup();
    if parts.contains(&Part::Teams) {
        for logo in [&cfg.teams.home.logo, &cfg.teams.away.logo] {
            if is_logo_name(logo) {
                file(format!("logo:{logo}"), paths.logos().join(logo), hashes);
            }
        }
    }
    if parts.contains(&Part::Graphics) {
        items.insert("show".into(), Local::bytes(studio.library_show().to_bytes()));
    }
    if parts.contains(&Part::Teams) {
        items.insert("scoreboard".into(), Local::bytes(library::setup_bytes(&cfg)));
    }
    items
}

pub fn hashes_of(local: &BTreeMap<String, Local>) -> BTreeMap<String, String> {
    local.iter().map(|(k, l)| (k.clone(), l.hash.clone())).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Items taken from the account.
    pub took: usize,
    /// This computer's changes went up.
    pub pushed: bool,
    /// The account's library started afresh here (a first sync): what was
    /// here before is copied to the Before sync folder.
    pub first: bool,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Who's syncing: the account's key and email, and this computer's name.
pub struct Who<'a> {
    pub token: &'a str,
    pub email: &'a str,
    pub device: &'a str,
}

/// One sync. `base` is what was last agreed (saved when the round agrees again).
pub fn round(studio: &Studio, cloud: &Cloud, who: &Who, parts: &BTreeSet<Part>, base: &mut Base, hashes: &mut Hashes) -> Result<Outcome, CloudError> {
    let Who { token, email: account, device } = *who;
    let state_file = studio.paths.sync_state();
    if base.account != account {
        *base = Base { account: account.to_string(), ..Base::default() };
    }
    let mut outcome = Outcome::default();
    for _ in 0..4 {
        let remote = match cloud.library(token, base.library.as_deref().map(|id| (id, base.revision)))? {
            Got::Unchanged => Remote { id: base.library.clone(), revision: base.revision, list: base.list.clone(), updated_by: String::new() },
            Got::Library(r) => r,
        };
        if remote.id != base.library || base.library.is_none() {
            // A library this computer hasn't synced with: its first sync, or the
            // account's library started again. Nothing is deleted then, but keep
            // a copy of what's here first anyway.
            if !outcome.first {
                backup(studio);
                outcome.first = true;
            }
            *base = Base { account: account.to_string(), ..Base::default() };
        }
        let local = snapshot(studio, parts, hashes);
        let steps = library::plan(&base.agreed(), &hashes_of(&local), &remote.list, parts);
        let mut refused = BTreeSet::new();
        if !steps.is_empty() {
            outcome.took += take(studio, cloud, token, &steps, &local, base, &mut refused)?;
        }
        let local = snapshot(studio, parts, hashes);
        let at = now_secs();
        let mine: BTreeMap<String, Item> = local.iter().map(|(k, l)| (k.clone(), Item { hash: l.hash.clone(), size: l.size, at, by: device.to_string() })).collect();
        let mut up = library::combine(&remote.list, &mine, parts);
        // What couldn't be taken here stays as the account has it.
        for key in &refused {
            match remote.list.items.get(key) {
                Some(r) => up.items.insert(key.clone(), r.clone()),
                None => up.items.remove(key),
            };
        }
        let show = local.get("show").and_then(|l| match &l.source {
            Source::Bytes(b) => Show::from_bytes(b),
            Source::File(_) => None,
        });
        let agree = |base: &mut Base, id: Option<String>, revision: i64, list: List| {
            // Turned-down items are remembered while the account still has them as they were.
            base.refused.retain(|k, h| list.items.get(k).is_some_and(|i| &i.hash == h));
            // An item that was refused counts as agreed as it is here, so it isn't sent up.
            let mut agreed = list.clone();
            for key in &refused {
                match mine.get(key) {
                    Some(m) => agreed.items.insert(key.clone(), m.clone()),
                    None => agreed.items.remove(key),
                };
            }
            base.library = id;
            base.revision = revision;
            base.parts = parts.clone();
            base.list = agreed;
            base.show = show.clone();
        };
        if remote.id.is_some() && library::same_items(&up, &remote.list) {
            agree(base, remote.id.clone(), remote.revision, remote.list.clone());
            let _ = base.save(&state_file);
            return Ok(outcome);
        }
        // Send the files the account doesn't have, then the list.
        let new: BTreeSet<String> = up.items.iter().filter(|(k, i)| remote.list.items.get(*k).map(|r| &r.hash) != Some(&i.hash)).map(|(_, i)| i.hash.clone()).collect();
        upload(cloud, token, &new.into_iter().collect::<Vec<_>>(), &local)?;
        match cloud.put_library(token, remote.revision, &up)? {
            Saved::Done { id, revision } => {
                agree(base, Some(id), revision, up);
                let _ = base.save(&state_file);
                outcome.pushed = true;
                return Ok(outcome);
            }
            // Another computer got there first: again, from theirs.
            Saved::Changed(_) => continue,
            Saved::Missing(missing) => {
                upload(cloud, token, &missing, &local)?;
                continue;
            }
        }
    }
    Err(CloudError::Offline("Your library kept changing while Quiver synced. It'll try again.".into()))
}

/// Send the files with these hashes that the account doesn't have yet.
fn upload(cloud: &Cloud, token: &str, hashes: &[String], local: &BTreeMap<String, Local>) -> Result<(), CloudError> {
    if hashes.is_empty() {
        return Ok(());
    }
    for h in cloud.missing_files(token, hashes)? {
        let Some(l) = local.values().find(|l| l.hash == h) else { continue };
        let bytes = match &l.source {
            Source::Bytes(b) => b.clone(),
            Source::File(p) => match std::fs::read(p) {
                Ok(b) => b,
                Err(_) => continue,
            },
        };
        // Changed since the snapshot: the next round sends the new one.
        if sha_hex(&bytes) == h {
            cloud.put_file(token, &h, &bytes)?;
        }
    }
    Ok(())
}

/// The hash an item has here now (None if there's no such item).
fn hash_now(studio: &Studio, key: &str) -> Option<String> {
    let paths = &studio.paths;
    let (kind, name) = key.split_once(':').unwrap_or((key, ""));
    let file = |p: PathBuf| std::fs::read(p).ok().map(|b| sha_hex(&b));
    match kind {
        "show" => Some(sha_hex(&studio.library_show().to_bytes())),
        "scoreboard" => Some(sha_hex(&library::setup_bytes(&studio.library_setup()))),
        "template" => file(paths.templates().join(format!("{name}.json"))),
        "picture" => file(paths.media().join(name)),
        "logo" => {
            let cfg = studio.library_setup();
            if cfg.teams.home.logo == name || cfg.teams.away.logo == name {
                file(paths.logos().join(name))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// What became of one of the account's items here.
enum Taken {
    Done,
    /// Left for the next round (changed here meanwhile, or nothing to do).
    Skipped,
    /// It can't be used here (from a newer Quiver, say).
    Refused(String),
}

/// Take the account's changes here. Returns how many items changed. An item
/// that can't be used here goes in `refused`, and isn't tried again until it
/// changes in the account.
fn take(studio: &Studio, cloud: &Cloud, token: &str, steps: &BTreeMap<String, Step>, local: &BTreeMap<String, Local>, base: &mut Base, refused: &mut BTreeSet<String>) -> Result<usize, CloudError> {
    // Files first, then the scoreboard and the show, which use them.
    let rank = |k: &str| match k.split(':').next() {
        Some("picture") | Some("logo") => 0,
        Some("template") => 1,
        Some("scoreboard") => 2,
        _ => 3,
    };
    let mut keys: Vec<&String> = steps.keys().collect();
    keys.sort_by_key(|k| rank(k));
    let mut took = 0;
    let mut templates = false;
    for key in keys {
        let step = &steps[key];
        // Changed here since the snapshot: it'll be a change on both sides next round.
        if hash_now(studio, key) != local.get(key).map(|l| l.hash.clone()) {
            continue;
        }
        let item = match step {
            Step::Take(Some(i)) | Step::Merge(i) | Step::KeepBoth(i) => Some(i),
            Step::Take(None) => None,
        };
        if let Some(i) = item {
            if base.refused.get(key) == Some(&i.hash) {
                refused.insert(key.clone());
                continue;
            }
        }
        match take_one(studio, cloud, token, key, step, base.show.as_ref())? {
            Taken::Done => {
                took += 1;
                templates |= key.starts_with("template:");
            }
            Taken::Skipped => {}
            Taken::Refused(why) => {
                log::warn!("sync: couldn't use {key} from the account: {why}");
                refused.insert(key.clone());
                if let Some(i) = item {
                    base.refused.insert(key.clone(), i.hash.clone());
                }
            }
        }
    }
    if templates {
        studio.templates_changed();
    }
    Ok(took)
}

fn take_one(studio: &Studio, cloud: &Cloud, token: &str, key: &str, step: &Step, base_show: Option<&Show>) -> Result<Taken, CloudError> {
    let paths = &studio.paths;
    let (kind, name) = key.split_once(':').unwrap_or((key, ""));
    let io = |e: std::io::Error| CloudError::Failed(format!("Couldn't save what came from your account ({e})."));
    let is_template = template_id(&format!("{name}.json")).is_some();
    match (kind, step) {
        ("picture", Step::Take(Some(i))) if is_picture_name(name) => {
            let bytes = cloud.get_file(token, &i.hash)?;
            write_file(&paths.media().join(name), &bytes).map_err(io)?;
        }
        ("picture", Step::Take(None)) if is_picture_name(name) => {
            let _ = std::fs::remove_file(paths.media().join(name));
        }
        ("logo", Step::Take(Some(i))) if is_logo_name(name) => {
            let bytes = cloud.get_file(token, &i.hash)?;
            write_file(&paths.logos().join(name), &bytes).map_err(io)?;
        }
        ("template", Step::Take(Some(i)) | Step::KeepBoth(i)) if is_template => {
            let bytes = cloud.get_file(token, &i.hash)?;
            let ok = serde_json::from_slice::<Value>(&bytes).ok().is_some_and(|t| t.get("id").and_then(Value::as_str) == Some(name));
            if !ok {
                return Ok(Taken::Refused("not a template".into()));
            }
            if matches!(step, Step::KeepBoth(_)) {
                keep_copy(&paths.templates(), name).map_err(io)?;
            }
            write_file(&paths.templates().join(format!("{name}.json")), &bytes).map_err(io)?;
        }
        ("template", Step::Take(None)) if is_template => {
            let _ = std::fs::remove_file(paths.templates().join(format!("{name}.json")));
        }
        ("scoreboard", Step::Take(Some(i))) => {
            let bytes = cloud.get_file(token, &i.hash)?;
            let Ok(setup) = serde_json::from_slice::<Value>(&bytes) else {
                return Ok(Taken::Refused("not a scoreboard setup".into()));
            };
            if let Err(e) = studio.take_setup(&setup) {
                return Ok(Taken::Refused(e));
            }
        }
        ("show", Step::Take(Some(i)) | Step::Merge(i)) => {
            let bytes = cloud.get_file(token, &i.hash)?;
            let Some(theirs) = Show::from_bytes(&bytes) else {
                return Ok(Taken::Refused("not a show".into()));
            };
            let show = if matches!(step, Step::Merge(_)) {
                library::merge_show(base_show, &studio.library_show(), &theirs, |g| studio.copy_name(g))
            } else {
                theirs
            };
            studio.take_show(&show);
        }
        // A logo no team uses here any more goes when the teams change. The
        // scoreboard or show gone from the account (a newer Quiver's doing):
        // this computer keeps its own.
        _ => return Ok(Taken::Skipped),
    }
    Ok(Taken::Done)
}

/// Keep this computer's version of a template that changed on both sides,
/// as a copy with an id and name of its own.
fn keep_copy(dir: &Path, id: &str) -> std::io::Result<()> {
    let path = dir.join(format!("{id}.json"));
    let Ok(text) = std::fs::read(&path) else { return Ok(()) };
    let Ok(mut t) = serde_json::from_slice::<Value>(&text) else { return Ok(()) };
    let copy_id = loop {
        let c = format!("{id}-{}", studio_core::lenient::random_hex(3));
        if !dir.join(format!("{c}.json")).exists() {
            break c;
        }
    };
    let name = t.get("name").and_then(Value::as_str).unwrap_or(id).to_string();
    t["id"] = Value::String(copy_id.clone());
    t["name"] = Value::String(format!("{name} (copy)"));
    write_file(&dir.join(format!("{copy_id}.json")), serde_json::to_string_pretty(&t).unwrap_or_default().as_bytes())
}

/// Before a computer's first sync with a library, copy its settings and
/// templates to Before sync (the newest five are kept).
fn backup(studio: &Studio) {
    let root = studio.paths.data.join("Before sync");
    let stamp = crate::logfile::folder_stamp();
    let dir = root.join(&stamp);
    let copied = std::fs::create_dir_all(dir.join("templates")).and_then(|()| {
        if studio.paths.settings().is_file() {
            std::fs::copy(studio.paths.settings(), dir.join("settings.json"))?;
        }
        for name in files_in(&studio.paths.templates()) {
            if template_id(&name).is_some() {
                std::fs::copy(studio.paths.templates().join(&name), dir.join("templates").join(&name))?;
            }
        }
        Ok(())
    });
    if let Err(e) = copied {
        log::warn!("sync: couldn't keep a copy of the settings before syncing: {e}");
    }
    let mut old = files_in(&root);
    old.sort();
    while old.len() > 5 {
        let _ = std::fs::remove_dir_all(root.join(old.remove(0)));
    }
}
