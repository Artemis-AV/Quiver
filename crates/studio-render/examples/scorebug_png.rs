//! Render the scorebug in a few states to PNG files, to look at.
//! cargo run -p studio-render --example scorebug_png -- /tmp/out [logo-dir]
use studio_core::scoreboard::{Action, ScoreboardConfig, Side};
use studio_core::Scoreboard;
use studio_render::Scorebug;
use tiny_skia::Pixmap;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "/tmp/scorebug".into()));
    let logos = args.next().map(std::path::PathBuf::from);
    std::fs::create_dir_all(&out).unwrap();
    let mut cfg = ScoreboardConfig::default();
    cfg.teams.home.name = "Hornets".into();
    cfg.teams.away.name = "Mountaineers".into();
    if logos.is_some() {
        cfg.teams.home.logo = "home-0123abcd.png".into();
    }
    cfg.manual.home_score = 33;
    cfg.manual.away_score = 59;
    cfg.manual.clock = "5:58".into();
    cfg.manual.period = "3rd".into();
    cfg.manual.shot_clock = "14".into();
    cfg.manual.away_fouls = 5;
    cfg.show.bug = true;
    cfg.caption = "Hornet Studios Basketball Coverage".into();
    let mut sb = Scoreboard::new(cfg);
    let mut bug = Scorebug::new(logos);
    let shot = |bug: &mut Scorebug, name: &str, t: f64, w: u32, h: u32| {
        let mut f = Pixmap::new(w, h).unwrap();
        bug.draw(&mut f.as_mut(), t);
        f.save_png(out.join(format!("{name}.png"))).unwrap();
    };
    bug.set(&sb.display(0), 0.0);
    shot(&mut bug, "1-wipe-in-0.15s", 0.15, 1920, 1080);
    shot(&mut bug, "2-on-air", 2.0, 1920, 1080);
    sb.update(&serde_json::json!({ "show": { "caption": true, "fouls": true } }), 0).unwrap();
    bug.set(&sb.display(0), 3.0);
    shot(&mut bug, "3-caption-and-fouls-mid", 3.3, 1920, 1080);
    shot(&mut bug, "4-caption-and-fouls", 5.0, 1920, 1080);
    sb.act(&Action::Score { team: Side::Home, delta: 3 }, 0).unwrap();
    bug.set(&sb.display(0), 6.0);
    shot(&mut bug, "5-score-flash", 6.25, 1920, 1080);
    shot(&mut bug, "6-720p", 8.0, 1280, 720);
    eprintln!("wrote {}", out.display());
}
