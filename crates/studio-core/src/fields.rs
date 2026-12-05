//! The scorebug's live fields (basketball, football, baseball and softball),
//! and how raw readings (from the scoreboard reader or a ScoreSight-style
//! feed) are cleaned up before they go on air. A reading that doesn't look like a valid value is ignored, so the
//! graphic keeps the last good one instead of flashing garbage.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    HomeScore,
    AwayScore,
    Clock,
    Period,
    ShotClock,
    HomeFouls,
    AwayFouls,
    // Football
    Down,
    ToGo,
    BallOn,
    HomeTimeouts,
    AwayTimeouts,
    // Baseball and softball
    Inning,
    Balls,
    Strikes,
    Outs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Score,
    Clock,
    Period,
    Shot,
    Count,
    /// One digit: timeouts left, balls, strikes, outs.
    Digit,
    /// Football's down: 1 to 4, shown as 1st to 4th.
    Down,
    /// Yards: to go (or Goal, Inches) and the ball's yard line.
    Yards,
    /// Baseball's inning, shown as 1st, 2nd and so on.
    Inning,
}

impl Field {
    pub const ALL: [Field; 16] = [
        Field::HomeScore,
        Field::AwayScore,
        Field::Clock,
        Field::Period,
        Field::ShotClock,
        Field::HomeFouls,
        Field::AwayFouls,
        Field::Down,
        Field::ToGo,
        Field::BallOn,
        Field::HomeTimeouts,
        Field::AwayTimeouts,
        Field::Inning,
        Field::Balls,
        Field::Strikes,
        Field::Outs,
    ];

    pub fn kind(self) -> Kind {
        match self {
            Field::HomeScore | Field::AwayScore => Kind::Score,
            Field::Clock => Kind::Clock,
            Field::Period => Kind::Period,
            Field::ShotClock => Kind::Shot,
            Field::HomeFouls | Field::AwayFouls => Kind::Count,
            Field::Down => Kind::Down,
            Field::ToGo | Field::BallOn => Kind::Yards,
            Field::HomeTimeouts | Field::AwayTimeouts | Field::Balls | Field::Strikes | Field::Outs => Kind::Digit,
            Field::Inning => Kind::Inning,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Field::HomeScore => "homeScore",
            Field::AwayScore => "awayScore",
            Field::Clock => "clock",
            Field::Period => "period",
            Field::ShotClock => "shotClock",
            Field::HomeFouls => "homeFouls",
            Field::AwayFouls => "awayFouls",
            Field::Down => "down",
            Field::ToGo => "toGo",
            Field::BallOn => "ballOn",
            Field::HomeTimeouts => "homeTimeouts",
            Field::AwayTimeouts => "awayTimeouts",
            Field::Inning => "inning",
            Field::Balls => "balls",
            Field::Strikes => "strikes",
            Field::Outs => "outs",
        }
    }

    pub fn from_id(id: &str) -> Option<Field> {
        Field::ALL.into_iter().find(|f| f.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Field::HomeScore => "Home score",
            Field::AwayScore => "Away score",
            Field::Clock => "Game clock",
            Field::Period => "Period",
            Field::ShotClock => "Shot clock",
            Field::HomeFouls => "Home fouls",
            Field::AwayFouls => "Away fouls",
            Field::Down => "Down",
            Field::ToGo => "To go",
            Field::BallOn => "Ball on",
            Field::HomeTimeouts => "Home timeouts",
            Field::AwayTimeouts => "Away timeouts",
            Field::Inning => "Inning",
            Field::Balls => "Balls",
            Field::Strikes => "Strikes",
            Field::Outs => "Outs",
        }
    }

    /// The name ScoreSight gives this field by default.
    pub fn scoresight_name(self) -> &'static str {
        match self {
            Field::HomeScore => "Home Score",
            Field::AwayScore => "Away Score",
            Field::Clock => "Time",
            Field::Period => "Period",
            Field::ShotClock => "Shot Clock",
            Field::HomeFouls => "Home Fouls",
            Field::AwayFouls => "Away Fouls",
            Field::Down => "Down",
            Field::ToGo => "To Go",
            Field::BallOn => "Ball On",
            Field::HomeTimeouts => "Home Timeouts",
            Field::AwayTimeouts => "Away Timeouts",
            Field::Inning => "Inning",
            Field::Balls => "Balls",
            Field::Strikes => "Strikes",
            Field::Outs => "Outs",
        }
    }

    /// The same field for the other team (swapping home and away).
    pub fn swapped(self) -> Field {
        match self {
            Field::HomeScore => Field::AwayScore,
            Field::AwayScore => Field::HomeScore,
            Field::HomeFouls => Field::AwayFouls,
            Field::AwayFouls => Field::HomeFouls,
            Field::HomeTimeouts => Field::AwayTimeouts,
            Field::AwayTimeouts => Field::HomeTimeouts,
            other => other,
        }
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid pattern"))
}

/// Clean a raw reading for a field kind. `None` when it isn't a usable value.
pub fn clean(kind: Kind, raw: &str) -> Option<String> {
    let s = raw.trim();
    match kind {
        Kind::Score | Kind::Count => {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
            // One stray character is tolerated ("B8"), more is junk.
            let others = s.chars().filter(|c| !c.is_ascii_digit() && !c.is_whitespace()).count();
            if digits.is_empty() || digits.len() > 3 || others > 1 {
                return None;
            }
            let n: u32 = digits.parse().ok()?;
            let max = if kind == Kind::Score { 299 } else { 30 };
            (n <= max).then(|| n.to_string())
        }
        Kind::Clock => clean_clock(s),
        Kind::Period => clean_period(s),
        Kind::Shot => clean_shot(s),
        Kind::Digit => {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
            let others = s.chars().filter(|c| !c.is_ascii_digit() && !c.is_whitespace()).count();
            (digits.len() == 1 && others == 0).then_some(digits)
        }
        Kind::Down => clean_down(s),
        Kind::Yards => clean_yards(s),
        Kind::Inning => clean_inning(s),
    }
}

/// 1st, 2nd, 3rd, 4th, 11th, 21st... for any number.
pub fn ordinal_of(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A number written plainly or as an ordinal ("3", "3rd", "3RD").
fn number_or_ordinal(s: &str) -> Option<u32> {
    static ORD: OnceLock<Regex> = OnceLock::new();
    let m = re(&ORD, r"(?i)^(\d{1,2})\s*(st|nd|rd|th)?$").captures(s.trim())?;
    m[1].parse().ok()
}

fn clean_down(s: &str) -> Option<String> {
    let n = number_or_ordinal(s)?;
    (1..=4).contains(&n).then(|| ordinal_of(n))
}

fn clean_inning(s: &str) -> Option<String> {
    let n = number_or_ordinal(s)?;
    (1..=30).contains(&n).then(|| ordinal_of(n))
}

/// Yards to go or the ball's yard line: 1 to 99, or Goal or Inches to go.
fn clean_yards(s: &str) -> Option<String> {
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    match t.as_str() {
        "g" | "gl" | "goal" => return Some("Goal".into()),
        "in" | "inch" | "inches" => return Some("Inches".into()),
        _ => {}
    }
    if (1..=2).contains(&t.len()) && t.chars().all(|c| c.is_ascii_digit()) {
        let n: u32 = t.parse().ok()?;
        return (n >= 1).then(|| n.to_string());
    }
    None
}

fn mss(min: Option<&str>, sec: u32) -> Option<String> {
    let min: u32 = min.unwrap_or("0").parse().unwrap_or(0);
    (sec < 60).then(|| format!("{min}:{sec:02}"))
}

fn clean_clock(s: &str) -> Option<String> {
    static COLON: OnceLock<Regex> = OnceLock::new();
    static TENTHS: OnceLock<Regex> = OnceLock::new();
    static DOT: OnceLock<Regex> = OnceLock::new();
    static NONE: OnceLock<Regex> = OnceLock::new();
    static SECS: OnceLock<Regex> = OnceLock::new();
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    // 5:58, 05:58, :45 (and a colon read as a semicolon)
    if let Some(m) = re(&COLON, r"^(\d{1,2})?[:;](\d{2})$").captures(&t) {
        return mss(m.get(1).map(|x| x.as_str()), m[2].parse().ok()?);
    }
    // 45.3: seconds and tenths
    if let Some(m) = re(&TENTHS, r"^(\d{1,2})\.(\d)$").captures(&t) {
        let secs: u32 = m[1].parse().ok()?;
        return (secs < 60).then(|| format!("{secs}.{}", &m[2]));
    }
    // 5.58: the colon read as a dot
    if let Some(m) = re(&DOT, r"^(\d{1,2})\.(\d{2})$").captures(&t) {
        return mss(Some(&m[1]), m[2].parse().ok()?);
    }
    // 558: the colon not read at all
    if let Some(m) = re(&NONE, r"^(\d{1,2})(\d{2})$").captures(&t) {
        return mss(Some(&m[1]), m[2].parse().ok()?);
    }
    // 45: seconds
    if let Some(m) = re(&SECS, r"^(\d{1,2})$").captures(&t) {
        return mss(None, m[1].parse().ok()?);
    }
    None
}

pub(crate) fn ordinal(n: u32) -> Option<&'static str> {
    match n {
        1 => Some("1st"),
        2 => Some("2nd"),
        3 => Some("3rd"),
        4 => Some("4th"),
        _ => None,
    }
}

fn clean_period(s: &str) -> Option<String> {
    static ORD: OnceLock<Regex> = OnceLock::new();
    static OT: OnceLock<Regex> = OnceLock::new();
    static WORD: OnceLock<Regex> = OnceLock::new();
    if s.is_empty() {
        return None;
    }
    if s.len() == 1 && s.chars().all(|c| c.is_ascii_digit()) {
        let n: u32 = s.parse().ok()?;
        return match n {
            0 => None,
            1..=4 => ordinal(n).map(String::from),
            5 => Some("OT".into()),
            _ => Some(format!("{}OT", n - 4)),
        };
    }
    if let Some(m) = re(&ORD, r"(?i)^(\d)\s*(st|nd|rd|th)$").captures(s) {
        let n: u32 = m[1].parse().ok()?;
        return Some(ordinal(n).map(String::from).unwrap_or_else(|| format!("{n}th")));
    }
    if re(&OT, r"(?i)^(\d)?\s*OT\s*(\d)?$").is_match(s) {
        return Some(s.to_uppercase().split_whitespace().collect());
    }
    if re(&WORD, r"^[A-Za-z]{2,6}$").is_match(s) {
        return Some(s.to_uppercase()); // HALF, FINAL
    }
    None
}

fn clean_shot(s: &str) -> Option<String> {
    if s.is_empty() || s.chars().all(|c| matches!(c, '-' | '–' | '—')) {
        return Some(String::new()); // blank: shot clock off
    }
    if (1..=2).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit()) {
        return Some(s.parse::<u32>().ok()?.to_string());
    }
    let b = s.as_bytes();
    if b.len() == 3 && b[0].is_ascii_digit() && b[1] == b'.' && b[2].is_ascii_digit() {
        return Some(s.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_clock_readings() {
        let ok = [
            ("5:58", "5:58"),
            ("05:58", "5:58"),
            ("12:00", "12:00"),
            (":45", "0:45"),
            ("0:07", "0:07"),
            ("45.3", "45.3"),
            ("4.5", "4.5"),
            ("5.58", "5:58"),
            ("558", "5:58"),
            ("1200", "12:00"),
            ("45", "0:45"),
            (" 7 : 30 ", "7:30"),
            ("7;30", "7:30"),
        ];
        for (raw, want) in ok {
            assert_eq!(clean(Kind::Clock, raw).as_deref(), Some(want), "{raw}");
        }
        for raw in ["", "12:75", "ab:cd", "1:2:3", "99.99", "5:5", "875"] {
            assert_eq!(clean(Kind::Clock, raw), None, "{raw}");
        }
    }

    #[test]
    fn scores_counts_periods_and_shot_clock() {
        assert_eq!(clean(Kind::Score, "33").as_deref(), Some("33"));
        assert_eq!(clean(Kind::Score, " 7").as_deref(), Some("7"));
        assert_eq!(clean(Kind::Score, ""), None);
        assert!(clean(Kind::Score, "B8").is_some(), "one stray character is tolerated");
        assert_eq!(clean(Kind::Score, "abc"), None);
        assert_eq!(clean(Kind::Score, "1234"), None);
        assert_eq!(clean(Kind::Count, "45"), None);
        assert_eq!(clean(Kind::Period, "3rd").as_deref(), Some("3rd"));
        assert_eq!(clean(Kind::Period, "3RD").as_deref(), Some("3rd"));
        assert_eq!(clean(Kind::Period, "2").as_deref(), Some("2nd"));
        assert_eq!(clean(Kind::Period, "5").as_deref(), Some("OT"));
        assert_eq!(clean(Kind::Period, "6").as_deref(), Some("2OT"));
        assert_eq!(clean(Kind::Period, "ot").as_deref(), Some("OT"));
        assert_eq!(clean(Kind::Period, "2 ot").as_deref(), Some("2OT"));
        assert_eq!(clean(Kind::Period, "Half").as_deref(), Some("HALF"));
        assert_eq!(clean(Kind::Period, "0"), None);
        assert_eq!(clean(Kind::Period, "3r#d!"), None);
        assert_eq!(clean(Kind::Shot, "").as_deref(), Some(""));
        assert_eq!(clean(Kind::Shot, "--").as_deref(), Some(""));
        assert_eq!(clean(Kind::Shot, "07").as_deref(), Some("7"));
        assert_eq!(clean(Kind::Shot, "4.2").as_deref(), Some("4.2"));
        assert_eq!(clean(Kind::Shot, "x9"), None);
    }

    #[test]
    fn football_and_baseball_readings() {
        assert_eq!(clean(Kind::Digit, "3").as_deref(), Some("3"));
        assert_eq!(clean(Kind::Digit, "12"), None);
        assert_eq!(clean(Kind::Digit, "B"), None);
        assert_eq!(clean(Kind::Down, "2").as_deref(), Some("2nd"));
        assert_eq!(clean(Kind::Down, "3RD").as_deref(), Some("3rd"));
        assert_eq!(clean(Kind::Down, "5"), None);
        assert_eq!(clean(Kind::Down, "0"), None);
        assert_eq!(clean(Kind::Yards, "10").as_deref(), Some("10"));
        assert_eq!(clean(Kind::Yards, "07").as_deref(), Some("7"));
        assert_eq!(clean(Kind::Yards, "goal").as_deref(), Some("Goal"));
        assert_eq!(clean(Kind::Yards, "G").as_deref(), Some("Goal"));
        assert_eq!(clean(Kind::Yards, "in").as_deref(), Some("Inches"));
        assert_eq!(clean(Kind::Yards, "0"), None);
        assert_eq!(clean(Kind::Yards, "100"), None);
        assert_eq!(clean(Kind::Inning, "7").as_deref(), Some("7th"));
        assert_eq!(clean(Kind::Inning, "11").as_deref(), Some("11th"));
        assert_eq!(clean(Kind::Inning, "21").as_deref(), Some("21st"));
        assert_eq!(clean(Kind::Inning, "2nd").as_deref(), Some("2nd"));
        assert_eq!(ordinal_of(12), "12th");
        assert_eq!(ordinal_of(23), "23rd");
    }

    #[test]
    fn field_ids_round_trip() {
        for f in Field::ALL {
            assert_eq!(Field::from_id(f.id()), Some(f));
            assert_eq!(f.swapped().swapped(), f);
        }
        assert_eq!(serde_json::to_string(&Field::ShotClock).unwrap(), "\"shotClock\"");
    }
}
