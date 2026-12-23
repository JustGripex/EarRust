//! Where releases come from, and which hosts may take part.

use crate::url::Url;
use crate::{Error, Result};

/// The one place that says which repository updates come from.
pub const REPOSITORY: &str = "JustGripex/EarRust";
/// The release asset that is the program itself.
pub const ASSET_NAME: &str = "earrust.exe";

const API_HOST: &str = "api.github.com";
const WEB_HOST: &str = "github.com";
/// Release downloads start on the web host and are redirected to one of the
/// asset hosts. Compared exactly: a wildcard would include other people's pages.
const DOWNLOAD_HOSTS: [&str; 3] = [
    WEB_HOST,
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];
const LOOPBACK: &str = "127.0.0.1";

/// What a connection is for; the two have different hosts and headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Api,
    Download,
}

/// The server that is asked for releases.
#[derive(Clone, Debug)]
pub struct Endpoint {
    server: Server,
    repository: &'static str,
    asset: &'static str,
}

#[derive(Clone, Copy, Debug)]
enum Server {
    GitHub,
    Local { port: u16 },
}

impl Endpoint {
    /// GitHub over HTTPS, limited to the hosts that serve releases.
    pub fn github() -> Self {
        Self::on(Server::GitHub)
    }

    /// A test server on this computer: `http://127.0.0.1:<port>`, nothing else.
    pub fn local(url: &str) -> Result<Self> {
        Url::parse(url)
            .filter(|url| is_loopback(url) && url.target() == "/")
            .and_then(|url| url.explicit_port())
            .map(|port| Self::on(Server::Local { port }))
            .ok_or_else(|| Error::UntrustedUrl("a test server that is not local".into()))
    }

    fn on(server: Server) -> Self {
        Self {
            server,
            repository: REPOSITORY,
            asset: ASSET_NAME,
        }
    }

    /// The same server with somebody else's project.
    #[cfg(test)]
    pub(crate) fn with_project(self, repository: &'static str, asset: &'static str) -> Self {
        Self {
            repository,
            asset,
            ..self
        }
    }

    /// The page a user can download the program from by hand.
    pub fn release_page(&self) -> String {
        format!("https://{WEB_HOST}/{}/releases/latest", self.repository)
    }

    pub(crate) fn asset(&self) -> &str {
        self.asset
    }

    pub(crate) fn is_local(&self) -> bool {
        matches!(self.server, Server::Local { .. })
    }

    /// The newest release, or with `prereleases` a list of recent ones.
    pub(crate) fn releases_url(&self, prereleases: bool) -> Result<Url> {
        let origin = match self.server {
            Server::GitHub => format!("https://{API_HOST}"),
            Server::Local { port } => format!("http://{LOOPBACK}:{port}"),
        };
        let what = if prereleases {
            "releases?per_page=30"
        } else {
            "releases/latest"
        };
        self.trusted(
            Purpose::Api,
            &format!("{origin}/repos/{}/{what}", self.repository),
        )
    }

    /// Parses an address and makes sure that it may be connected to.
    pub(crate) fn trusted(&self, purpose: Purpose, text: &str) -> Result<Url> {
        let url = Url::parse(text).ok_or_else(malformed)?;
        self.check(purpose, &url)?;
        Ok(url)
    }

    pub(crate) fn check(&self, purpose: Purpose, url: &Url) -> Result<()> {
        let allowed = match (self.server, purpose) {
            (Server::GitHub, Purpose::Api) => is_plain_https(url) && url.host() == API_HOST,
            (Server::GitHub, Purpose::Download) => {
                is_plain_https(url) && DOWNLOAD_HOSTS.contains(&url.host())
            }
            (Server::Local { .. }, _) => is_loopback(url),
        };
        if allowed {
            Ok(())
        } else {
            Err(Error::UntrustedUrl(url.origin()))
        }
    }

    /// `text` if it is a page on GitHub, otherwise the regular release page.
    pub(crate) fn notes_url(&self, text: Option<&str>) -> String {
        text.and_then(Url::parse)
            .filter(|url| is_plain_https(url) && url.host() == WEB_HOST)
            .map_or_else(|| self.release_page(), |url| url.to_string())
    }
}

pub(crate) fn malformed() -> Error {
    Error::UntrustedUrl("a malformed address".into())
}

fn is_plain_https(url: &Url) -> bool {
    url.is_https() && url.explicit_port().is_none()
}

fn is_loopback(url: &Url) -> bool {
    !url.is_https() && url.explicit_port().is_some() && url.host() == LOOPBACK
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAKES: [&str; 16] = [
        "http://github.com/a",
        "http://api.github.com/a",
        "https://github.com:443/a",
        "https://api.github.com:443/a",
        "https://github.com./a",
        "https://github.com.evil.example/a",
        "https://evilgithub.com/a",
        "https://api.github.com.evil.example/a",
        "https://github.com@evil.example/a",
        "https://evil.example/github.com",
        "https://evil.example?github.com",
        "https://raw.githubusercontent.com/a",
        "https://evil.objects.githubusercontent.com/a",
        "https://github.io/a",
        "https://140.82.121.3/a",
        "http://127.0.0.1:80/a",
    ];

    #[test]
    fn github_means_exactly_its_own_hosts() {
        let github = Endpoint::github();
        let allowed = |purpose, text: &str| github.trusted(purpose, text).is_ok();
        for host in DOWNLOAD_HOSTS {
            assert!(allowed(Purpose::Download, &format!("https://{host}/a?b")));
            assert!(!allowed(Purpose::Api, &format!("https://{host}/a?b")));
        }
        assert!(allowed(Purpose::Download, "https://GITHUB.COM/a"));
        assert!(allowed(Purpose::Api, "https://api.github.com/a"));
        assert!(!allowed(Purpose::Download, "https://api.github.com/a"));
        for text in FAKES {
            for purpose in [Purpose::Api, Purpose::Download] {
                assert!(
                    matches!(github.trusted(purpose, text), Err(Error::UntrustedUrl(_))),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn local_means_exactly_the_loopback_address() {
        let local = Endpoint::local("http://127.0.0.1:8080").expect("local");
        assert!(local.is_local());
        assert!(Endpoint::local("http://127.0.0.1:8080/").is_ok());
        for text in [
            "",
            "http://127.0.0.1",
            "https://127.0.0.1:8080",
            "http://127.0.0.1:8080/path",
            "http://127.0.0.1:8080@evil.example",
            "http://127.0.0.1.evil.example:8080",
            "http://127.1:8080",
            "http://localhost:8080",
            "http://[::1]:8080",
            "http://192.168.0.1:8080",
            "https://github.com",
        ] {
            assert!(
                matches!(Endpoint::local(text), Err(Error::UntrustedUrl(_))),
                "{text}"
            );
        }
        assert!(
            local
                .trusted(Purpose::Download, "http://127.0.0.1:8080/a")
                .is_ok()
        );
        for text in ["https://github.com/a", "http://localhost:8080/a"] {
            assert!(local.trusted(Purpose::Download, text).is_err(), "{text}");
        }
    }

    #[test]
    fn asks_for_releases_in_the_right_place() {
        let github = Endpoint::github();
        let url = |endpoint: &Endpoint, prereleases| {
            endpoint
                .releases_url(prereleases)
                .expect("trusted")
                .to_string()
        };
        assert_eq!(
            url(&github, false),
            "https://api.github.com/repos/JustGripex/EarRust/releases/latest"
        );
        assert_eq!(
            url(&github, true),
            "https://api.github.com/repos/JustGripex/EarRust/releases?per_page=30"
        );
        let local = Endpoint::local("http://127.0.0.1:8080").expect("local");
        assert_eq!(
            url(&local, false),
            "http://127.0.0.1:8080/repos/JustGripex/EarRust/releases/latest"
        );
    }

    #[test]
    fn only_github_pages_are_opened_in_the_browser() {
        let github = Endpoint::github();
        let page = "https://github.com/JustGripex/EarRust/releases/tag/v1.2.3";
        assert_eq!(github.notes_url(Some(page)), page);
        let fallback = "https://github.com/JustGripex/EarRust/releases/latest";
        assert_eq!(github.release_page(), fallback);
        for text in [
            None,
            Some(""),
            Some("javascript:alert(1)"),
            Some("https://api.github.com/a"),
        ] {
            assert_eq!(github.notes_url(text), fallback);
        }
        for text in FAKES {
            assert_eq!(github.notes_url(Some(text)), fallback, "{text}");
        }
    }
}
