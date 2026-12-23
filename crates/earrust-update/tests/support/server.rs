//! A stand-in for GitHub's releases API and download servers.

use std::io::{self, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use earrust_update::{ASSET_NAME, REPOSITORY, Version};
use serde_json::{Value, json};

use super::{http, sha256};

const DOWNLOAD: &str = "/download/";
const STORAGE: &str = "/release-assets/";
const RETRY_AFTER: u32 = 120;

/// A release: the program and the version it is published as.
#[derive(Clone)]
pub struct Published {
    pub version: Version,
    pub program: Arc<Vec<u8>>,
}

/// What goes wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    /// The API announces the digest of another file.
    WrongDigest,
    /// The connection ends in the middle of the download.
    Truncated,
    /// The API answers 403 with `Retry-After`.
    RateLimited,
    /// The download is redirected to another host. That host leads back here,
    /// so that [`ReleaseServer::requests`] shows whether it was contacted.
    ForeignRedirect,
    /// The download takes about ten seconds.
    Slow,
    /// The program is announced as the version after the one it is.
    WrongVersion,
}

impl Fault {
    pub const ALL: [(&str, Fault); 7] = [
        ("none", Fault::None),
        ("wrong-digest", Fault::WrongDigest),
        ("truncated", Fault::Truncated),
        ("rate-limited", Fault::RateLimited),
        ("foreign-redirect", Fault::ForeignRedirect),
        ("slow", Fault::Slow),
        ("wrong-version", Fault::WrongVersion),
    ];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, fault)| *fault)
    }
}

struct State {
    published: Option<Published>,
    fault: Fault,
    requests: Vec<String>,
    stopping: bool,
}

/// Listens on a free port of 127.0.0.1 until it is dropped.
pub struct ReleaseServer {
    port: u16,
    state: Arc<Mutex<State>>,
    listening: Option<JoinHandle<()>>,
}

impl ReleaseServer {
    /// Without a release it answers like a repository that has none.
    pub fn start(published: Option<Published>, fault: Fault) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let state = Arc::new(Mutex::new(State {
            published,
            fault,
            requests: Vec::new(),
            stopping: false,
        }));
        let shared = state.clone();
        let listening = thread::spawn(move || listen(&listener, port, &shared));
        Ok(Self {
            port,
            state,
            listening: Some(listening),
        })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The paths that were asked for so far, without their queries.
    pub fn requests(&self) -> Vec<String> {
        lock(&self.state).requests.clone()
    }
}

impl Drop for ReleaseServer {
    fn drop(&mut self) {
        lock(&self.state).stopping = true;
        // Wakes the listener up.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(thread) = self.listening.take() {
            let _ = thread.join();
        }
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn listen(listener: &TcpListener, port: u16, state: &Mutex<State>) {
    thread::scope(|scope| {
        for stream in listener.incoming() {
            if lock(state).stopping {
                break;
            }
            if let Ok(stream) = stream {
                // A client that hangs up is part of what is being tested.
                scope.spawn(move || answer(&stream, port, state));
            }
        }
    });
}

fn answer(stream: &TcpStream, port: u16, state: &Mutex<State>) -> io::Result<()> {
    let target = http::read_target(stream)?;
    let path = target.split('?').next().unwrap_or_default();
    let (published, fault) = {
        let mut state = lock(state);
        state.requests.push(path.to_owned());
        (state.published.clone(), state.fault)
    };

    let releases = format!("/repos/{REPOSITORY}/releases");
    if let Some(rest) = path.strip_prefix(&releases) {
        if fault == Fault::RateLimited {
            return send_rate_limit(stream);
        }
        // A pre-release is in the list, but never the latest one.
        let is_latest = published
            .as_ref()
            .is_some_and(|it| it.version.pre.is_empty());
        let release = published.map(|published| describe(&published, fault, port));
        return match (rest, release) {
            ("/latest", Some(release)) if is_latest => send_json(stream, "200 OK", &release),
            ("", release) => send_json(stream, "200 OK", &release.into_iter().collect()),
            _ => send_not_found(stream),
        };
    }
    match published {
        Some(_) if path.starts_with(DOWNLOAD) => {
            // "localhost" is this computer too, but not the address the client
            // was told to use.
            let host = match fault {
                Fault::ForeignRedirect => "localhost",
                _ => "127.0.0.1",
            };
            let location = format!("http://{host}:{port}{STORAGE}{ASSET_NAME}?sig=a%2Fb%3D&sp=r");
            http::send(stream, "302 Found", &[("Location", location)], b"")
        }
        Some(published) if path.starts_with(STORAGE) => {
            send_program(stream, &published.program, fault, state)
        }
        _ => send_not_found(stream),
    }
}

/// The fields of GitHub's answer that matter here, and a few that do not.
fn describe(published: &Published, fault: Fault, port: u16) -> Value {
    let Published { version, program } = published;
    let mut version = version.clone();
    if fault == Fault::WrongVersion {
        version.patch += 1;
    }
    let tag = format!("v{version}");
    let digest = match fault {
        Fault::WrongDigest => sha256::hex_digest(b"another file"),
        _ => sha256::hex_digest(program),
    };
    json!({
        "url": format!("http://127.0.0.1:{port}/repos/{REPOSITORY}/releases/1"),
        "html_url": format!("https://github.com/{REPOSITORY}/releases/tag/{tag}"),
        "id": 1,
        "tag_name": tag,
        "name": tag,
        "draft": false,
        "prerelease": !version.pre.is_empty(),
        "body": "Test release",
        "assets": [
            {
                "name": format!("{ASSET_NAME}.sha256"),
                "size": 78,
                "state": "uploaded",
                "digest": null,
                "browser_download_url": format!("http://127.0.0.1:{port}{DOWNLOAD}{tag}/{ASSET_NAME}.sha256"),
            },
            {
                "name": ASSET_NAME,
                "size": program.len(),
                "state": "uploaded",
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("http://127.0.0.1:{port}{DOWNLOAD}{tag}/{ASSET_NAME}"),
            },
        ],
    })
}

fn send_program(
    mut stream: &TcpStream,
    program: &[u8],
    fault: Fault,
    state: &Mutex<State>,
) -> io::Result<()> {
    let kind = [("Content-Type", "application/octet-stream".to_owned())];
    http::send_head(stream, "200 OK", program.len(), &kind)?;
    match fault {
        Fault::Truncated => stream.write_all(&program[..program.len() / 2]),
        Fault::Slow => {
            for part in program.chunks(program.len().div_ceil(100).max(1)) {
                if lock(state).stopping {
                    break;
                }
                stream.write_all(part)?;
                thread::sleep(Duration::from_millis(100));
            }
            Ok(())
        }
        _ => stream.write_all(program),
    }
}

fn send_rate_limit(stream: &TcpStream) -> io::Result<()> {
    let headers = [
        ("Retry-After", RETRY_AFTER.to_string()),
        ("X-RateLimit-Limit", "60".to_owned()),
        ("X-RateLimit-Remaining", "0".to_owned()),
    ];
    let body = br#"{"message":"API rate limit exceeded"}"#;
    http::send(stream, "403 rate limit exceeded", &headers, body)
}

fn send_not_found(stream: &TcpStream) -> io::Result<()> {
    send_json(stream, "404 Not Found", &json!({"message": "Not Found"}))
}

fn send_json(stream: &TcpStream, status: &str, value: &Value) -> io::Result<()> {
    let kind = [("Content-Type", "application/json; charset=utf-8".to_owned())];
    http::send(stream, status, &kind, value.to_string().as_bytes())
}
