//! Print the state the app's window gets, from a real engine (for checking
//! the window's layout without a Mac).

use std::sync::Arc;
use studio_core::{Action, Side};
use studio_engine::soft::SoftPlatform;
use studio_engine::{Paths, Studio};

fn main() {
    let dir = std::env::temp_dir().join(format!("dump-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = serde_json::json!({
        "feeds": [
            { "name": "Scorebug", "ndi": true, "layers": [{ "kind": "scorebug" }] },
            { "name": "Lower thirds", "ndi": false, "srt": true, "srtPort": 19000, "display": false,
              "layers": [{ "kind": "web", "url": "https://app.overlays.uno/output/abc" }, { "kind": "scorebug", "visible": false }], "background": "#00b140" }
        ],
        "phone": { "enabled": true, "port": 18555 },
        "reader": { "enabled": true, "kind": "camera", "boxes": [
            { "field": "homeScore", "x": 0.1, "y": 0.5, "w": 0.15, "h": 0.2, "style": "segments" },
            { "field": "clock", "x": 0.4, "y": 0.1, "w": 0.2, "h": 0.2, "style": "segments", "slant": 6 }
        ] }
    });
    std::fs::write(dir.join("settings.json"), settings.to_string()).unwrap();
    let s = Studio::start(Arc::new(SoftPlatform), Paths::at(&dir), "2.0.0");
    s.update_scoreboard(&serde_json::json!({ "teams": { "home": { "name": "Eagles", "color": "#1d4ed8" }, "away": { "name": "Hawks", "color": "#b91c1c" } }, "caption": "Regional final" })).unwrap();
    s.act(&Action::Score { team: Side::Home, delta: 42 }).unwrap();
    s.act(&Action::Score { team: Side::Away, delta: 39 }).unwrap();
    s.act(&Action::Fouls { team: Side::Away, delta: 5 }).unwrap();
    s.act(&Action::OnAir { on: true }).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let mut v = s.state();
    v["settings"] = serde_json::to_value(s.settings()).unwrap();
    v["phoneLink"] = serde_json::json!(s.phone_link());
    v["notices"] = serde_json::json!(["Your outputs, scoreboard and settings came across from Overlay Relay."]);
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
    s.shutdown();
}
