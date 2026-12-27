//! Durations in the notation of Go, such as `1h30m`.

use std::time::Duration;

/// Reads `1h30m`, `1.5s` or `100ms`. Less than zero becomes zero, because no setting makes a
/// difference between the two.
#[cfg(feature = "cli")]
pub(crate) fn parse(text: &str) -> Option<Duration> {
    let (negative, mut rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest == "0" {
        return Some(Duration::ZERO);
    }
    if rest.is_empty() {
        return None;
    }
    let is_number = |c: char| c.is_ascii_digit() || c == '.';
    let mut nanos = 0.0;
    while !rest.is_empty() {
        let (number, after) = rest.split_at(rest.find(|c| !is_number(c))?);
        let (unit, after) = after.split_at(after.find(is_number).unwrap_or(after.len()));
        let unit = match unit {
            "ns" => 1.0,
            // There are two characters that look like this.
            "us" | "\u{b5}s" | "\u{3bc}s" => 1e3,
            "ms" => 1e6,
            "s" => 1e9,
            "m" => 60e9,
            "h" => 3600e9,
            _ => return None,
        };
        nanos += number.parse::<f64>().ok()? * unit;
        rest = after;
    }
    // The longest one in Go, 292 years.
    if nanos >= i64::MAX as f64 {
        return None;
    }
    Some(if negative {
        Duration::ZERO
    } else {
        Duration::from_nanos(nanos.round() as u64)
    })
}

/// Writes `1h30m0s`, `1.5s` or `100ms`.
pub(crate) fn show(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if duration.is_zero() {
        return "0s".to_owned();
    }
    if seconds < 60 {
        return format!("{duration:?}");
    }
    let rest = Duration::new(seconds % 60, duration.subsec_nanos()).as_secs_f64();
    let minutes = seconds / 60 % 60;
    match seconds / 3600 {
        0 => format!("{minutes}m{rest}s"),
        hours => format!("{hours}h{minutes}m{rest}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_like_go() {
        let cases = [
            (0, "0s"),
            (1, "1ms"),
            (12, "12ms"),
            (1_000, "1s"),
            (1_234, "1.234s"),
            (59_999, "59.999s"),
            (60_000, "1m0s"),
            (62_500, "1m2.5s"),
            (3_600_000, "1h0m0s"),
            (5_400_001, "1h30m0.001s"),
        ];
        for (millis, expected) in cases {
            assert_eq!(show(Duration::from_millis(millis)), expected);
        }
        assert_eq!(show(Duration::from_nanos(1_500)), "1.5\u{b5}s");
    }

    #[cfg(feature = "cli")]
    #[test]
    fn reads_like_go() {
        let cases = [
            ("0", 0),
            ("30s", 30_000),
            ("5m", 300_000),
            ("1h30m", 5_400_000),
            ("+1.5s", 1_500),
            (".5s", 500),
            ("5.s", 5_000),
            ("100ms", 100),
            ("2000us", 2),
            ("2000\u{b5}s", 2),
            ("2000\u{3bc}s", 2),
            ("3000000ns", 3),
            ("1m2.5s", 62_500),
            ("-5m", 0),
            ("-0", 0),
        ];
        for (text, millis) in cases {
            assert_eq!(parse(text), Some(Duration::from_millis(millis)), "{text:?}");
        }
        for text in [
            "",
            "-",
            "5",
            "s",
            ".s",
            "5 minutes",
            "1.2.3s",
            "5d",
            " 5s",
            "5s ",
            "1h30",
            "NaNs",
            "3000000h",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }
}
