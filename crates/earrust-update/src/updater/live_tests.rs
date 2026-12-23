//! Read-only requests to the real GitHub, without an account.
//!
//! `cargo test -p earrust-update live -- --ignored --nocapture --test-threads=1`

use std::path::Path;

use super::tests::Folder;
use super::*;
use crate::transport::{Headers, Request, Response};
use crate::url::Url;

/// Passes requests on and prints where they went.
struct Printing(WinHttp);

impl Transport for Printing {
    fn get(&self, request: &Request) -> Result<Response> {
        let host = request.url().host();
        let response = self.0.get(request)?;
        println!(
            "{host}: {}, {} bytes, redirected: {}",
            response.status,
            response.headers.get("Content-Length").unwrap_or("?"),
            response.headers.get("Location").is_some(),
        );
        Ok(response)
    }
}

fn updater(endpoint: Endpoint, current: Version, prereleases: bool, exe: &Path) -> Updater {
    let config = Config {
        endpoint,
        current,
        prereleases,
        exe: exe.to_owned(),
    };
    Updater::with_transport(config, Box::new(Printing(WinHttp::new(Proxy::System))))
}

/// A small asset with the same name in every release of a busy project.
#[test]
#[ignore = "needs the internet"]
fn live_download_through_the_real_redirect() {
    let folder = Folder::new();
    let endpoint = Endpoint::github().with_project("astral-sh/uv", "sha256.sum");
    let updater = updater(endpoint, Version::new(0, 0, 1), false, &folder.exe());
    let Check::Available(release) = updater.check().expect("answer") else {
        panic!("a release was expected");
    };
    println!("{release:?}");
    let staged = updater
        .download(&release, &Cancel::default(), &mut |progress| {
            println!("{progress:?}");
        })
        .expect("verified");
    let files = folder.files();
    let (name, contents) = &files[1];
    println!("staged {name}, {} bytes, digest verified", contents.len());
    assert_eq!(contents.len() as u64, release.size());
    drop(staged);
    assert_eq!(folder.files().len(), 1);
}

/// True before our first release (404) as well as after it.
#[test]
#[ignore = "needs the internet"]
fn live_check_of_our_own_repository() {
    let newest = Version::new(u64::MAX, 0, 0);
    let updater = updater(Endpoint::github(), newest, false, Path::new("unused.exe"));
    assert_eq!(updater.check().expect("answer"), Check::UpToDate);
}

#[test]
#[ignore = "needs the internet"]
fn live_bad_certificates_are_refused() {
    for host in ["expired", "wrong.host", "self-signed", "untrusted-root"] {
        let url = Url::parse(&format!("https://{host}.badssl.com/")).expect("url");
        let result = WinHttp::new(Proxy::System).get(&Request::new(url, Headers::default()));
        match result {
            Err(Error::Network(text)) => println!("{host}: {text}"),
            Err(error) => panic!("{host}: {error}"),
            Ok(response) => panic!("{host}: accepted with status {}", response.status),
        }
    }
}
