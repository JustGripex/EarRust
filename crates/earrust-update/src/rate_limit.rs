//! How long to stay away after GitHub said "too many requests".

use std::time::{Duration, SystemTime};

use crate::transport::Headers;

/// Used when the answer does not say.
const DEFAULT: Duration = Duration::from_secs(60);
/// The unauthenticated limit is counted per hour. A reset further away means
/// that this computer's clock is wrong.
const WINDOW: Duration = Duration::from_secs(60 * 60);
/// No answer can switch updates off for longer than this.
const LONGEST: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub(crate) fn retry_after(headers: &Headers, now: SystemTime) -> Duration {
    let number = |name| headers.get(name).and_then(|value| value.parse().ok());
    if let Some(seconds) = number("Retry-After") {
        return Duration::from_secs(seconds).min(LONGEST);
    }
    if number("X-RateLimit-Remaining") != Some(0) {
        return DEFAULT;
    }
    number("X-RateLimit-Reset")
        .and_then(|reset| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(reset)))
        .and_then(|reset| reset.duration_since(now).ok())
        .map_or(DEFAULT, |wait| wait.min(WINDOW))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_798_000_000;

    fn seconds(headers: &[(&str, &str)]) -> u64 {
        let mut all = Headers::default();
        for (name, value) in headers {
            all.push(*name, *value);
        }
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW);
        retry_after(&all, now).as_secs()
    }

    #[test]
    fn retry_after_wins() {
        let exhausted = [
            ("Retry-After", "30"),
            ("X-RateLimit-Remaining", "0"),
            ("X-RateLimit-Reset", "1798000521"),
        ];
        assert_eq!(seconds(&exhausted), 30);
        assert_eq!(seconds(&exhausted[1..]), 521);
    }

    #[test]
    fn a_reset_counts_only_when_nothing_remains() {
        let reset = ("X-RateLimit-Reset", "1798000521");
        assert_eq!(seconds(&[("X-RateLimit-Remaining", "12"), reset]), 60);
        assert_eq!(seconds(&[reset]), 60);
    }

    #[test]
    fn odd_answers_stay_within_bounds() {
        let exhausted = ("x-ratelimit-remaining", "0");
        for (reset, expected) in [
            ("1797999999", 60),
            ("0", 60),
            ("soon", 60),
            ("-5", 60),
            ("1899999999", 3600),
            ("18446744073709551615", 60),
        ] {
            let headers = [exhausted, ("x-ratelimit-reset", reset)];
            assert_eq!(seconds(&headers), expected, "{reset}");
        }
        assert_eq!(seconds(&[]), 60);
        assert_eq!(seconds(&[exhausted]), 60);
        assert_eq!(
            seconds(&[("Retry-After", "Wed, 23 Dec 2026 04:35:21 GMT")]),
            60
        );
        assert_eq!(
            seconds(&[("Retry-After", "18446744073709551615")]),
            7 * 24 * 60 * 60
        );
    }
}
