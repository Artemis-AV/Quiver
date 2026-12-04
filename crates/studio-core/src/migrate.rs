//! Bringing settings over from Overlay Relay (the Electron app this replaces):
//! its outputs become feeds, and the scoreboard keeps its teams, colors,
//! logos, layout and ScoreSight feed.

use crate::fields::Field;
use crate::scoreboard::{Mode, ScoreboardConfig};
use crate::settings::{Feed, Layer, LayerKind, ReaderSourceKind, Settings};
use serde_json::Value;

/// The result of an import: the new settings, and the logo files to copy from
/// the old `scoreboard/logos` folder.
pub struct Imported {
    pub settings: Settings,
    pub logos: Vec<String>,
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| match x {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn n(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())))
}

fn b(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(Value::as_bool)
}

/// Is this the old app's own scorebug page (http://127.0.0.1:18120/scorebug)?
fn is_old_scorebug(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    let rest = u.strip_prefix("http://").unwrap_or("");
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.split(':').next().unwrap_or("");
    (host == "127.0.0.1" || host == "localhost") && (path == "scorebug" || path.starts_with("scorebug?") || path.starts_with("scorebug/"))
}

fn feed_from_output(o: &Value) -> Feed {
    let mut f = Feed::default();
    if let Some(id) = s(o, "id") {
        f.id = id;
    }
    f.name = s(o, "name").unwrap_or_default();
    f.width = n(o, "width").unwrap_or(1920) as u32;
    f.height = n(o, "height").unwrap_or(1080) as u32;
    f.fps = s(o, "fps").unwrap_or_else(|| "29.97".into());
    let url = s(o, "url").unwrap_or_default();
    f.layers = vec![if is_old_scorebug(&url) {
        Layer { kind: LayerKind::Graphics, ..Layer::default() }
    } else {
        Layer { kind: LayerKind::Web, url, ..Layer::default() }
    }];
    f.ndi = b(o, "ndi").unwrap_or(true);
    f.ndi_groups = s(o, "groups").unwrap_or_default();
    f.srt = b(o, "srt").unwrap_or(false);
    f.srt_port = n(o, "srtPort").unwrap_or(9000) as u16;
    f.srt_latency = n(o, "srtLatency").unwrap_or(120) as u32;
    f.srt_passphrase = s(o, "srtPassphrase").unwrap_or_default();
    f.rtmp = b(o, "rtmp").unwrap_or(false);
    f.rtmp_key = s(o, "rtmpKey").unwrap_or_default();
    f.background = s(o, "background").unwrap_or_else(|| "#000000".into());
    f.ndi_background = b(o, "ndiBackground").unwrap_or(false);
    f.bitrate = n(o, "bitrate").unwrap_or(0) as u32;
    f.normalize();
    f
}

fn scoreboard_from(old: &Value) -> ScoreboardConfig {
    // Most of the old layout carries over as is.
    let mut keep = serde_json::Map::new();
    for key in ["teams", "show", "caption", "bonusAt", "periodLength", "layout"] {
        if let Some(v) = old.get(key) {
            keep.insert(key.into(), v.clone());
        }
    }
    let mut cfg: ScoreboardConfig = serde_json::from_value(Value::Object(keep)).unwrap_or_default();
    if let Some(m) = old.get("manual") {
        for f in Field::ALL {
            if let Some(v) = s(m, f.id()) {
                cfg.manual.set(f, &v);
            }
        }
    }
    if let Some(m) = old.get("mode") {
        for f in Field::ALL {
            let mode = if s(m, f.id()).as_deref() == Some("manual") { Mode::Manual } else { Mode::Auto };
            cfg.mode.insert(f, mode);
        }
    }
    if let Some(n) = old.pointer("/source/stableReads").and_then(Value::as_u64) {
        cfg.stable_reads = n as u32;
    }
    // Overlay Relay's scorebug went on air with its ON AIR button; start off air.
    cfg.show.bug = false;
    cfg.normalize();
    cfg
}

/// Build settings from Overlay Relay's `config.json`.
pub fn from_overlay_relay(old: &Value) -> Imported {
    let mut settings = Settings::default();
    settings.imported_from = "Overlay Relay".into();
    let mut logos = Vec::new();

    if let Some(outputs) = old.get("outputs").and_then(Value::as_array) {
        let feeds: Vec<Feed> = outputs.iter().map(feed_from_output).collect();
        if !feeds.is_empty() {
            settings.feeds = feeds;
        }
    }
    if let Some(st) = old.get("settings") {
        if let Some(p) = n(st, "rtmpPort") {
            settings.rtmp_port = p as u16;
        }
        settings.ndi_lib_path = s(st, "ndiLibPath").unwrap_or_default();
        settings.open_at_login = b(st, "openAtLogin").unwrap_or(false);
        if let Some(u) = st.get("updates") {
            settings.updates.auto = b(u, "auto").unwrap_or(true);
            if let Some(repo) = s(u, "repo") {
                settings.updates.repo = repo;
            }
        }
    }
    if let Some(sb) = old.get("scoreboard").filter(|v| v.is_object()) {
        settings.scoreboard = scoreboard_from(sb);
        for side in ["home", "away"] {
            if let Some(l) = sb.pointer(&format!("/teams/{side}/logo")).and_then(Value::as_str) {
                if crate::scoreboard::is_logo_name(l) {
                    logos.push(l.to_string());
                }
            }
        }
        if let Some(p) = n(sb, "port") {
            settings.phone.port = p as u16;
        }
        if let Some(lan) = b(sb, "lan") {
            settings.phone.enabled = lan;
        }
        if let Some(k) = s(sb, "key") {
            settings.phone.key = k;
        }
        // Keep reading the ScoreSight feed it was set up with.
        if let Some(src) = sb.get("source") {
            let enabled = b(src, "enabled").unwrap_or(true);
            if let Some(url) = s(src, "url").filter(|u| !u.trim().is_empty()) {
                settings.reader.url = url;
                settings.reader.kind = ReaderSourceKind::Feed;
                settings.reader.enabled = enabled;
            }
        }
        if let Some(map) = sb.get("map") {
            for f in Field::ALL {
                if let Some(name) = s(map, f.id()) {
                    settings.reader.feed_map.insert(f, name);
                }
            }
        }
    }
    settings.normalize();
    Imported { settings, logos }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn imports_outputs_scoreboard_and_feed() {
        let old = json!({
            "version": 1,
            "outputs": [
                { "id": "a1b2c3", "name": "Scorebug", "url": "http://127.0.0.1:18120/scorebug", "width": 1920, "height": 1080, "fps": "59.94",
                  "ndi": true, "srt": true, "srtPort": 9001, "srtLatency": 200, "background": "#00ff00", "ndiBackground": true },
                { "name": "Lower thirds", "url": "https://app.singular.live/output/xyz", "ndi": true, "rtmp": true, "rtmpKey": "lt" },
            ],
            "settings": { "rtmpPort": 1936, "updates": { "auto": false, "repo": "Artemis-AV/overlay-relay" } },
            "scoreboard": {
                "port": 18121, "lan": false, "key": "0123456789abcdef0123",
                "source": { "enabled": true, "url": "http://127.0.0.1:18099/xml", "stableReads": 3 },
                "map": { "homeScore": "Home" },
                "mode": { "homeFouls": "manual" },
                "manual": { "homeScore": "40", "clock": "6:30", "period": "2nd" },
                "teams": { "home": { "name": "Hornets", "color": "#8F37A5", "logo": "home-0123abcd.png" }, "away": { "name": "Tigers" } },
                "show": { "bug": true, "fouls": true },
                "bonusAt": 7, "periodLength": "8:00",
                "layout": { "position": "top", "scale": 120 },
            },
        });
        let Imported { settings: s, logos } = from_overlay_relay(&old);
        assert_eq!(s.imported_from, "Overlay Relay");
        assert_eq!(s.feeds.len(), 2);
        let bug = &s.feeds[0];
        assert_eq!(bug.id, "a1b2c3");
        assert_eq!(bug.layers[0].kind, LayerKind::Graphics);
        assert_eq!(bug.fps, "59.94");
        assert!(bug.srt && bug.srt_port == 9001 && bug.srt_latency == 200);
        assert_eq!(bug.background, "#00ff00");
        assert!(bug.ndi_background);
        let lt = &s.feeds[1];
        assert_eq!(lt.layers[0].kind, LayerKind::Web);
        assert_eq!(lt.layers[0].url, "https://app.singular.live/output/xyz");
        assert!(lt.rtmp && lt.rtmp_key == "lt");
        assert_eq!(s.rtmp_port, 1936);
        assert!(!s.updates.auto);
        assert_eq!(s.updates.repo, "Artemis-AV/overlay-studio");
        let sb = &s.scoreboard;
        assert_eq!(sb.teams.home.name, "Hornets");
        assert_eq!(sb.teams.home.color, "#8f37a5");
        assert_eq!(sb.teams.home.logo, "home-0123abcd.png");
        assert_eq!(sb.teams.away.name, "Tigers");
        assert_eq!(sb.manual.home_score, 40);
        assert_eq!(sb.manual.clock, "6:30");
        assert_eq!(sb.mode[&Field::HomeFouls], Mode::Manual);
        assert_eq!(sb.stable_reads, 3);
        assert_eq!(sb.bonus_at, 7);
        assert!(!sb.show.bug, "starts off air");
        assert!(sb.show.fouls);
        assert_eq!(sb.layout.scale, 120);
        assert_eq!(logos, vec!["home-0123abcd.png".to_string()]);
        assert_eq!((s.phone.port, s.phone.enabled), (18121, false));
        assert_eq!(s.phone.key, "0123456789abcdef0123");
        assert_eq!(s.reader.kind, ReaderSourceKind::Feed);
        assert!(s.reader.enabled);
        assert_eq!(s.reader.feed_map[&Field::HomeScore], "Home");
        assert_eq!(s.reader.feed_map[&Field::Clock], "Time");
    }

    #[test]
    fn an_empty_or_odd_config_gives_defaults() {
        let s = from_overlay_relay(&json!({ "outputs": "nope", "scoreboard": null })).settings;
        assert_eq!(s.feeds.len(), 1);
        assert_eq!(s.reader.kind, ReaderSourceKind::None);
        assert!(is_old_scorebug("http://localhost:18120/scorebug?key=abc"));
        assert!(!is_old_scorebug("https://example.com/scorebug"));
    }
}
