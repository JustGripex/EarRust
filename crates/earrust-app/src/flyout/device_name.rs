//! Splits Windows' device names, "Speakers (Realtek Audio)", into the part
//! people recognize and the adapter it belongs to.

/// Returns the endpoint name and the adapter; the latter may be empty.
pub fn split(name: &str) -> (&str, &str) {
    let name = name.trim();
    let Some(inner) = name.strip_suffix(')') else {
        return (name, "");
    };
    // The adapter itself may contain parentheses, e.g. "Speakers (Foo(R) Bar)".
    match inner.find(" (") {
        Some(at) if at > 0 => (inner[..at].trim_end(), inner[at + 2..].trim()),
        _ => (name, ""),
    }
}

/// The endpoint name, or the full one if `others` contains a namesake.
pub fn unambiguous<'a>(name: &'a str, mut others: impl Iterator<Item = &'a str>) -> &'a str {
    let short = split(name).0;
    if others.any(|other| other != name && split(other).0 == short) {
        name
    } else {
        short
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_endpoint_and_adapter() {
        assert_eq!(
            split("SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)"),
            (
                "SteelSeries Sonar - Gaming",
                "SteelSeries Sonar Virtual Audio Device"
            )
        );
        assert_eq!(
            split("Speakers (Realtek(R) Audio)"),
            ("Speakers", "Realtek(R) Audio")
        );
        assert_eq!(split("Headphones"), ("Headphones", ""));
        assert_eq!(split("(odd)"), ("(odd)", ""));
        assert_eq!(split(""), ("", ""));
    }

    #[test]
    fn namesakes_keep_their_adapter() {
        let names = ["Speakers (A)", "Speakers (B)", "Headphones (B)"];
        assert_eq!(unambiguous(names[0], names.into_iter()), "Speakers (A)");
        assert_eq!(unambiguous(names[2], names.into_iter()), "Headphones");
    }
}
