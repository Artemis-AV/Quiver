//! Game clock text <-> milliseconds. Over a minute the clock shows minutes and
//! seconds ("7:59"); under a minute, seconds and tenths ("59.9").

pub fn clock_to_ms(text: &str) -> u64 {
    let t = text.trim();
    if let Some((m, s)) = t.split_once(':') {
        if let (Ok(m), Ok(s)) = (m.parse::<u64>(), s.parse::<u64>()) {
            if m <= 99 && s < 60 && t.len() <= 5 {
                return (m * 60 + s) * 1000;
            }
        }
        return 0;
    }
    if let Some((s, d)) = t.split_once('.') {
        if let (Ok(s), Ok(d)) = (s.parse::<u64>(), d.parse::<u64>()) {
            if d < 10 && s < 100 {
                return s * 1000 + d * 100;
            }
        }
    }
    0
}

pub fn ms_to_clock(ms: u64) -> String {
    if ms >= 60_000 {
        let s = ms / 1000;
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        let tenths = ms / 100;
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

/// The periods the +/- buttons step through.
pub const PERIODS: [&str; 8] = ["1st", "2nd", "3rd", "4th", "OT", "2OT", "3OT", "4OT"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_milliseconds() {
        assert_eq!(ms_to_clock(480_000), "8:00");
        assert_eq!(ms_to_clock(479_999), "7:59");
        assert_eq!(ms_to_clock(60_000), "1:00");
        assert_eq!(ms_to_clock(59_999), "59.9");
        assert_eq!(ms_to_clock(0), "0.0");
        assert_eq!(clock_to_ms("7:30"), 450_000);
        assert_eq!(clock_to_ms("9.5"), 9_500);
        assert_eq!(clock_to_ms("12:00"), 720_000);
        assert_eq!(clock_to_ms("nope"), 0);
    }
}
