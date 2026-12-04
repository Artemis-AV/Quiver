//! The scoreboard: team setup, what's on air, and the live values, for
//! basketball, football, baseball and softball.
//!
//! Each field is either `Auto` (read from the scoreboard reader when it has a
//! reading) or `Manual` (set from the controls). An auto field the reader
//! doesn't cover falls back to its manual value, so fouls can be kept by hand
//! while the scores come from the reader. A change that could be a misread has
//! to read the same `stable_reads` times in a row before it goes on air (see
//! [`needs_confirm`]).
//!
//! Time is passed in as milliseconds on a monotonic clock, so everything here
//! is deterministic and testable.

use crate::clock::{clock_to_ms, ms_to_clock, PERIODS};
use crate::fields::{clean, ordinal_of, Field, Kind};
use crate::lenient::{clean_text, is_hex_color, lenient, merge};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Home,
    Away,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Home => Side::Away,
            Side::Away => Side::Home,
        }
    }
    pub fn score_field(self) -> Field {
        match self {
            Side::Home => Field::HomeScore,
            Side::Away => Field::AwayScore,
        }
    }
    pub fn fouls_field(self) -> Field {
        match self {
            Side::Home => Field::HomeFouls,
            Side::Away => Field::AwayFouls,
        }
    }
}

/// The sport being scored: which numbers there are, and their controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sport {
    #[default]
    Basketball,
    Football,
    Baseball,
    Softball,
}

impl Sport {
    /// The numbers this sport has, in the order the app lists them.
    pub fn fields(self) -> &'static [Field] {
        match self {
            Sport::Basketball => &[Field::HomeScore, Field::AwayScore, Field::Clock, Field::Period, Field::ShotClock, Field::HomeFouls, Field::AwayFouls],
            Sport::Football => &[
                Field::HomeScore,
                Field::AwayScore,
                Field::Clock,
                Field::Period,
                Field::Down,
                Field::ToGo,
                Field::BallOn,
                Field::ShotClock,
                Field::HomeTimeouts,
                Field::AwayTimeouts,
            ],
            Sport::Baseball | Sport::Softball => &[Field::HomeScore, Field::AwayScore, Field::Inning, Field::Balls, Field::Strikes, Field::Outs],
        }
    }

    /// What a field is called in this sport.
    pub fn label(self, f: Field) -> &'static str {
        match (self, f) {
            (Sport::Football, Field::Period) => "Quarter",
            (Sport::Football, Field::ShotClock) => "Play clock",
            (Sport::Baseball | Sport::Softball, Field::HomeScore) => "Home runs",
            (Sport::Baseball | Sport::Softball, Field::AwayScore) => "Away runs",
            _ => f.label(),
        }
    }

    /// How long a period is, to start with.
    pub fn period_length(self) -> &'static str {
        match self {
            Sport::Football => "12:00",
            _ => "8:00",
        }
    }

    pub fn is_baseball(self) -> bool {
        matches!(self, Sport::Baseball | Sport::Softball)
    }

    pub fn id(self) -> &'static str {
        match self {
            Sport::Basketball => "basketball",
            Sport::Football => "football",
            Sport::Baseball => "baseball",
            Sport::Softball => "softball",
        }
    }
}

/// Which team has the ball (football).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Possession {
    #[default]
    None,
    Home,
    Away,
}

impl Possession {
    fn of(side: Option<Side>) -> Possession {
        match side {
            Some(Side::Home) => Possession::Home,
            Some(Side::Away) => Possession::Away,
            None => Possession::None,
        }
    }
    fn is(self, side: Side) -> bool {
        matches!((self, side), (Possession::Home, Side::Home) | (Possession::Away, Side::Away))
    }
}

/// What a pitch was (baseball and softball).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pitch {
    Ball,
    Strike,
    /// A strike, except it never makes the third one.
    Foul,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Team {
    #[serde(deserialize_with = "lenient")]
    pub name: String,
    #[serde(deserialize_with = "lenient")]
    pub color: String,
    /// A file in the app's logos folder.
    #[serde(deserialize_with = "lenient")]
    pub logo: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Teams {
    #[serde(deserialize_with = "lenient")]
    pub home: Team,
    #[serde(deserialize_with = "lenient")]
    pub away: Team,
}

pub const HOME_COLOR: &str = "#9038a6";
pub const AWAY_COLOR: &str = "#498edc";

impl Default for Teams {
    fn default() -> Self {
        Teams {
            home: Team { name: "HOME".into(), color: HOME_COLOR.into(), logo: String::new() },
            away: Team { name: "AWAY".into(), color: AWAY_COLOR.into(), logo: String::new() },
        }
    }
}

impl Teams {
    pub fn get(&self, side: Side) -> &Team {
        match side {
            Side::Home => &self.home,
            Side::Away => &self.away,
        }
    }
    pub fn get_mut(&mut self, side: Side) -> &mut Team {
        match side {
            Side::Home => &mut self.home,
            Side::Away => &mut self.away,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Show {
    /// The scorebug is on air.
    #[serde(deserialize_with = "lenient")]
    pub bug: bool,
    #[serde(deserialize_with = "lenient")]
    pub caption: bool,
    #[serde(deserialize_with = "lenient")]
    pub fouls: bool,
    #[serde(deserialize_with = "lenient")]
    pub shot_clock: bool,
}

impl Default for Show {
    fn default() -> Self {
        Show { bug: false, caption: false, fouls: false, shot_clock: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    #[default]
    Bottom,
    Top,
    Center,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    #[serde(deserialize_with = "lenient")]
    pub position: Position,
    /// Percent, 50 to 150.
    #[serde(deserialize_with = "lenient")]
    pub scale: u32,
    #[serde(deserialize_with = "lenient")]
    pub offset_x: i32,
    #[serde(deserialize_with = "lenient")]
    pub offset_y: i32,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { position: Position::Bottom, scale: 100, offset_x: 0, offset_y: 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Manual {
    #[serde(deserialize_with = "lenient")]
    pub home_score: u32,
    #[serde(deserialize_with = "lenient")]
    pub away_score: u32,
    #[serde(deserialize_with = "lenient")]
    pub clock: String,
    #[serde(deserialize_with = "lenient")]
    pub period: String,
    #[serde(deserialize_with = "lenient")]
    pub shot_clock: String,
    #[serde(deserialize_with = "lenient")]
    pub home_fouls: u32,
    #[serde(deserialize_with = "lenient")]
    pub away_fouls: u32,
    // Football
    /// 1st to 4th, or empty (no down: a kickoff or a try).
    #[serde(deserialize_with = "lenient")]
    pub down: String,
    /// Yards to go, "Goal" or "Inches"; empty with no down.
    #[serde(deserialize_with = "lenient")]
    pub to_go: String,
    /// The ball's yard line, 1 to 50; empty when it isn't shown.
    #[serde(deserialize_with = "lenient")]
    pub ball_on: String,
    #[serde(deserialize_with = "lenient")]
    pub home_timeouts: u32,
    #[serde(deserialize_with = "lenient")]
    pub away_timeouts: u32,
    #[serde(deserialize_with = "lenient")]
    pub possession: Possession,
    /// A penalty flag is down.
    #[serde(deserialize_with = "lenient")]
    pub flag: bool,
    // Baseball and softball
    #[serde(deserialize_with = "lenient")]
    pub inning: String,
    /// The top of the inning (the away team bats).
    #[serde(deserialize_with = "lenient")]
    pub top: bool,
    #[serde(deserialize_with = "lenient")]
    pub balls: u32,
    #[serde(deserialize_with = "lenient")]
    pub strikes: u32,
    #[serde(deserialize_with = "lenient")]
    pub outs: u32,
    /// Runners on first, second and third.
    #[serde(deserialize_with = "lenient")]
    pub first: bool,
    #[serde(deserialize_with = "lenient")]
    pub second: bool,
    #[serde(deserialize_with = "lenient")]
    pub third: bool,
}

impl Default for Manual {
    fn default() -> Self {
        Manual {
            home_score: 0,
            away_score: 0,
            clock: "8:00".into(),
            period: "1st".into(),
            shot_clock: String::new(),
            home_fouls: 0,
            away_fouls: 0,
            down: String::new(),
            to_go: String::new(),
            ball_on: String::new(),
            home_timeouts: 3,
            away_timeouts: 3,
            possession: Possession::None,
            flag: false,
            inning: "1st".into(),
            top: true,
            balls: 0,
            strikes: 0,
            outs: 0,
            first: false,
            second: false,
            third: false,
        }
    }
}

impl Manual {
    pub fn get(&self, f: Field) -> String {
        match f {
            Field::HomeScore => self.home_score.to_string(),
            Field::AwayScore => self.away_score.to_string(),
            Field::Clock => self.clock.clone(),
            Field::Period => self.period.clone(),
            Field::ShotClock => self.shot_clock.clone(),
            Field::HomeFouls => self.home_fouls.to_string(),
            Field::AwayFouls => self.away_fouls.to_string(),
            Field::Down => self.down.clone(),
            Field::ToGo => self.to_go.clone(),
            Field::BallOn => self.ball_on.clone(),
            Field::HomeTimeouts => self.home_timeouts.to_string(),
            Field::AwayTimeouts => self.away_timeouts.to_string(),
            Field::Inning => self.inning.clone(),
            Field::Balls => self.balls.to_string(),
            Field::Strikes => self.strikes.to_string(),
            Field::Outs => self.outs.to_string(),
        }
    }

    /// Set from text; ignored if it doesn't clean up to a valid value.
    pub fn set(&mut self, f: Field, value: &str) -> bool {
        let Some(v) = clean(f.kind(), value) else { return false };
        match f {
            Field::HomeScore => self.home_score = v.parse().unwrap_or(0),
            Field::AwayScore => self.away_score = v.parse().unwrap_or(0),
            Field::Clock => self.clock = v,
            Field::Period => self.period = v,
            Field::ShotClock => self.shot_clock = v,
            Field::HomeFouls => self.home_fouls = v.parse().unwrap_or(0),
            Field::AwayFouls => self.away_fouls = v.parse().unwrap_or(0),
            Field::Down => self.down = v,
            Field::ToGo => self.to_go = v,
            Field::BallOn => self.ball_on = v,
            Field::HomeTimeouts => self.home_timeouts = v.parse().unwrap_or(0),
            Field::AwayTimeouts => self.away_timeouts = v.parse().unwrap_or(0),
            Field::Inning => self.inning = v,
            Field::Balls => self.balls = v.parse().unwrap_or(0),
            Field::Strikes => self.strikes = v.parse().unwrap_or(0),
            Field::Outs => self.outs = v.parse().unwrap_or(0),
        }
        true
    }

    /// A new count for a new batter.
    fn new_batter(&mut self) {
        self.balls = 0;
        self.strikes = 0;
    }

    /// Three outs: the next half-inning, with nobody on and no count.
    fn next_half(&mut self, delta: i32) {
        let n = self.inning_number() as i32;
        let halves = (n - 1) * 2 + if self.top { 0 } else { 1 } + delta.signum();
        let halves = halves.clamp(0, 2 * 30 - 1);
        self.inning = ordinal_of((halves / 2 + 1) as u32);
        self.top = halves % 2 == 0;
        self.outs = 0;
        self.new_batter();
        self.first = false;
        self.second = false;
        self.third = false;
    }

    fn inning_number(&self) -> u32 {
        self.inning.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().unwrap_or(1).max(1)
    }

    fn set_empty(&mut self, f: Field) {
        match f {
            Field::Down => self.down.clear(),
            Field::ToGo => self.to_go.clear(),
            Field::BallOn => self.ball_on.clear(),
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// From the scoreboard reader when it has a reading, otherwise manual.
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScoreboardConfig {
    #[serde(deserialize_with = "lenient")]
    pub sport: Sport,
    #[serde(deserialize_with = "lenient")]
    pub teams: Teams,
    #[serde(deserialize_with = "lenient")]
    pub show: Show,
    #[serde(deserialize_with = "lenient")]
    pub caption: String,
    /// Team fouls that put the other team in the bonus; 0 turns it off.
    #[serde(deserialize_with = "lenient")]
    pub bonus_at: u32,
    /// Whether fouls go back to zero when the period changes.
    #[serde(deserialize_with = "lenient")]
    pub reset_fouls_each_period: bool,
    #[serde(deserialize_with = "lenient")]
    pub period_length: String,
    #[serde(deserialize_with = "lenient")]
    pub layout: Layout,
    #[serde(deserialize_with = "lenient")]
    pub manual: Manual,
    #[serde(deserialize_with = "lenient")]
    pub mode: BTreeMap<Field, Mode>,
    /// Readings that must agree before a possible misread goes on air.
    #[serde(deserialize_with = "lenient")]
    pub stable_reads: u32,
    /// Football: each team's timeouts at the start (and the second half).
    #[serde(deserialize_with = "lenient")]
    pub timeouts: u32,
}

impl Default for ScoreboardConfig {
    fn default() -> Self {
        ScoreboardConfig {
            sport: Sport::Basketball,
            teams: Teams::default(),
            show: Show::default(),
            caption: String::new(),
            bonus_at: 5,
            reset_fouls_each_period: true,
            period_length: "8:00".into(),
            layout: Layout::default(),
            manual: Manual::default(),
            mode: Field::ALL.iter().map(|f| (*f, Mode::Auto)).collect(),
            stable_reads: 2,
            timeouts: 3,
        }
    }
}

/// A logo file name the app wrote (`home-<hex>.png`).
pub fn is_logo_name(s: &str) -> bool {
    let Some((stem, ext)) = s.rsplit_once('.') else { return false };
    let Some((side, hex)) = stem.split_once('-') else { return false };
    side.chars().all(|c| c.is_ascii_lowercase())
        && !side.is_empty()
        && (8..=32).contains(&hex.len())
        && hex.chars().all(|c| c.is_ascii_hexdigit())
        && matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
}

impl ScoreboardConfig {
    /// Fill in defaults and clamp everything. Used on load and after every change.
    pub fn normalize(&mut self) {
        let d = ScoreboardConfig::default();
        for side in [Side::Home, Side::Away] {
            let def = d.teams.get(side).clone();
            let t = self.teams.get_mut(side);
            t.name = clean_text(&t.name, 24);
            t.color = if is_hex_color(&t.color) { t.color.to_lowercase() } else { def.color };
            if !is_logo_name(&t.logo) {
                t.logo.clear();
            }
        }
        self.caption = clean_text(&self.caption, 80);
        self.bonus_at = self.bonus_at.min(20);
        self.period_length = match clean(Kind::Clock, &self.period_length) {
            Some(v) if !v.contains('.') && v != "0:00" => v,
            _ => d.period_length,
        };
        self.layout.scale = self.layout.scale.clamp(50, 150);
        self.layout.offset_x = self.layout.offset_x.clamp(-900, 900);
        self.layout.offset_y = self.layout.offset_y.clamp(-500, 500);
        let m = &mut self.manual;
        m.home_score = m.home_score.min(299);
        m.away_score = m.away_score.min(299);
        m.home_fouls = m.home_fouls.min(30);
        m.away_fouls = m.away_fouls.min(30);
        for (f, fallback) in [(Field::Clock, d.manual.clock), (Field::Period, d.manual.period)] {
            let cur = m.get(f);
            if !m.set(f, &cur) {
                m.set(f, &fallback);
            }
        }
        let shot = m.shot_clock.clone();
        if !m.set(Field::ShotClock, &shot) {
            m.shot_clock.clear();
        }
        // Football and baseball: what doesn't read as a valid value goes back
        // to empty (or the start of the game).
        for f in [Field::Down, Field::ToGo, Field::BallOn] {
            let cur = m.get(f);
            if !cur.is_empty() && !m.set(f, &cur) {
                m.set_empty(f);
            }
        }
        if m.ball_on.parse::<u32>().is_ok_and(|n| n > 50) {
            m.ball_on.clear();
        }
        let inning = m.inning.clone();
        if !m.set(Field::Inning, &inning) {
            m.inning = "1st".into();
        }
        m.home_timeouts = m.home_timeouts.min(9);
        m.away_timeouts = m.away_timeouts.min(9);
        m.balls = m.balls.min(4);
        m.strikes = m.strikes.min(3);
        m.outs = m.outs.min(3);
        self.timeouts = self.timeouts.min(9);
        for f in Field::ALL {
            self.mode.entry(f).or_insert(Mode::Auto);
        }
        self.stable_reads = self.stable_reads.clamp(1, 5);
    }
}

/// Where a field's value comes from right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Reader,
    Manual,
    /// Auto, but the reader has no reading for it: the manual value is used.
    Fallback,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamDisplay {
    pub name: String,
    pub color: String,
    pub logo: String,
    pub score: String,
    pub fouls: String,
    pub bonus: bool,
    /// Football: timeouts left.
    pub timeouts: String,
    /// Football: this team has the ball. Baseball: this team is batting.
    pub possession: bool,
}

/// What the scorebug shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub visible: bool,
    pub show_caption: bool,
    pub caption: String,
    pub show_fouls: bool,
    pub home: TeamDisplay,
    pub away: TeamDisplay,
    pub period: String,
    pub clock: String,
    /// Empty when the shot clock is hidden or off.
    pub shot_clock: String,
    pub layout: Layout,
    pub sport: Sport,
    // Football
    pub down: String,
    pub to_go: String,
    pub ball_on: String,
    pub flag: bool,
    // Baseball and softball
    pub inning: String,
    pub top: bool,
    pub balls: String,
    pub strikes: String,
    pub outs: String,
    /// Runners on first, second and third.
    pub bases: [bool; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockOp {
    #[default]
    Toggle,
    Start,
    Stop,
    Reset,
    Set,
    Adjust,
}

/// A button press from the app or a phone.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Action {
    Score { team: Side, delta: i32 },
    SetScore { team: Side, value: u32 },
    Fouls { team: Side, delta: i32 },
    Period { delta: i32 },
    Clock {
        op: ClockOp,
        #[serde(default)]
        value: Option<String>,
        #[serde(default)]
        seconds: Option<i32>,
    },
    ShotClock { value: String },
    /// Put the scorebug on or off air.
    OnAir { on: bool },
    NewGame,
    ResetFouls,
    SwapTeams,
    // Football
    Timeouts { team: Side, delta: i32 },
    /// Both teams' timeouts back to the full count (the second half).
    ResetTimeouts,
    /// Who has the ball; no team clears it.
    Possession {
        #[serde(default)]
        team: Option<Side>,
    },
    /// 1 to 4; 0 clears the down (and the distance).
    Down { value: u32 },
    /// Yards to go: a number, "Goal" or "Inches".
    ToGo { value: String },
    /// The ball's yard line, 1 to 50, or empty.
    BallOn { value: String },
    /// A new set of downs: 1st and 10.
    FirstDown,
    Flag { on: bool },
    // Baseball and softball
    Pitch { result: Pitch },
    /// Set the count.
    Count { balls: u32, strikes: u32 },
    Outs { delta: i32 },
    /// Turn a runner on or off: 1, 2 or 3.
    Base { base: u32 },
    ClearBases,
    /// The next (or previous) half-inning.
    HalfInning { delta: i32 },
    Inning { delta: i32 },
}

/// Does a new reading need confirming before it goes on air? Scores, fouls and
/// the period always do. Clocks only when they jump: counting down a second at
/// a time is accepted at once, but a jump (or a misread) must read the same twice.
pub fn needs_confirm(kind: Kind, prev: Option<&str>, next: &str) -> bool {
    match kind {
        Kind::Score | Kind::Count | Kind::Period | Kind::Digit | Kind::Down | Kind::Yards | Kind::Inning => true,
        Kind::Clock => match prev {
            None => false,
            Some(p) => {
                let a = clock_to_ms(p) as i64;
                let b = clock_to_ms(next) as i64;
                b > a + 500 || a - b > 2500
            }
        },
        Kind::Shot => match prev {
            None => false,
            Some(p) => {
                if p.is_empty() || next.is_empty() {
                    return true;
                }
                let a: f64 = p.parse().unwrap_or(0.0);
                let b: f64 = next.parse().unwrap_or(0.0);
                b > a + 0.5 || a - b > 2.5
            }
        },
    }
}

#[derive(Clone, Debug, Default)]
struct ManualClock {
    running: bool,
    remaining_ms: u64,
    started_at: u64,
}

/// What the reader last saw for a field, for the setup screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldStatus {
    pub field: Option<Field>,
    pub label: &'static str,
    pub source: Option<Source>,
    pub mode: Mode,
    pub value: String,
    /// The last raw reading, before cleanup.
    pub raw: Option<String>,
    /// A changed value waiting to read the same again.
    pub pending: Option<String>,
    pub ignored: u32,
    /// Milliseconds since the reader last saw this field.
    pub age_ms: Option<u64>,
}

pub struct Scoreboard {
    pub cfg: ScoreboardConfig,
    live: BTreeMap<Field, String>,
    pending: BTreeMap<Field, (String, u32)>,
    ignored: BTreeMap<Field, u32>,
    raw: BTreeMap<Field, String>,
    seen_at: BTreeMap<Field, u64>,
    clock: ManualClock,
    rev: u64,
    dirty: bool,
}

impl Scoreboard {
    pub fn new(mut cfg: ScoreboardConfig) -> Self {
        cfg.normalize();
        let remaining_ms = clock_to_ms(&cfg.manual.clock);
        Scoreboard {
            cfg,
            live: BTreeMap::new(),
            pending: BTreeMap::new(),
            ignored: BTreeMap::new(),
            raw: BTreeMap::new(),
            seen_at: BTreeMap::new(),
            clock: ManualClock { running: false, remaining_ms, started_at: 0 },
            rev: 1,
            dirty: false,
        }
    }

    /// Bumps whenever what the scorebug or the controls show may have changed.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// True once after a change worth saving.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    fn changed(&mut self, persist: bool) {
        self.rev += 1;
        if persist {
            self.dirty = true;
        }
    }

    pub fn clock_running(&self) -> bool {
        self.clock.running
    }

    fn manual_clock_ms(&self, now: u64) -> u64 {
        let c = &self.clock;
        if c.running {
            c.remaining_ms.saturating_sub(now.saturating_sub(c.started_at))
        } else {
            c.remaining_ms
        }
    }

    pub fn source(&self, f: Field) -> Source {
        if self.cfg.mode.get(&f) == Some(&Mode::Manual) {
            Source::Manual
        } else if self.live.contains_key(&f) {
            Source::Reader
        } else {
            Source::Fallback
        }
    }

    pub fn value(&self, f: Field, now: u64) -> String {
        if self.source(f) == Source::Reader {
            return self.live[&f].clone();
        }
        if f == Field::Clock {
            return ms_to_clock(self.manual_clock_ms(now));
        }
        self.cfg.manual.get(f)
    }

    pub fn display(&self, now: u64) -> Display {
        let c = &self.cfg;
        let fouls = |side: Side| self.value(side.fouls_field(), now);
        let team = |side: Side| {
            let t = c.teams.get(side);
            let other_fouls: u32 = fouls(side.other()).parse().unwrap_or(0);
            let timeouts = match side {
                Side::Home => Field::HomeTimeouts,
                Side::Away => Field::AwayTimeouts,
            };
            TeamDisplay {
                name: t.name.clone(),
                color: t.color.clone(),
                logo: t.logo.clone(),
                score: self.value(side.score_field(), now),
                fouls: fouls(side),
                bonus: c.sport == Sport::Basketball && c.bonus_at > 0 && other_fouls >= c.bonus_at,
                timeouts: self.value(timeouts, now),
                possession: if c.sport.is_baseball() { c.manual.top == (side == Side::Away) } else { c.manual.possession.is(side) },
            }
        };
        let m = &c.manual;
        Display {
            visible: c.show.bug,
            show_caption: c.show.caption && !c.caption.is_empty(),
            caption: c.caption.clone(),
            show_fouls: c.show.fouls,
            home: team(Side::Home),
            away: team(Side::Away),
            period: self.value(Field::Period, now),
            clock: self.value(Field::Clock, now),
            shot_clock: if c.show.shot_clock && !c.sport.is_baseball() { self.value(Field::ShotClock, now) } else { String::new() },
            layout: c.layout.clone(),
            sport: c.sport,
            down: self.value(Field::Down, now),
            to_go: self.value(Field::ToGo, now),
            ball_on: self.value(Field::BallOn, now),
            flag: m.flag,
            inning: self.value(Field::Inning, now),
            top: m.top,
            balls: self.value(Field::Balls, now),
            strikes: self.value(Field::Strikes, now),
            outs: self.value(Field::Outs, now),
            bases: [m.first, m.second, m.third],
        }
    }

    /// The sport's fields: their values and where they come from.
    pub fn field_status(&self, now: u64) -> Vec<FieldStatus> {
        let sport = self.cfg.sport;
        sport
            .fields()
            .iter()
            .map(|&f| FieldStatus {
                field: Some(f),
                label: sport.label(f),
                source: Some(self.source(f)),
                mode: self.cfg.mode.get(&f).copied().unwrap_or_default(),
                value: self.value(f, now),
                raw: self.raw.get(&f).cloned(),
                pending: self.pending.get(&f).map(|p| p.0.clone()),
                ignored: self.ignored.get(&f).copied().unwrap_or(0),
                age_ms: self.seen_at.get(&f).map(|t| now.saturating_sub(*t)),
            })
            .collect()
    }

    // ---- readings ------------------------------------------------------------------

    /// A raw reading for one field from the scoreboard reader or a feed.
    pub fn apply_reading(&mut self, f: Field, raw: &str, now: u64) {
        self.raw.insert(f, raw.to_string());
        self.seen_at.insert(f, now);
        let Some(v) = clean(f.kind(), raw) else {
            *self.ignored.entry(f).or_insert(0) += 1;
            return;
        };
        if self.live.get(&f) == Some(&v) {
            self.pending.remove(&f);
            return;
        }
        let stable = self.cfg.stable_reads;
        if let Some(prev) = self.live.get(&f) {
            if stable > 1 && needs_confirm(f.kind(), Some(prev), &v) {
                let p = self.pending.entry(f).or_insert_with(|| (v.clone(), 0));
                if p.0 == v {
                    p.1 += 1;
                } else {
                    *p = (v.clone(), 1);
                }
                if p.1 < stable {
                    return;
                }
            }
        }
        self.pending.remove(&f);
        self.live.insert(f, v);
        if self.source(f) == Source::Reader {
            self.changed(false);
        }
    }

    /// A different source or setup: forget what the reader said. With `keep`,
    /// fields that were on air from the reader keep their value as manual
    /// values, so nothing jumps.
    pub fn forget_readings(&mut self, keep: bool, now: u64) {
        if keep {
            for f in Field::ALL {
                if self.source(f) == Source::Reader {
                    let v = self.value(f, now);
                    self.seed_manual(f, &v, now);
                }
            }
        }
        self.live.clear();
        self.pending.clear();
        self.ignored.clear();
        self.raw.clear();
        self.seen_at.clear();
        self.changed(keep);
    }

    pub fn forget_field(&mut self, f: Field) {
        self.live.remove(&f);
        self.pending.remove(&f);
        self.ignored.remove(&f);
        self.raw.remove(&f);
        self.seen_at.remove(&f);
        self.changed(false);
    }

    fn seed_manual(&mut self, f: Field, value: &str, now: u64) {
        if f == Field::Clock {
            let running = self.clock.running;
            self.set_clock(value, !running, now);
        } else {
            self.cfg.manual.set(f, value);
        }
    }

    /// Switch a field between the reader and manual. Going manual keeps the
    /// value that's on air.
    pub fn set_mode(&mut self, f: Field, mode: Mode, now: u64) {
        if mode == Mode::Manual && self.source(f) == Source::Reader {
            let v = self.value(f, now);
            self.seed_manual(f, &v, now);
        }
        self.cfg.mode.insert(f, mode);
        self.changed(true);
    }

    // ---- changes from the app ------------------------------------------------------

    /// Apply a partial config (deep-merged, then normalized). Logos change only
    /// through [`Scoreboard::set_logo`].
    pub fn update(&mut self, patch: &serde_json::Value, now: u64) -> Result<(), String> {
        let before = self.cfg.clone();
        let mut v = serde_json::to_value(&self.cfg).map_err(|e| e.to_string())?;
        merge(&mut v, patch);
        let mut next: ScoreboardConfig = serde_json::from_value(v).map_err(|e| e.to_string())?;
        next.teams.home.logo = before.teams.home.logo.clone();
        next.teams.away.logo = before.teams.away.logo.clone();
        next.normalize();
        // Going manual keeps what's on air.
        let new_modes = next.mode.clone();
        for f in Field::ALL {
            if before.mode.get(&f) != new_modes.get(&f) && new_modes.get(&f) == Some(&Mode::Manual) {
                let patched_manual = patch.pointer(&format!("/manual/{}", f.id())).is_some();
                if !patched_manual && self.source(f) == Source::Reader {
                    let v = self.value(f, now);
                    next.manual.set(f, &v);
                }
            }
        }
        let clock_patched = patch.pointer("/manual/clock").is_some();
        let manual_clock = next.manual.clock.clone();
        let new_sport = next.sport != before.sport;
        if new_sport {
            // Another sport: its own period length (unless it was changed),
            // from the first period.
            if next.period_length == before.sport.period_length() {
                next.period_length = next.sport.period_length().into();
            }
            next.manual.period = "1st".into();
            next.manual.shot_clock.clear();
        }
        self.cfg = next;
        if clock_patched {
            self.set_clock(&manual_clock, false, now);
        } else if new_sport {
            let len = self.cfg.period_length.clone();
            self.set_clock(&len, true, now);
        }
        self.changed(true);
        Ok(())
    }

    pub fn set_logo(&mut self, side: Side, file: &str) {
        self.cfg.teams.get_mut(side).logo = file.to_string();
        self.cfg.normalize();
        self.changed(true);
    }

    pub fn act(&mut self, a: &Action, now: u64) -> Result<(), String> {
        let clamp = |d: i32| d.clamp(-10, 10);
        match a {
            Action::Score { team, delta } => {
                let m = &mut self.cfg.manual;
                let s = match team {
                    Side::Home => &mut m.home_score,
                    Side::Away => &mut m.away_score,
                };
                *s = (*s as i64 + clamp(*delta) as i64).clamp(0, 299) as u32;
            }
            Action::SetScore { team, value } => {
                let m = &mut self.cfg.manual;
                let s = match team {
                    Side::Home => &mut m.home_score,
                    Side::Away => &mut m.away_score,
                };
                *s = (*value).min(299);
            }
            Action::Fouls { team, delta } => {
                let m = &mut self.cfg.manual;
                let s = match team {
                    Side::Home => &mut m.home_fouls,
                    Side::Away => &mut m.away_fouls,
                };
                *s = (*s as i64 + clamp(*delta) as i64).clamp(0, 30) as u32;
            }
            Action::Period { delta } => {
                let m = &mut self.cfg.manual;
                let i = PERIODS.iter().position(|p| *p == m.period).unwrap_or(0) as i32;
                let next = (i + clamp(*delta)).clamp(0, PERIODS.len() as i32 - 1) as usize;
                if PERIODS[next] != m.period {
                    m.period = PERIODS[next].to_string();
                    if self.cfg.reset_fouls_each_period {
                        m.home_fouls = 0;
                        m.away_fouls = 0;
                    }
                }
            }
            Action::Clock { op, value, seconds } => match op {
                ClockOp::Start => self.start_clock(now),
                ClockOp::Stop => self.stop_clock(now),
                ClockOp::Toggle => {
                    if self.clock.running {
                        self.stop_clock(now)
                    } else {
                        self.start_clock(now)
                    }
                }
                ClockOp::Reset => {
                    let len = self.cfg.period_length.clone();
                    self.set_clock(&len, true, now);
                }
                ClockOp::Set => {
                    let v = value.as_deref().and_then(|v| clean(Kind::Clock, v));
                    let Some(v) = v else {
                        return Err("Enter the time as minutes:seconds, like 8:00.".into());
                    };
                    self.set_clock(&v, true, now);
                }
                ClockOp::Adjust => {
                    let secs = seconds.unwrap_or(0).clamp(-60, 60) as i64;
                    let left = (self.manual_clock_ms(now) as i64 + secs * 1000).max(0) as u64;
                    self.clock.remaining_ms = left;
                    if self.clock.running {
                        self.clock.started_at = now;
                    } else {
                        self.cfg.manual.clock = ms_to_clock(left);
                    }
                }
            },
            Action::ShotClock { value } => {
                if !self.cfg.manual.set(Field::ShotClock, value) {
                    return Err("Enter the shot clock in seconds, or leave it empty.".into());
                }
            }
            Action::OnAir { on } => self.cfg.show.bug = *on,
            Action::NewGame => {
                let timeouts = self.cfg.timeouts;
                let m = &mut self.cfg.manual;
                *m = Manual { clock: m.clock.clone(), home_timeouts: timeouts, away_timeouts: timeouts, ..Manual::default() };
                let len = self.cfg.period_length.clone();
                self.set_clock(&len, true, now);
            }
            Action::ResetFouls => {
                self.cfg.manual.home_fouls = 0;
                self.cfg.manual.away_fouls = 0;
            }
            Action::SwapTeams => {
                // Home and away were set up the wrong way round: swap everything per side.
                let c = &mut self.cfg;
                std::mem::swap(&mut c.teams.home, &mut c.teams.away);
                std::mem::swap(&mut c.manual.home_score, &mut c.manual.away_score);
                std::mem::swap(&mut c.manual.home_fouls, &mut c.manual.away_fouls);
                std::mem::swap(&mut c.manual.home_timeouts, &mut c.manual.away_timeouts);
                c.manual.possession = match c.manual.possession {
                    Possession::Home => Possession::Away,
                    Possession::Away => Possession::Home,
                    Possession::None => Possession::None,
                };
                if c.sport.is_baseball() {
                    // The team that was batting still is.
                    c.manual.top = !c.manual.top;
                }
                for (h, a) in [(Field::HomeScore, Field::AwayScore), (Field::HomeFouls, Field::AwayFouls), (Field::HomeTimeouts, Field::AwayTimeouts)] {
                    swap_keys(&mut c.mode, h, a);
                    swap_keys(&mut self.live, h, a);
                    swap_keys(&mut self.raw, h, a);
                    swap_keys(&mut self.ignored, h, a);
                    swap_keys(&mut self.seen_at, h, a);
                }
                self.pending.clear();
            }
            Action::Timeouts { team, delta } => {
                let m = &mut self.cfg.manual;
                let t = match team {
                    Side::Home => &mut m.home_timeouts,
                    Side::Away => &mut m.away_timeouts,
                };
                *t = (*t as i64 + clamp(*delta) as i64).clamp(0, 9) as u32;
            }
            Action::ResetTimeouts => {
                let n = self.cfg.timeouts;
                self.cfg.manual.home_timeouts = n;
                self.cfg.manual.away_timeouts = n;
            }
            Action::Possession { team } => self.cfg.manual.possession = Possession::of(*team),
            Action::Down { value } => {
                let m = &mut self.cfg.manual;
                if *value == 0 {
                    m.down.clear();
                    m.to_go.clear();
                } else {
                    let Some(d) = clean(Kind::Down, &value.to_string()) else {
                        return Err("A down is 1 to 4.".into());
                    };
                    m.down = d;
                    if m.to_go.is_empty() {
                        m.to_go = "10".into();
                    }
                }
            }
            Action::ToGo { value } => {
                let v = value.trim();
                if v.is_empty() {
                    self.cfg.manual.to_go.clear();
                } else if !self.cfg.manual.set(Field::ToGo, v) {
                    return Err("Yards to go are 1 to 99, Goal or Inches.".into());
                }
            }
            Action::BallOn { value } => {
                let v = value.trim();
                let ok = v.is_empty() || clean(Kind::Yards, v).and_then(|y| y.parse::<u32>().ok()).is_some_and(|n| n <= 50);
                if !ok {
                    return Err("The ball is on a yard line from 1 to 50.".into());
                }
                self.cfg.manual.ball_on = clean(Kind::Yards, v).unwrap_or_default();
            }
            Action::FirstDown => {
                let m = &mut self.cfg.manual;
                m.down = "1st".into();
                m.to_go = "10".into();
            }
            Action::Flag { on } => self.cfg.manual.flag = *on,
            Action::Pitch { result } => {
                let m = &mut self.cfg.manual;
                match result {
                    Pitch::Ball => {
                        m.balls += 1;
                        if m.balls >= 4 {
                            // A walk.
                            m.new_batter();
                        }
                    }
                    Pitch::Strike => {
                        m.strikes += 1;
                        if m.strikes >= 3 {
                            // A strikeout.
                            m.new_batter();
                            self.add_outs(1);
                        }
                    }
                    Pitch::Foul => m.strikes = (m.strikes + 1).min(2).max(m.strikes),
                }
            }
            Action::Count { balls, strikes } => {
                self.cfg.manual.balls = (*balls).min(3);
                self.cfg.manual.strikes = (*strikes).min(2);
            }
            Action::Outs { delta } => self.add_outs(clamp(*delta)),
            Action::Base { base } => {
                let m = &mut self.cfg.manual;
                match base {
                    1 => m.first = !m.first,
                    2 => m.second = !m.second,
                    3 => m.third = !m.third,
                    _ => return Err("Bases are 1, 2 and 3.".into()),
                }
            }
            Action::ClearBases => {
                let m = &mut self.cfg.manual;
                m.first = false;
                m.second = false;
                m.third = false;
            }
            Action::HalfInning { delta } => self.cfg.manual.next_half(*delta),
            Action::Inning { delta } => {
                let m = &mut self.cfg.manual;
                let n = (m.inning_number() as i64 + clamp(*delta) as i64).clamp(1, 30) as u32;
                m.inning = ordinal_of(n);
            }
        }
        self.cfg.normalize();
        self.changed(true);
        Ok(())
    }

    /// Outs, and with the third the side is retired: the next half-inning.
    fn add_outs(&mut self, delta: i32) {
        let m = &mut self.cfg.manual;
        let outs = m.outs as i32 + delta;
        if outs >= 3 {
            m.next_half(1);
        } else {
            m.outs = outs.max(0) as u32;
            if delta > 0 {
                m.new_batter();
            }
        }
    }

    // ---- the manual game clock -----------------------------------------------------

    fn set_clock(&mut self, text: &str, stop: bool, now: u64) {
        if stop {
            self.clock.running = false;
        }
        self.clock.remaining_ms = clock_to_ms(text);
        if self.clock.running {
            self.clock.started_at = now;
        }
        self.cfg.manual.clock = text.to_string();
        self.changed(true);
    }

    fn start_clock(&mut self, now: u64) {
        if self.clock.running || self.manual_clock_ms(now) == 0 {
            return;
        }
        self.clock.running = true;
        self.clock.started_at = now;
    }

    fn stop_clock(&mut self, now: u64) {
        if !self.clock.running {
            return;
        }
        self.clock.remaining_ms = self.manual_clock_ms(now);
        self.clock.running = false;
        self.cfg.manual.clock = ms_to_clock(self.clock.remaining_ms);
    }

    /// Call often (every frame is fine): stops the manual clock at zero.
    /// Returns true when the shown clock text may have changed.
    pub fn tick(&mut self, now: u64) -> bool {
        if !self.clock.running {
            return false;
        }
        if self.manual_clock_ms(now) == 0 {
            self.clock.running = false;
            self.clock.remaining_ms = 0;
            self.cfg.manual.clock = "0.0".into();
            self.changed(true);
        }
        true
    }
}

fn swap_keys<V>(map: &mut BTreeMap<Field, V>, a: Field, b: Field) {
    let va = map.remove(&a);
    let vb = map.remove(&b);
    if let Some(v) = va {
        map.insert(b, v);
    }
    if let Some(v) = vb {
        map.insert(a, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(sb: &mut Scoreboard, f: Field, raw: &str) {
        sb.apply_reading(f, raw, 0);
    }

    #[test]
    fn readings_go_on_air_and_junk_is_ignored() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        read(&mut sb, Field::HomeScore, "33");
        read(&mut sb, Field::AwayScore, "59");
        read(&mut sb, Field::Clock, "5:58");
        read(&mut sb, Field::Period, "3");
        let d = sb.display(0);
        assert_eq!((d.home.score.as_str(), d.away.score.as_str()), ("33", "59"));
        assert_eq!(d.clock, "5:58");
        assert_eq!(d.period, "3rd");
        read(&mut sb, Field::Clock, "5:#");
        assert_eq!(sb.display(0).clock, "5:58", "an unreadable clock keeps the last good value");
        let st = sb.field_status(0);
        assert_eq!(st.iter().find(|s| s.field == Some(Field::Clock)).unwrap().ignored, 1);
    }

    #[test]
    fn a_score_must_read_the_same_twice_before_it_changes() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        read(&mut sb, Field::HomeScore, "10");
        assert_eq!(sb.display(0).home.score, "10", "the first reading is taken as is");
        read(&mut sb, Field::HomeScore, "18"); // a misread
        assert_eq!(sb.display(0).home.score, "10");
        read(&mut sb, Field::HomeScore, "12");
        assert_eq!(sb.display(0).home.score, "10");
        read(&mut sb, Field::HomeScore, "12");
        assert_eq!(sb.display(0).home.score, "12");
        sb.update(&json!({ "stableReads": 1 }), 0).unwrap();
        read(&mut sb, Field::HomeScore, "14");
        assert_eq!(sb.display(0).home.score, "14", "with 1 read, changes are immediate");
    }

    #[test]
    fn a_counting_clock_goes_straight_on_air_and_a_jump_needs_a_second_reading() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        read(&mut sb, Field::Clock, "5:58");
        read(&mut sb, Field::Clock, "5:57");
        assert_eq!(sb.display(0).clock, "5:57", "one second down: immediate");
        read(&mut sb, Field::Clock, "3:57"); // a misread
        assert_eq!(sb.display(0).clock, "5:57");
        read(&mut sb, Field::Clock, "5:56");
        assert_eq!(sb.display(0).clock, "5:56");
        read(&mut sb, Field::Clock, "8:00"); // a new quarter: confirmed on the next reading
        assert_eq!(sb.display(0).clock, "5:56");
        read(&mut sb, Field::Clock, "8:00");
        assert_eq!(sb.display(0).clock, "8:00");
        read(&mut sb, Field::Clock, "59.9");
        read(&mut sb, Field::Clock, "59.9");
        read(&mut sb, Field::Clock, "59.8");
        assert_eq!(sb.display(0).clock, "59.8", "tenths count down too");
    }

    #[test]
    fn manual_fields_fallback_bonus_and_actions() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        read(&mut sb, Field::HomeScore, "33");
        read(&mut sb, Field::AwayScore, "59");
        assert_eq!(sb.source(Field::HomeFouls), Source::Fallback);
        for _ in 0..5 {
            sb.act(&Action::Fouls { team: Side::Away, delta: 1 }, 0).unwrap();
        }
        let d = sb.display(0);
        assert_eq!(d.away.fouls, "5");
        assert!(d.home.bonus, "home is in the bonus at 5 away fouls");
        assert!(!d.away.bonus);
        sb.update(&json!({ "bonusAt": 0 }), 0).unwrap();
        assert!(!sb.display(0).home.bonus);
        // Switching the home score to manual keeps what's on air, then the buttons work.
        sb.set_mode(Field::HomeScore, Mode::Manual, 0);
        assert_eq!(sb.display(0).home.score, "33");
        sb.act(&Action::Score { team: Side::Home, delta: 3 }, 0).unwrap();
        assert_eq!(sb.display(0).home.score, "36");
        assert_eq!(sb.display(0).away.score, "59", "away still from the reader");
        sb.update(&json!({ "teams": { "home": { "name": "Hornets", "color": "#8F37A5", "logo": "evil.png" } } }), 0)
            .unwrap();
        assert_eq!(sb.display(0).home.name, "Hornets");
        assert_eq!(sb.cfg.teams.home.color, "#8f37a5");
        assert_eq!(sb.cfg.teams.home.logo, "", "logos only change through upload");
        sb.update(&json!({ "show": { "caption": true } }), 0).unwrap();
        assert!(!sb.display(0).show_caption, "no caption text: nothing to show");
        sb.update(&json!({ "caption": "HORNET STUDIOS BASKETBALL" }), 0).unwrap();
        assert!(sb.display(0).show_caption);
        sb.act(&Action::OnAir { on: true }, 0).unwrap();
        assert!(sb.display(0).visible);
    }

    #[test]
    fn period_changes_reset_fouls() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        sb.act(&Action::Fouls { team: Side::Home, delta: 4 }, 0).unwrap();
        sb.act(&Action::Period { delta: 1 }, 0).unwrap();
        let d = sb.display(0);
        assert_eq!((d.period.as_str(), d.home.fouls.as_str()), ("2nd", "0"));
        sb.update(&json!({ "resetFoulsEachPeriod": false }), 0).unwrap();
        sb.act(&Action::Fouls { team: Side::Home, delta: 2 }, 0).unwrap();
        sb.act(&Action::Period { delta: 1 }, 0).unwrap();
        assert_eq!(sb.display(0).home.fouls, "2");
        sb.act(&Action::Period { delta: -9 }, 0).unwrap();
        assert_eq!(sb.display(0).period, "1st");
    }

    #[test]
    fn swapping_teams_swaps_names_scores_and_readings() {
        let mut cfg = ScoreboardConfig::default();
        cfg.teams.home.name = "Hornets".into();
        cfg.teams.away.name = "Tigers".into();
        let mut sb = Scoreboard::new(cfg);
        read(&mut sb, Field::HomeScore, "33");
        read(&mut sb, Field::AwayScore, "59");
        sb.act(&Action::SwapTeams, 0).unwrap();
        let d = sb.display(0);
        assert_eq!(d.home.name, "Tigers");
        assert_eq!((d.home.score.as_str(), d.away.score.as_str()), ("59", "33"));
    }

    #[test]
    fn manual_clock_runs_shows_tenths_and_stops_at_zero() {
        let mut cfg = ScoreboardConfig::default();
        cfg.mode.insert(Field::Clock, Mode::Manual);
        let mut sb = Scoreboard::new(cfg);
        let set = |v: &str| Action::Clock { op: ClockOp::Set, value: Some(v.into()), seconds: None };
        sb.act(&set("0:01"), 0).unwrap();
        assert_eq!(sb.display(0).clock, "1.0");
        sb.act(&Action::Clock { op: ClockOp::Start, value: None, seconds: None }, 1000).unwrap();
        assert_eq!(sb.display(1500).clock, "0.5");
        sb.tick(2100);
        assert_eq!(sb.display(2100).clock, "0.0");
        assert!(!sb.clock_running());
        assert!(sb.act(&set("nope"), 0).is_err());
        sb.act(&set("8:00"), 0).unwrap();
        sb.act(&Action::Clock { op: ClockOp::Start, value: None, seconds: None }, 10_000).unwrap();
        sb.act(&Action::Clock { op: ClockOp::Stop, value: None, seconds: None }, 11_100).unwrap();
        assert_eq!(sb.display(20_000).clock, "7:58");
        sb.act(&Action::Clock { op: ClockOp::Adjust, value: None, seconds: Some(2) }, 20_000).unwrap();
        assert_eq!(sb.display(20_000).clock, "8:00");
        sb.act(&Action::Clock { op: ClockOp::Reset, value: None, seconds: None }, 20_000).unwrap();
        assert_eq!(sb.cfg.manual.clock, "8:00");
    }

    #[test]
    fn actions_parse_from_json() {
        let a: Action = serde_json::from_value(json!({ "type": "score", "team": "home", "delta": 2 })).unwrap();
        assert_eq!(a, Action::Score { team: Side::Home, delta: 2 });
        let a: Action = serde_json::from_value(json!({ "type": "clock", "op": "toggle" })).unwrap();
        assert_eq!(a, Action::Clock { op: ClockOp::Toggle, value: None, seconds: None });
        let a: Action = serde_json::from_value(json!({ "type": "on-air", "on": true })).unwrap();
        assert_eq!(a, Action::OnAir { on: true });
        assert!(serde_json::from_value::<Action>(json!({ "type": "bogus" })).is_err());
    }

    #[test]
    fn config_loads_leniently_and_normalizes() {
        let cfg: ScoreboardConfig = serde_json::from_value(json!({
            "teams": { "home": { "name": "  Hornets  ", "color": "red" } },
            "bonusAt": "lots",
            "layout": { "position": "left", "scale": 400 },
            "manual": { "clock": "nonsense", "period": "3" },
            "mode": { "clock": "manual" },
        }))
        .unwrap();
        let sb = Scoreboard::new(cfg);
        let c = &sb.cfg;
        assert_eq!(c.teams.home.name, "Hornets");
        assert_eq!(c.teams.home.color, HOME_COLOR);
        assert_eq!(c.teams.away.name, "AWAY", "a missing team keeps its default");
        assert_eq!(c.bonus_at, 0);
        assert_eq!(c.layout.position, Position::Bottom);
        assert_eq!(c.layout.scale, 150);
        assert_eq!(c.manual.clock, "8:00");
        assert_eq!(c.manual.period, "3rd");
        assert_eq!(c.mode[&Field::Clock], Mode::Manual);
        assert_eq!(c.mode[&Field::HomeScore], Mode::Auto);
        assert!(is_logo_name("home-0123abcd.png"));
        assert!(!is_logo_name("../evil.png"));
    }

    fn act(sb: &mut Scoreboard, a: serde_json::Value) {
        let a: Action = serde_json::from_value(a).unwrap();
        sb.act(&a, 0).unwrap();
    }

    #[test]
    fn football_downs_timeouts_and_possession() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        sb.update(&json!({ "sport": "football" }), 0).unwrap();
        assert_eq!(sb.cfg.period_length, "12:00", "a football quarter");
        assert_eq!(sb.display(0).clock, "12:00");
        act(&mut sb, json!({ "type": "first-down" }));
        act(&mut sb, json!({ "type": "ball-on", "value": "35" }));
        act(&mut sb, json!({ "type": "possession", "team": "away" }));
        let d = sb.display(0);
        assert_eq!((d.down.as_str(), d.to_go.as_str(), d.ball_on.as_str()), ("1st", "10", "35"));
        assert!(d.away.possession && !d.home.possession);
        act(&mut sb, json!({ "type": "down", "value": 3 }));
        act(&mut sb, json!({ "type": "to-go", "value": "goal" }));
        assert_eq!((sb.display(0).down.as_str(), sb.display(0).to_go.as_str()), ("3rd", "Goal"));
        assert!(sb.act(&Action::BallOn { value: "60".into() }, 0).is_err());
        assert!(sb.act(&Action::Down { value: 5 }, 0).is_err());
        act(&mut sb, json!({ "type": "down", "value": 0 }));
        assert_eq!((sb.display(0).down.as_str(), sb.display(0).to_go.as_str()), ("", ""), "no down: a kickoff");
        act(&mut sb, json!({ "type": "timeouts", "team": "home", "delta": -1 }));
        assert_eq!(sb.display(0).home.timeouts, "2");
        act(&mut sb, json!({ "type": "reset-timeouts" }));
        assert_eq!(sb.display(0).home.timeouts, "3");
        act(&mut sb, json!({ "type": "flag", "on": true }));
        assert!(sb.display(0).flag);
        act(&mut sb, json!({ "type": "swap-teams" }));
        assert!(sb.display(0).home.possession, "the ball stays with its team");
        act(&mut sb, json!({ "type": "possession" }));
        assert!(!sb.display(0).home.possession && !sb.display(0).away.possession);
        // Fouls and the bonus are basketball's.
        act(&mut sb, json!({ "type": "fouls", "team": "home", "delta": 9 }));
        assert!(!sb.display(0).away.bonus);
        let fields: Vec<&str> = sb.field_status(0).iter().map(|f| f.label).collect();
        assert!(fields.contains(&"Play clock") && fields.contains(&"Down") && !fields.contains(&"Home fouls"));
        act(&mut sb, json!({ "type": "new-game" }));
        let d = sb.display(0);
        assert_eq!((d.down.as_str(), d.home.timeouts.as_str(), d.period.as_str(), d.flag), ("", "3", "1st", false));
    }

    #[test]
    fn baseball_count_outs_bases_and_innings() {
        let mut sb = Scoreboard::new(ScoreboardConfig::default());
        sb.update(&json!({ "sport": "softball" }), 0).unwrap();
        let d = sb.display(0);
        assert_eq!((d.inning.as_str(), d.top), ("1st", true));
        assert!(d.away.possession, "the away team bats first");
        assert_eq!(d.shot_clock, "", "no shot clock in baseball");
        for _ in 0..3 {
            act(&mut sb, json!({ "type": "pitch", "result": "ball" }));
        }
        act(&mut sb, json!({ "type": "pitch", "result": "strike" }));
        act(&mut sb, json!({ "type": "pitch", "result": "foul" }));
        act(&mut sb, json!({ "type": "pitch", "result": "foul" }));
        assert_eq!((sb.display(0).balls.as_str(), sb.display(0).strikes.as_str()), ("3", "2"), "a foul never makes the third strike");
        act(&mut sb, json!({ "type": "pitch", "result": "ball" }));
        assert_eq!((sb.display(0).balls.as_str(), sb.display(0).strikes.as_str()), ("0", "0"), "ball four: a walk, a new count");
        act(&mut sb, json!({ "type": "base", "base": 1 }));
        act(&mut sb, json!({ "type": "base", "base": 3 }));
        assert_eq!(sb.display(0).bases, [true, false, true]);
        act(&mut sb, json!({ "type": "outs", "delta": 1 }));
        for _ in 0..3 {
            act(&mut sb, json!({ "type": "pitch", "result": "strike" }));
        }
        assert_eq!(sb.display(0).outs, "2", "a strikeout is an out");
        act(&mut sb, json!({ "type": "count", "balls": 2, "strikes": 1 }));
        act(&mut sb, json!({ "type": "outs", "delta": 1 }));
        let d = sb.display(0);
        assert_eq!((d.inning.as_str(), d.top, d.outs.as_str(), d.balls.as_str()), ("1st", false, "0", "0"), "three outs: the bottom of the inning");
        assert_eq!(d.bases, [false, false, false]);
        assert!(d.home.possession);
        act(&mut sb, json!({ "type": "half-inning", "delta": 1 }));
        assert_eq!((sb.display(0).inning.as_str(), sb.display(0).top), ("2nd", true));
        act(&mut sb, json!({ "type": "half-inning", "delta": -1 }));
        assert_eq!((sb.display(0).inning.as_str(), sb.display(0).top), ("1st", false));
        act(&mut sb, json!({ "type": "inning", "delta": 10 }));
        assert_eq!(sb.display(0).inning, "11th");
        let labels: Vec<&str> = sb.field_status(0).iter().map(|f| f.label).collect();
        assert_eq!(labels, ["Home runs", "Away runs", "Inning", "Balls", "Strikes", "Outs"]);
        // The reader can supply the count too.
        sb.apply_reading(Field::Balls, "2", 0);
        assert_eq!(sb.display(0).balls, "2");
    }

    #[test]
    fn old_settings_without_a_sport_are_basketball() {
        let cfg: ScoreboardConfig = serde_json::from_value(json!({ "manual": { "homeScore": 12, "down": "9th", "inning": "x" } })).unwrap();
        let sb = Scoreboard::new(cfg);
        assert_eq!(sb.cfg.sport, Sport::Basketball);
        assert_eq!(sb.cfg.manual.home_score, 12);
        assert_eq!(sb.cfg.manual.down, "", "a down that isn't 1 to 4 is dropped");
        assert_eq!(sb.cfg.manual.inning, "1st");
        assert_eq!(sb.cfg.manual.home_timeouts, 3);
    }
}
