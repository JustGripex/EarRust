//! A release server in memory, and a program in a folder of its own.

mod program;
#[path = "../../../earrust-update/tests/support/sha256.rs"]
mod sha256;

use std::fs;
use std::io::{self, Cursor, Read};
use std::path::PathBuf;
use std::sync::LazyLock;

use earrust_update::{
    Check, Config, Endpoint, Error, Headers, Release, Request, Response, Result, Transport,
    Updater, Version,
};

/// What the server hands out, whatever it announces.
pub const PROGRAM_VERSION: &str = "0.2.0";
pub static PROGRAM: LazyLock<Vec<u8>> = LazyLock::new(|| program::with_version(PROGRAM_VERSION));

/// Announces one release and hands out whatever `body` makes for it.
pub struct Server<F> {
    pub version: &'static str,
    pub body: F,
}

impl<F: Fn() -> Box<dyn Read> + Send + Sync> Transport for Server<F> {
    fn get(&self, request: &Request) -> Result<Response> {
        let body = if request.url().target().starts_with("/repos/") {
            Box::new(Cursor::new(describe(self.version)))
        } else {
            (self.body)()
        };
        Ok(Response {
            status: 200,
            headers: Headers::default(),
            body,
        })
    }
}

fn describe(version: &str) -> String {
    format!(
        r#"{{
            "tag_name": "v{version}",
            "html_url": "https://github.com/JustGripex/EarRust/releases/tag/v{version}",
            "draft": false,
            "prerelease": false,
            "assets": [{{
                "name": "earrust.exe",
                "size": {size},
                "state": "uploaded",
                "digest": "sha256:{digest}",
                "browser_download_url": "http://127.0.0.1:8080/download/earrust.exe"
            }}]
        }}"#,
        size = PROGRAM.len(),
        digest = sha256::hex_digest(&PROGRAM),
    )
}

pub fn whole_program() -> Box<dyn Read> {
    Box::new(PROGRAM.as_slice())
}

/// For version 0.1.0 at `exe`.
pub fn updater(exe: PathBuf, transport: impl Transport + 'static) -> Updater {
    let config = Config {
        endpoint: Endpoint::local("http://127.0.0.1:8080").expect("local"),
        current: Version::new(0, 1, 0),
        prereleases: false,
        exe,
    };
    Updater::with_transport(config, Box::new(transport))
}

pub fn release(version: &'static str) -> Release {
    let server = Server {
        version,
        body: whole_program,
    };
    match updater(PathBuf::new(), server).check() {
        Ok(Check::Available(release)) => release,
        other => panic!("{version}: {other:?}"),
    }
}

/// One of each kind.
pub fn all_errors() -> Vec<Error> {
    let io = || io::Error::other("test");
    vec![
        Error::Network("test".into()),
        Error::RateLimited {
            retry_after: std::time::Duration::from_secs(1),
        },
        Error::BadResponse("test".into()),
        Error::UntrustedUrl("test".into()),
        Error::TooLarge,
        Error::NoDigest,
        Error::DigestMismatch,
        Error::WrongVersion,
        Error::Cancelled,
        Error::NotWritable,
        Error::Busy,
        Error::Io(io()),
        Error::StartFailed(io()),
        Error::RollbackFailed {
            backup: PathBuf::from("test"),
        },
        Error::Superseded,
    ]
}

/// An installed program that is only a few bytes of text.
pub struct Installation(PathBuf);

impl Installation {
    pub const CONTENTS: &str = "the old version";

    pub fn new(name: &str) -> Self {
        let folder = format!("earrust-updates-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        fs::create_dir_all(&folder).expect("temp folder");
        let installation = Self(folder);
        fs::write(installation.exe(), Self::CONTENTS).expect("writable");
        installation
    }

    pub fn exe(&self) -> PathBuf {
        self.0.join("earrust.exe")
    }

    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .expect("folder")
            .map(|entry| {
                let name = entry.expect("entry").file_name();
                name.to_string_lossy().into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
