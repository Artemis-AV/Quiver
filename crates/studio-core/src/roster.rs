//! Rosters from a spreadsheet. Each team on the Game tab can be linked to a
//! spreadsheet of its players: an Excel workbook (.xlsx, .xlsm, .xls), an
//! OpenDocument one (.ods) or a CSV file, and a sheet in it. The first row
//! names the columns (Number, Name, Position, Grade, Height, Starter and any
//! others), and each row after it is a player.
//!
//! A graphic can be linked to one player (a roster lower third) or to a
//! team's starters (a starting lineup) through its [`LINK`] field. Its other
//! fields then fill in from the roster: each takes the column with the same
//! name, so a template's Number field takes the Number column, and a field
//! called `ppg` takes a PPG column. The app reads the spreadsheet again
//! whenever it's saved, and linked graphics change with it, on air too.

use crate::lenient::lenient;
use crate::scoreboard::Side;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The graphic field that links it to a roster: `home:23:Jordan Smith` for a
/// player, `away:starters` for a team's starters.
pub const LINK: &str = "roster";

/// The most players a roster keeps, and the most starters a lineup lists.
pub const MAX_PLAYERS: usize = 200;
pub const MAX_STARTERS: usize = 12;

/// The kinds of file a roster can be.
pub const EXTENSIONS: [&str; 6] = ["xlsx", "xlsm", "xls", "ods", "csv", "txt"];

/// Where a team's roster comes from: a spreadsheet, and the sheet in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RosterLink {
    #[serde(deserialize_with = "lenient")]
    pub path: String,
    /// The sheet's name; empty for the first one.
    #[serde(deserialize_with = "lenient")]
    pub sheet: String,
}

impl RosterLink {
    pub fn is_set(&self) -> bool {
        !self.path.trim().is_empty()
    }

    pub fn normalize(&mut self) {
        self.path = self.path.trim().chars().filter(|c| !c.is_control()).take(1024).collect();
        self.sheet = self.sheet.trim().chars().filter(|c| !c.is_control()).take(100).collect();
        if self.path.is_empty() {
            self.sheet.clear();
        }
    }
}

/// Each team's roster link (kept with this computer's settings: a file path
/// means nothing on another computer).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RosterLinks {
    #[serde(deserialize_with = "lenient")]
    pub home: RosterLink,
    #[serde(deserialize_with = "lenient")]
    pub away: RosterLink,
}

impl RosterLinks {
    pub fn get(&self, side: Side) -> &RosterLink {
        match side {
            Side::Home => &self.home,
            Side::Away => &self.away,
        }
    }

    pub fn get_mut(&mut self, side: Side) -> &mut RosterLink {
        match side {
            Side::Home => &mut self.home,
            Side::Away => &mut self.away,
        }
    }

    pub fn normalize(&mut self) {
        self.home.normalize();
        self.away.normalize();
    }
}

/// A column of the roster: what the sheet calls it, and the key fields use.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Column {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Player {
    pub number: String,
    pub name: String,
    pub starter: bool,
    /// What the player's row says, by column key (with `name` made from
    /// First and Last, and `details` from the grade, position and height,
    /// when the sheet has no such column).
    pub values: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Roster {
    /// The workbook's sheets (none for a CSV file).
    pub sheets: Vec<String>,
    /// The sheet the players came from.
    pub sheet: String,
    pub columns: Vec<Column>,
    pub players: Vec<Player>,
}

/// The rosters as read, by team.
#[derive(Clone, Debug, Default)]
pub struct Rosters {
    pub home: Option<Roster>,
    pub away: Option<Roster>,
}

impl Rosters {
    pub fn get(&self, side: Side) -> Option<&Roster> {
        match side {
            Side::Home => self.home.as_ref(),
            Side::Away => self.away.as_ref(),
        }
    }
}

pub fn side_id(side: Side) -> &'static str {
    match side {
        Side::Home => "home",
        Side::Away => "away",
    }
}

fn parse_side(s: &str) -> Option<Side> {
    match s {
        "home" => Some(Side::Home),
        "away" => Some(Side::Away),
        _ => None,
    }
}

/// The key a column's heading gives it: the usual names for a number, name,
/// position, grade, height and the rest become `number`, `name`, `position`
/// and so on; anything else is its heading in lowercase with dashes
/// ("Points per game" is `points-per-game`).
pub fn column_key(heading: &str) -> String {
    let lower = heading.trim().to_lowercase();
    let squashed: String = lower.chars().filter(|c| c.is_alphanumeric() || *c == '#').collect();
    let known = match squashed.as_str() {
        "#" | "no" | "num" | "number" | "nbr" | "jersey" | "jersey#" | "jerseyno" | "jerseynumber" | "uniform" | "uniform#" | "uniformnumber" => "number",
        "name" | "player" | "playername" | "fullname" | "athlete" | "athletename" => "name",
        "first" | "firstname" | "fname" | "given" => "first",
        "last" | "lastname" | "lname" | "surname" | "family" => "last",
        "pos" | "position" | "positions" => "position",
        "grade" | "gr" | "class" | "cl" | "yr" | "year" => "grade",
        "ht" | "height" => "height",
        "wt" | "weight" => "weight",
        "starter" | "starters" | "start" | "starting" | "starting5" | "startinglineup" | "lineup" => "starter",
        "details" | "detail" | "info" | "subtitle" => "details",
        "stat" | "stats" | "statline" => "stat",
        "photo" | "picture" | "headshot" | "image" => "photo",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let mut out = String::new();
    for c in lower.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(40).collect();
    if out.is_empty() {
        "column".into()
    } else {
        out
    }
}

/// Whether a Starter cell says yes.
pub fn truthy(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "y" | "yes" | "x" | "true" | "1" | "s" | "starter" | "start" | "starting" | "✓" | "✔" | "*")
}

/// A spreadsheet number as a person would type it: 23, not 23.0.
fn number_text(f: f64) -> String {
    if !f.is_finite() {
        return String::new();
    }
    if f.fract() == 0.0 && f.abs() < 1e15 {
        return format!("{}", f as i64);
    }
    let s = format!("{f:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn cell_text(d: &calamine::Data) -> String {
    use calamine::Data;
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Float(f) => number_text(*f),
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::DateTime(_) => d.to_string(),
    }
}

/// A cell's text as it goes into a graphic: one line, no control characters.
fn clean(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

fn not_readable(path: &Path, e: impl std::fmt::Display) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    format!("Quiver can't read {name}: {e}")
}

/// A workbook's sheets (none for a CSV file).
pub fn sheet_names(path: &Path) -> Result<Vec<String>, String> {
    if is_text(path) {
        return Ok(Vec::new());
    }
    let wb = calamine::open_workbook_auto(path).map_err(|e| not_readable(path, e))?;
    use calamine::Reader;
    Ok(wb.sheet_names().to_vec())
}

fn is_text(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ext == "csv" || ext == "txt"
}

/// The rows of a CSV file (or a tab-separated one), as text.
fn csv_rows(path: &Path) -> Result<Vec<Vec<String>>, String> {
    let bytes = std::fs::read(path).map_err(|e| not_readable(path, e))?;
    // Excel writes CSV files with a byte-order mark, and in the system's
    // encoding when it isn't UTF-8.
    let text = match std::str::from_utf8(&bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    let first = text.lines().next().unwrap_or("");
    let delimiter = [b',', b';', b'\t'].into_iter().max_by_key(|d| first.matches(*d as char).count()).unwrap_or(b',');
    let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(delimiter).from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| not_readable(path, e))?;
        rows.push(record.iter().map(str::to_string).collect());
        if rows.len() > MAX_PLAYERS + 50 {
            break;
        }
    }
    Ok(rows)
}

/// Read a roster from a spreadsheet: the sheet named, or the first one.
pub fn read(path: &Path, sheet: &str) -> Result<Roster, String> {
    if !path.is_file() {
        return Err(format!("The roster file isn't there any more: {}", path.display()));
    }
    let (rows, sheets, chosen) = if is_text(path) {
        (csv_rows(path)?, Vec::new(), String::new())
    } else {
        use calamine::Reader;
        let mut wb = calamine::open_workbook_auto(path).map_err(|e| not_readable(path, e))?;
        let sheets = wb.sheet_names().to_vec();
        let chosen = if sheet.is_empty() {
            sheets.first().cloned().ok_or_else(|| not_readable(path, "it has no sheets"))?
        } else if sheets.iter().any(|s| s == sheet) {
            sheet.to_string()
        } else {
            return Err(format!("There's no sheet called “{sheet}” in it now. Pick another one."));
        };
        let range = wb.worksheet_range(&chosen).map_err(|e| not_readable(path, e))?;
        let rows: Vec<Vec<String>> = range.rows().take(MAX_PLAYERS + 50).map(|r| r.iter().map(cell_text).collect()).collect();
        (rows, sheets, chosen)
    };
    let (columns, players) = from_rows(&rows)?;
    Ok(Roster { sheets, sheet: chosen, columns, players })
}

/// The columns and players in a sheet's rows: the first row with anything in
/// it names the columns, and every row after it with a name or a number is a
/// player.
pub fn from_rows(rows: &[Vec<String>]) -> Result<(Vec<Column>, Vec<Player>), String> {
    let Some(head) = rows.iter().position(|r| r.iter().any(|c| !c.trim().is_empty())) else {
        return Err("The sheet is empty.".into());
    };
    let mut columns: Vec<Column> = Vec::new();
    let mut keys: Vec<Option<String>> = Vec::new();
    for heading in &rows[head] {
        let label = clean(heading);
        if label.is_empty() {
            keys.push(None);
            continue;
        }
        let base = column_key(&label);
        let mut key = base.clone();
        let mut n = 2;
        while columns.iter().any(|c| c.key == key) {
            key = format!("{base}-{n}");
            n += 1;
        }
        columns.push(Column { key: key.clone(), label });
        keys.push(Some(key));
    }
    let has = |k: &str| columns.iter().any(|c| c.key == k);
    if !has("name") && !has("first") && !has("last") {
        return Err("No column is called Name (or First and Last), so Quiver can't tell who the players are. The first row should name the columns: Number, Name, Position and so on.".into());
    }
    let mut players = Vec::new();
    for row in &rows[head + 1..] {
        let mut values = BTreeMap::new();
        for (i, key) in keys.iter().enumerate() {
            let Some(key) = key else { continue };
            let v = clean(row.get(i).map(String::as_str).unwrap_or(""));
            if !v.is_empty() {
                values.insert(key.clone(), v);
            }
        }
        if !values.contains_key("name") {
            let full: Vec<String> = ["first", "last"].iter().filter_map(|k| values.get(*k).cloned()).collect();
            if !full.is_empty() {
                values.insert("name".into(), full.join(" "));
            }
        }
        let number = values.get("number").map(|n| n.trim_start_matches('#').trim().to_string()).unwrap_or_default();
        let name = values.get("name").cloned().unwrap_or_default();
        if number.is_empty() && name.is_empty() {
            continue;
        }
        if number.is_empty() {
            values.remove("number");
        } else {
            values.insert("number".into(), number.clone());
        }
        if !values.contains_key("details") {
            let parts: Vec<String> = ["grade", "position", "height"].iter().filter_map(|k| values.get(*k).cloned()).collect();
            if !parts.is_empty() {
                values.insert("details".into(), parts.join(" · "));
            }
        }
        let starter = values.get("starter").is_some_and(|v| truthy(v));
        players.push(Player { number, name, starter, values });
        if players.len() >= MAX_PLAYERS {
            break;
        }
    }
    if players.is_empty() {
        return Err("There are no players in it: every row after the column names should be a player.".into());
    }
    Ok((columns, players))
}

impl Roster {
    /// The keys a linked graphic's fields can take from this roster: its
    /// columns, plus `name` and `details` when they're made from others.
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.columns.iter().map(|c| c.key.clone()).collect();
        let has = |k: &str| keys.iter().any(|x| x == k);
        let mut more = Vec::new();
        if !has("name") {
            more.push("name".to_string());
        }
        if !has("details") && ["grade", "position", "height"].iter().any(|k| has(k)) {
            more.push("details".to_string());
        }
        keys.extend(more);
        keys
    }

    /// The player a link names: the same number and name; then the name
    /// alone (a new number); then the number alone, if only one player wears
    /// it (a corrected name).
    pub fn find(&self, number: &str, name: &str) -> Option<&Player> {
        let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
        self.players
            .iter()
            .find(|p| same(&p.number, number) && same(&p.name, name))
            .or_else(|| if name.trim().is_empty() { None } else { self.players.iter().find(|p| same(&p.name, name)) })
            .or_else(|| {
                if number.trim().is_empty() {
                    return None;
                }
                let mut wearing = self.players.iter().filter(|p| same(&p.number, number));
                let first = wearing.next()?;
                wearing.next().is_none().then_some(first)
            })
    }

    pub fn starters(&self) -> Vec<&Player> {
        self.players.iter().filter(|p| p.starter).collect()
    }

    /// The starting lineup's lines: "number, name, position".
    pub fn lineup(&self) -> String {
        self.starters()
            .iter()
            .take(MAX_STARTERS)
            .map(|p| {
                let mut parts = vec![p.number.clone(), p.name.replace(',', "")];
                if let Some(pos) = p.values.get("position") {
                    // Commas separate the parts of a line, so "PG, SG" reads as "PG/SG".
                    parts.push(pos.split(',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/"));
                }
                parts.join(", ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What a graphic's link names.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Player { side: Side, number: String, name: String },
    Starters(Side),
}

pub fn parse_link(s: &str) -> Option<Link> {
    let (side, rest) = s.trim().split_once(':')?;
    let side = parse_side(side)?;
    if rest == "starters" {
        return Some(Link::Starters(side));
    }
    let (number, name) = rest.split_once(':').unwrap_or((rest, ""));
    if number.trim().is_empty() && name.trim().is_empty() {
        return None;
    }
    Some(Link::Player { side, number: number.trim().to_string(), name: name.trim().to_string() })
}

pub fn player_link(side: Side, p: &Player) -> String {
    format!("{}:{}:{}", side_id(side), p.number, p.name)
}

pub fn starters_link(side: Side) -> String {
    format!("{}:starters", side_id(side))
}

/// The ids of a template's fields that a roster can fill: its team, and the
/// fields that hold text. A picture, a color or a switch never comes from a
/// spreadsheet, even when a column has the same name.
pub fn fillable_fields(template: &serde_json::Value) -> Vec<String> {
    let Some(fields) = template["fields"].as_array() else { return Vec::new() };
    fields
        .iter()
        .filter(|f| matches!(f["type"].as_str().unwrap_or("text"), "team" | "text" | "textarea" | "number"))
        .filter_map(|f| f["id"].as_str().map(str::to_string))
        .collect()
}

/// Fill a linked graphic's fields from the rosters, given its template's
/// field ids. Returns whether anything changed. A graphic whose team has no
/// roster, or whose player isn't in it, keeps what it had.
pub fn fill(fields: &mut BTreeMap<String, String>, template_fields: &[String], rosters: &Rosters) -> bool {
    let Some(link) = fields.get(LINK).and_then(|l| parse_link(l)) else { return false };
    let has = |id: &str| template_fields.iter().any(|f| f == id);
    let mut changed = false;
    let mut set = |fields: &mut BTreeMap<String, String>, key: &str, value: String| {
        if fields.get(key) != Some(&value) {
            fields.insert(key.to_string(), value);
            changed = true;
        }
    };
    match link {
        Link::Player { side, number, name } => {
            let Some(roster) = rosters.get(side) else { return false };
            let Some(p) = roster.find(&number, &name) else { return false };
            // Follow a corrected name or number, so the link keeps finding them.
            set(fields, LINK, player_link(side, p));
            if has("team") {
                set(fields, "team", side_id(side).to_string());
            }
            for key in roster.keys() {
                if key == LINK || key == "team" || key == "starter" || !has(&key) {
                    continue;
                }
                set(fields, &key, p.values.get(&key).cloned().unwrap_or_default());
            }
        }
        Link::Starters(side) => {
            let Some(roster) = rosters.get(side) else { return false };
            if has("team") {
                set(fields, "team", side_id(side).to_string());
            }
            if has("players") {
                set(fields, "players", roster.lineup());
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(lines: &[&str]) -> Vec<Vec<String>> {
        lines.iter().map(|l| l.split('|').map(|c| c.trim().to_string()).collect()).collect()
    }

    fn roster(lines: &[&str]) -> Roster {
        let (columns, players) = from_rows(&rows(lines)).unwrap();
        Roster { columns, players, ..Roster::default() }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn headings_become_keys() {
        for (heading, key) in [
            ("#", "number"),
            ("No.", "number"),
            ("Jersey #", "number"),
            ("Player", "name"),
            ("First Name", "first"),
            ("Pos.", "position"),
            ("Yr", "grade"),
            ("Class", "grade"),
            ("HT", "height"),
            ("Starter", "starter"),
            ("Stat", "stat"),
            ("PPG", "ppg"),
            ("Points per game", "points-per-game"),
            ("3PT %", "3pt"),
            ("  ", "column"),
        ] {
            assert_eq!(column_key(heading), key, "{heading}");
        }
    }

    #[test]
    fn players_come_from_the_rows_after_the_headings() {
        let r = roster(&[
            "", // a blank row before the headings
            "#|Name|Pos|Grade|Height|Starter|PPG",
            "1|Jordan Smith|G|Senior|5'6\"|x|12.5",
            "", // blank rows between players are skipped
            "23|Casey Ellis|F|Senior||",
            "|Notes: updated Dec. 6||||",
        ]);
        assert_eq!(r.players.len(), 3);
        let p = &r.players[0];
        assert_eq!((p.number.as_str(), p.name.as_str(), p.starter), ("1", "Jordan Smith", true));
        assert_eq!(p.values["details"], "Senior · G · 5'6\"");
        assert_eq!(p.values["ppg"], "12.5");
        assert!(!r.players[1].starter);
        assert_eq!(r.players[1].values["details"], "Senior · F");
        // A row with only a note in the name column still counts as a name; that's the sheet's to fix.
        assert_eq!(r.players[2].name, "Notes: updated Dec. 6");
    }

    #[test]
    fn names_can_come_from_first_and_last() {
        let r = roster(&["No|First|Last|Position", "#12|Avery|Lane|G"]);
        let p = &r.players[0];
        assert_eq!((p.number.as_str(), p.name.as_str()), ("12", "Avery Lane"));
        assert!(r.keys().contains(&"name".to_string()));
    }

    #[test]
    fn a_sheet_without_names_says_what_it_needs() {
        let e = from_rows(&rows(&["Number|Position", "1|G"])).unwrap_err();
        assert!(e.contains("Name"), "{e}");
        assert!(from_rows(&rows(&["", ""])).is_err());
        assert!(from_rows(&rows(&["Name|Number"])).unwrap_err().contains("no players"));
    }

    #[test]
    fn spreadsheet_numbers_read_as_typed() {
        assert_eq!(number_text(23.0), "23");
        assert_eq!(number_text(14.5), "14.5");
        assert_eq!(number_text(0.3333), "0.333");
        assert_eq!(number_text(f64::NAN), "");
    }

    #[test]
    fn links_name_a_player_or_the_starters() {
        assert_eq!(parse_link("home:23:Jordan Smith"), Some(Link::Player { side: Side::Home, number: "23".into(), name: "Jordan Smith".into() }));
        assert_eq!(parse_link("away:starters"), Some(Link::Starters(Side::Away)));
        assert_eq!(parse_link("away:5"), Some(Link::Player { side: Side::Away, number: "5".into(), name: String::new() }));
        assert_eq!(parse_link("visitors:5:X"), None);
        assert_eq!(parse_link("home::"), None);
        assert_eq!(parse_link(""), None);
    }

    #[test]
    fn players_are_found_by_number_and_name_then_either() {
        let r = roster(&["#|Name", "12|Quinn Parker", "12|Avery Lane", "3|Carson Reed"]);
        // Two players wear 12: the name decides.
        assert_eq!(r.find("12", "Avery Lane").unwrap().name, "Avery Lane");
        // A new number: found by name.
        assert_eq!(r.find("99", "carson reed").unwrap().number, "3");
        // A corrected name: found by a number only one player wears.
        assert_eq!(r.find("3", "Carsen Reed").unwrap().name, "Carson Reed");
        // Not by a number two players wear.
        assert!(r.find("12", "Someone Else").is_none());
    }

    #[test]
    fn a_linked_lower_third_fills_its_fields_from_the_roster() {
        let mut rosters = Rosters { home: Some(roster(&["#|Name|Grade|Position|Stat|PPG", "1|Jordan Smith|Senior|Guard|12.5 PPG|12.5"])), away: None };
        let template = ids(&["team", "number", "name", "details", "stat", "roster"]);
        let mut fields = BTreeMap::from([(LINK.to_string(), "home:1:Jordan Smith".to_string()), ("team".to_string(), "away".to_string())]);
        assert!(fill(&mut fields, &template, &rosters));
        assert_eq!(fields["team"], "home");
        assert_eq!(fields["number"], "1");
        assert_eq!(fields["name"], "Jordan Smith");
        assert_eq!(fields["details"], "Senior · Guard");
        assert_eq!(fields["stat"], "12.5 PPG");
        // A column the template doesn't have stays out.
        assert!(!fields.contains_key("ppg"));
        // Nothing new: nothing changes.
        assert!(!fill(&mut fields, &template, &rosters));
        // The sheet changes: so does the graphic, and the link follows the new number.
        rosters.home = Some(roster(&["#|Name|Grade|Position|Stat", "10|Jordan Smith|Senior|Guard|14.0 PPG"]));
        assert!(fill(&mut fields, &template, &rosters));
        assert_eq!((fields["number"].as_str(), fields["stat"].as_str(), fields[LINK].as_str()), ("10", "14.0 PPG", "home:10:Jordan Smith"));
        // A player who left the roster keeps their last values.
        rosters.home = Some(roster(&["#|Name", "2|Riley Moore"]));
        assert!(!fill(&mut fields, &template, &rosters));
        assert_eq!(fields["name"], "Jordan Smith");
        // So does a graphic whose team has no roster.
        rosters.home = None;
        assert!(!fill(&mut fields, &template, &rosters));
    }

    #[test]
    fn an_empty_cell_empties_the_field() {
        let rosters = Rosters { home: None, away: Some(roster(&["#|Name|Stat", "4|Avery Williams|"])) };
        let template = ids(&["team", "number", "name", "stat"]);
        let mut fields = BTreeMap::from([(LINK.to_string(), "away:4:Avery Williams".to_string()), ("stat".to_string(), "typed".to_string())]);
        assert!(fill(&mut fields, &template, &rosters));
        assert_eq!(fields["stat"], "");
    }

    #[test]
    fn a_linked_lineup_lists_the_starters() {
        let rosters = Rosters {
            home: Some(roster(&["#|Name|Position|Starter", "1|Jordan Smith|G|x", "2|Riley Moore|F|", "15|Morgan Hayes|C|yes", "20|Drew Patel, Jr.|C|1", "21|Sam Ortiz|PG, SG|x"])),
            away: None,
        };
        let template = ids(&["team", "title", "players"]);
        let mut fields = BTreeMap::from([(LINK.to_string(), "home:starters".to_string())]);
        assert!(fill(&mut fields, &template, &rosters));
        assert_eq!(fields["players"], "1, Jordan Smith, G\n15, Morgan Hayes, C\n20, Drew Patel Jr., C\n21, Sam Ortiz, PG/SG");
        assert_eq!(fields["team"], "home");
        assert!(!fields.contains_key("title"));
    }

    #[test]
    fn graphics_without_a_link_are_left_alone() {
        let rosters = Rosters { home: Some(roster(&["#|Name", "1|A"])), away: None };
        let mut fields = BTreeMap::from([("name".to_string(), "Coach".to_string())]);
        assert!(!fill(&mut fields, &ids(&["name"]), &rosters));
        fields.insert(LINK.into(), "nonsense".into());
        assert!(!fill(&mut fields, &ids(&["name"]), &rosters));
        assert_eq!(fields["name"], "Coach");
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("quiver-roster-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn csv_files_read_with_commas_semicolons_or_tabs() {
        let dir = tmp("csv");
        let comma = dir.join("roster.csv");
        std::fs::write(&comma, "\u{feff}#,Name,Position,Height\n1,Jordan Smith,G,\"5'6\"\"\"\n2,\"Moore, Riley\",F,\n").unwrap();
        let r = read(&comma, "").unwrap();
        assert!(r.sheets.is_empty());
        assert_eq!(r.players.len(), 2);
        assert_eq!(r.players[0].values["height"], "5'6\"");
        assert_eq!(r.players[1].name, "Moore, Riley");
        let semi = dir.join("roster-eu.csv");
        std::fs::write(&semi, "Nr;Name;Pos\n7;Jamie Cole;F\n").unwrap();
        let r = read(&semi, "").unwrap();
        assert_eq!((r.players[0].values["nr"].as_str(), r.players[0].name.as_str()), ("7", "Jamie Cole"));
        let tabs = dir.join("roster.txt");
        std::fs::write(&tabs, "Number\tName\n11\tTaylor Brooks\n").unwrap();
        assert_eq!(read(&tabs, "").unwrap().players[0].number, "11");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_text_fields_fill() {
        let t = serde_json::json!({ "fields": [
            { "id": "team", "type": "team" }, { "id": "photo", "type": "image" }, { "id": "number" },
            { "id": "name", "type": "text" }, { "id": "stats", "type": "textarea" }, { "id": "color", "type": "color" },
        ] });
        assert_eq!(fillable_fields(&t), ids(&["team", "number", "name", "stats"]));
        let mut r = roster(&["#|Name|Photo|Color", "3|Sam Ortiz|/Users/x/sam.png|#ff0000"]);
        r.sheet = "Boys".into();
        let rosters = Rosters { home: Some(r), away: None };
        let mut fields = BTreeMap::from([(LINK.to_string(), "home:3:Sam Ortiz".to_string())]);
        assert!(fill(&mut fields, &fillable_fields(&t), &rosters));
        assert_eq!(fields.get("name").map(String::as_str), Some("Sam Ortiz"));
        assert!(!fields.contains_key("photo") && !fields.contains_key("color"), "{fields:?}");
    }

    #[test]
    fn workbooks_read_the_sheet_asked_for() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/rosters.xlsx");
        assert_eq!(sheet_names(&path).unwrap(), vec!["Girls", "Boys"]);
        let girls = read(&path, "").unwrap();
        assert_eq!(girls.sheet, "Girls");
        assert_eq!(girls.players[0].number, "1", "a number cell reads as typed");
        assert_eq!(girls.players[0].name, "Jordan Smith");
        assert!(girls.players[0].starter);
        let boys = read(&path, "Boys").unwrap();
        assert_eq!(boys.players[0].name, "Marcus Lee");
        assert_eq!(boys.players[0].values["ppg"], "14", "a whole number reads without a decimal point");
        assert_eq!(boys.players[1].values["ppg"], "15.5");
        let e = read(&path, "JV").unwrap_err();
        assert!(e.contains("JV"), "{e}");
        let e = read(&path.with_file_name("missing.xlsx"), "").unwrap_err();
        assert!(e.contains("isn't there"), "{e}");
    }
}
