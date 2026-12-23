//! The only addresses the updater understands: `http(s)://host[:port]/target`.
//!
//! The transport connects with exactly the parts found here. There is no
//! second parser that could see a different host in the same text.

use std::fmt;

const MAX_LENGTH: usize = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    https: bool,
    host: String,
    /// Only what was written out; see [`Url::port`].
    port: Option<u16>,
    target: String,
}

impl Url {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        // Visible ASCII only. A fragment never belongs in a request, and a
        // backslash is a path separator to some parsers but not to others.
        let clean = |byte: u8| byte.is_ascii_graphic() && byte != b'\\' && byte != b'#';
        if text.len() > MAX_LENGTH || !text.bytes().all(clean) {
            return None;
        }
        let (https, rest) = match text.strip_prefix("https://") {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix("http://")?),
        };
        let (authority, target) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(parse_port(port)?)),
            None => (authority, None),
        };
        // Leaves no room for a user name or an IPv6 address.
        let in_host = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-';
        if host.is_empty() || !host.bytes().all(in_host) {
            return None;
        }
        Some(Self {
            https,
            host: host.to_ascii_lowercase(),
            port,
            target: if target.starts_with('/') {
                target.to_owned()
            } else {
                format!("/{target}")
            },
        })
    }

    /// Where a `Location` header sent by this address leads. Targets relative
    /// to the current path are not supported.
    pub(crate) fn join(&self, location: &str) -> Option<Self> {
        if location.starts_with("//") {
            Self::parse(&format!("{}:{location}", self.scheme()))
        } else if location.starts_with('/') {
            Self::parse(&format!("{}{location}", self.origin()))
        } else {
            Self::parse(location)
        }
    }

    pub fn is_https(&self) -> bool {
        self.https
    }

    /// Always in lower case.
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port.unwrap_or(if self.https { 443 } else { 80 })
    }

    pub(crate) fn explicit_port(&self) -> Option<u16> {
        self.port
    }

    /// Path and query, starting with a slash.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Everything before the path; safe to show, unlike a signed query.
    pub(crate) fn origin(&self) -> String {
        let scheme = self.scheme();
        match self.port {
            Some(port) => format!("{scheme}://{}:{port}", self.host),
            None => format!("{scheme}://{}", self.host),
        }
    }

    fn scheme(&self) -> &'static str {
        if self.https { "https" } else { "http" }
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.origin(), self.target)
    }
}

fn parse_port(text: &str) -> Option<u16> {
    // `u16::from_str` alone would take a leading plus sign.
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|port| *port != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect(text)
    }

    #[test]
    fn splits_an_address_into_what_is_connected_to() {
        let plain = url("https://GitHub.com/a/b?c=d/e?f&sig=%2B");
        assert!(plain.is_https());
        assert_eq!(plain.host(), "github.com");
        assert_eq!((plain.port(), plain.explicit_port()), (443, None));
        assert_eq!(plain.target(), "/a/b?c=d/e?f&sig=%2B");

        let local = url("http://127.0.0.1:8080");
        assert!(!local.is_https());
        assert_eq!((local.port(), local.explicit_port()), (8080, Some(8080)));
        assert_eq!(local.target(), "/");
        assert_eq!(local.to_string(), "http://127.0.0.1:8080/");

        assert_eq!(url("https://github.com?q=/x").target(), "/?q=/x");
        assert_eq!(url("http://github.com/").port(), 80);
    }

    #[test]
    fn refuses_everything_ambiguous() {
        for text in [
            "",
            "github.com",
            "//github.com/",
            "https:/github.com/",
            "https:///path",
            "https://",
            "https://:443/",
            "ftp://github.com/",
            "file:///C:/x",
            " https://github.com/",
            "https://github.com@evil.example/",
            "https://user:pass@github.com/",
            "https://evil.example\\@github.com/",
            "https://github.com\\evil.example/",
            "https://github.com/a b",
            "https://github.com/a\tb",
            "https://github.com/a\r\nHost: evil.example",
            "https://github.com/\0",
            "https://github.com/#fragment",
            "https://github.com#@evil.example/",
            "https://gıthub.com/",
            "https://github.com/ü",
            "https://git%68ub.com/",
            "https://[::1]/",
            "https://github.com:/",
            "https://github.com:0/",
            "https://github.com:+443/",
            "https://github.com:65536/",
            "https://github.com:443:443/",
        ] {
            assert_eq!(Url::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn refuses_overlong_addresses() {
        let longest = format!("https://github.com/{:a<1$}", "", MAX_LENGTH - 19);
        assert_eq!(longest.len(), MAX_LENGTH);
        assert!(Url::parse(&longest).is_some());
        assert_eq!(Url::parse(&(longest + "a")), None);
    }

    #[test]
    fn follows_locations() {
        let base = url("http://127.0.0.1:8080/a/b?c");
        for (location, expected) in [
            ("/x?y=1", Some("http://127.0.0.1:8080/x?y=1")),
            ("//evil.example/x", Some("http://evil.example/x")),
            ("https://github.com/x", Some("https://github.com/x")),
            ("x", None),
            ("?y", None),
            ("", None),
            ("/\\evil.example", None),
            ("javascript:alert(1)", None),
        ] {
            let joined = base.join(location).map(|url| url.to_string());
            assert_eq!(joined.as_deref(), expected, "{location}");
        }
    }
}
