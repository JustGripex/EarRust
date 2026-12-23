//! What the releases API answers, reduced to what an update needs.

use semver::Version;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::digest::Digest;
use crate::endpoint::{Endpoint, Purpose};
use crate::url::Url;
use crate::version::{is_newer, parse_tag};
use crate::{Error, Result};

/// More than any version of this program will ever need.
pub(crate) const MAX_SIZE: u64 = 64 * 1024 * 1024;

/// A newer version that can be downloaded and verified.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    version: Version,
    notes_url: String,
    size: u64,
    pub(crate) url: Url,
    pub(crate) digest: Digest,
}

impl Release {
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The release's page on GitHub, safe to open in a browser.
    pub fn notes_url(&self) -> &str {
        &self.notes_url
    }

    /// Of the download, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    html_url: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    state: String,
    digest: Option<String>,
    browser_download_url: String,
}

/// Reads the answer to `releases/latest`.
pub(crate) fn from_latest(
    json: &[u8],
    endpoint: &Endpoint,
    current: &Version,
) -> Result<Option<Release>> {
    let release: ApiRelease = parse(json)?;
    let version = parse_tag(&release.tag_name)
        .ok_or_else(|| Error::BadResponse("the release tag is not a version".into()))?;
    if release.draft || release.prerelease || !version.pre.is_empty() {
        return Ok(None);
    }
    usable(release, version, endpoint, current)
}

/// Reads the answer to `releases?per_page=..`, pre-releases included. Tags
/// that are not versions, a `nightly` for example, do not hide the others.
pub(crate) fn from_list(
    json: &[u8],
    endpoint: &Endpoint,
    current: &Version,
) -> Result<Option<Release>> {
    let highest = parse::<Vec<ApiRelease>>(json)?
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| Some((parse_tag(&release.tag_name)?, release)))
        .max_by(|(a, _), (b, _)| a.cmp_precedence(b));
    match highest {
        Some((version, release)) => usable(release, version, endpoint, current),
        None => Ok(None),
    }
}

fn parse<T: DeserializeOwned>(json: &[u8]) -> Result<T> {
    serde_json::from_slice(json).map_err(|error| Error::BadResponse(error.to_string()))
}

fn usable(
    release: ApiRelease,
    version: Version,
    endpoint: &Endpoint,
    current: &Version,
) -> Result<Option<Release>> {
    if !is_newer(&version, current) {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == endpoint.asset() && asset.state == "uploaded");
    let Some(asset) = asset else {
        // Published a moment ago, and the build is still uploading.
        return Ok(None);
    };
    if asset.size == 0 {
        return Err(Error::BadResponse("the download is empty".into()));
    }
    if asset.size > MAX_SIZE {
        return Err(Error::TooLarge);
    }
    let digest = asset.digest.as_deref().and_then(Digest::parse);
    Ok(Some(Release {
        version,
        notes_url: endpoint.notes_url(release.html_url.as_deref()),
        size: asset.size,
        url: endpoint.trusted(Purpose::Download, &asset.browser_download_url)?,
        digest: digest.ok_or(Error::NoDigest)?,
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const TERMINAL: &[u8] = include_bytes!("../tests/fixtures/microsoft_terminal_latest.json");
    const BAT: &[u8] = include_bytes!("../tests/fixtures/sharkdp_bat_latest.json");
    const MDBOOK: &[u8] = include_bytes!("../tests/fixtures/rust-lang_mdbook_list.json");
    const BAT_ASSET: &str = "bat-v0.27.0-x86_64-pc-windows-msvc.zip";
    const HEX: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn version(text: &str) -> Version {
        Version::parse(text).expect(text)
    }

    fn latest(json: &Value, current: &str) -> Result<Option<Release>> {
        let json = json.to_string();
        from_latest(json.as_bytes(), &Endpoint::github(), &version(current))
    }

    /// The newest of `tags` for somebody who runs 1.0.0.
    fn list(releases: Value) -> Result<Option<String>> {
        let json = releases.to_string();
        from_list(json.as_bytes(), &Endpoint::github(), &version("1.0.0"))
            .map(|release| release.map(|release| release.version().to_string()))
    }

    /// Our own release in the shape GitHub gives it.
    fn ours(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/JustGripex/EarRust/releases/tag/{tag}"),
            "draft": false,
            "prerelease": false,
            "assets": [
                { "name": "earrust.exe.sha256", "size": 78, "state": "uploaded", "digest": null,
                  "browser_download_url": "https://github.com/x" },
                { "name": "earrust.exe", "size": 9_000_000, "state": "uploaded",
                  "digest": format!("sha256:{HEX}"), "browser_download_url":
                  format!("https://github.com/JustGripex/EarRust/releases/download/{tag}/earrust.exe") }
            ]
        })
    }

    fn with(mut release: Value, pointer: &str, value: Value) -> Value {
        *release.pointer_mut(pointer).expect(pointer) = value;
        release
    }

    #[test]
    fn a_real_answer() {
        let bat = |current, asset| {
            let endpoint = Endpoint::github().with_project("sharkdp/bat", asset);
            from_latest(BAT, &endpoint, &version(current)).expect("real answer")
        };
        let release = bat("0.26.1", BAT_ASSET).expect("newer");
        assert_eq!(*release.version(), version("0.27.0"));
        assert_eq!(release.size(), 4_014_447);
        assert_eq!(
            release.notes_url(),
            "https://github.com/sharkdp/bat/releases/tag/v0.27.0"
        );
        assert_eq!(
            release.digest.to_string(),
            "sha256:3c0b0a9765bd4679de82a1f2772c522025eea5a1de5f7b97c6fa119c25721b1b"
        );
        assert_eq!(
            release.url.to_string(),
            format!("https://github.com/sharkdp/bat/releases/download/v0.27.0/{BAT_ASSET}")
        );
        assert_eq!(bat("0.27.0", BAT_ASSET), None);
        assert_eq!(bat("0.28.0", BAT_ASSET), None);
        assert_eq!(bat("0.26.1", "earrust.exe"), None);
    }

    #[test]
    fn a_real_answer_with_a_tag_that_is_not_a_version() {
        let result = from_latest(TERMINAL, &Endpoint::github(), &version("1.0.0"));
        assert!(matches!(result, Err(Error::BadResponse(_))));
    }

    #[test]
    fn a_real_list() {
        let endpoint = Endpoint::github().with_project(
            "rust-lang/mdBook",
            "mdbook-v0.5.4-x86_64-pc-windows-msvc.zip",
        );
        let newest = |current| from_list(MDBOOK, &endpoint, &version(current)).expect("real list");
        let release = newest("0.5.3").expect("newer");
        assert_eq!(*release.version(), version("0.5.4"));
        assert_eq!(newest("0.5.4"), None);
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        let offered = |tag, current| latest(&ours(tag), current).expect("valid").is_some();
        assert!(offered("v1.2.3", "1.2.2"));
        assert!(offered("1.2.3", "1.2.3-rc.1"));
        assert!(!offered("v1.2.3", "1.2.3"));
        assert!(!offered("v1.2.3+2", "1.2.3+1"));
        assert!(!offered("v1.2.3", "1.3.0"));
    }

    #[test]
    fn drafts_and_prereleases_are_not_offered() {
        for release in [
            ours("v2.0.0-rc.1"),
            with(ours("v2.0.0"), "/draft", json!(true)),
            with(ours("v2.0.0"), "/prerelease", json!(true)),
        ] {
            assert_eq!(latest(&release, "1.0.0").expect("valid"), None);
        }
    }

    #[test]
    fn whoever_opts_in_gets_the_highest_version() {
        let prerelease = |tag| with(ours(tag), "/prerelease", json!(true));
        let newest = |releases| list(releases).expect("valid");
        assert_eq!(
            newest(json!([
                ours("v1.1.0"),
                prerelease("v2.0.0-rc.2"),
                ours("nightly"),
                prerelease("v2.0.0-rc.10"),
                with(ours("v3.0.0"), "/draft", json!(true)),
                ours("v1.9.0"),
            ])),
            Some("2.0.0-rc.10".into())
        );
        assert_eq!(
            newest(json!([prerelease("v2.0.0-rc.1"), ours("v2.0.0")])),
            Some("2.0.0".into())
        );
        assert_eq!(newest(json!([])), None);
        assert_eq!(newest(json!([ours("nightly")])), None);
        assert_eq!(newest(json!([ours("v0.9.0")])), None);
        assert!(matches!(list(ours("v2.0.0")), Err(Error::BadResponse(_))));
    }

    #[test]
    fn a_release_that_is_still_uploading_has_to_wait() {
        for release in [
            with(ours("v2.0.0"), "/assets", json!([])),
            with(ours("v2.0.0"), "/assets/1/state", json!("starter")),
            with(ours("v2.0.0"), "/assets/1/name", json!("EarRust.exe")),
        ] {
            assert_eq!(latest(&release, "1.0.0").expect("valid"), None);
        }
    }

    #[test]
    fn without_a_digest_there_is_no_update() {
        for digest in [
            json!(null),
            json!(""),
            json!(HEX),
            json!(format!("sha512:{HEX}{HEX}")),
        ] {
            let release = with(ours("v2.0.0"), "/assets/1/digest", digest);
            assert!(matches!(latest(&release, "1.0.0"), Err(Error::NoDigest)));
            // Nobody has to hear about it who does not need the update.
            assert!(matches!(latest(&release, "2.0.0"), Ok(None)));
        }
        let mut release = ours("v2.0.0");
        let asset = release["assets"][1].as_object_mut().expect("asset");
        asset.remove("digest");
        assert!(matches!(latest(&release, "1.0.0"), Err(Error::NoDigest)));
    }

    #[test]
    fn a_foreign_download_address_is_refused() {
        for url in [
            "https://evil.example/earrust.exe",
            "https://github.com.evil.example/earrust.exe",
            "http://github.com/earrust.exe",
            "",
        ] {
            let release = with(ours("v2.0.0"), "/assets/1/browser_download_url", json!(url));
            assert!(matches!(
                latest(&release, "1.0.0"),
                Err(Error::UntrustedUrl(_))
            ));
        }
    }

    #[test]
    fn a_foreign_notes_page_is_replaced() {
        for page in [json!(null), json!("https://evil.example/")] {
            let release = latest(&with(ours("v2.0.0"), "/html_url", page), "1.0.0")
                .expect("valid")
                .expect("newer");
            assert_eq!(
                release.notes_url(),
                "https://github.com/JustGripex/EarRust/releases/latest"
            );
        }
    }

    #[test]
    fn sizes_have_limits() {
        let sized = |size: Value| latest(&with(ours("v2.0.0"), "/assets/1/size", size), "1.0.0");
        assert!(sized(json!(MAX_SIZE)).is_ok());
        assert!(matches!(sized(json!(MAX_SIZE + 1)), Err(Error::TooLarge)));
        assert!(matches!(sized(json!(u64::MAX)), Err(Error::TooLarge)));
        for size in [json!(0), json!(-1), json!(1.5), json!("9"), json!(null)] {
            assert!(matches!(sized(size), Err(Error::BadResponse(_))));
        }
    }

    #[test]
    fn garbage_is_an_error() {
        let valid = ours("v2.0.0").to_string();
        let wrong_types = [
            with(ours("v2.0.0"), "/tag_name", json!(2)),
            with(ours("v2.0.0"), "/tag_name", json!(null)),
            with(ours("v2.0.0"), "/draft", json!("no")),
            with(ours("v2.0.0"), "/assets", json!({})),
            with(ours("v2.0.0"), "/assets/1/digest", json!(7)),
            json!([ours("v2.0.0")]),
            json!({ "message": "Not Found" }),
            json!(null),
        ]
        .map(|value| value.to_string());
        let texts = ["", "<html>", "\u{feff}{}", &valid[..valid.len() / 2]];
        for text in texts
            .into_iter()
            .chain(wrong_types.iter().map(String::as_str))
        {
            let result = from_latest(text.as_bytes(), &Endpoint::github(), &version("1.0.0"));
            assert!(matches!(result, Err(Error::BadResponse(_))), "{text}");
        }
        let deep = "[".repeat(1_000_000);
        let result = from_latest(deep.as_bytes(), &Endpoint::github(), &version("1.0.0"));
        assert!(matches!(result, Err(Error::BadResponse(_))));
    }
}
