//! The program that updates itself, in place of EarRust.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

use earrust_update::{
    Cancel, Check, Config, Endpoint, HANDOVER_FLAG, Updater, Version, await_predecessor, clean_up,
};
use serde_json::json;

use crate::support::folder::list;

/// The first argument of a dummy; the server and the report folder follow.
pub const ROLE: &str = "dummy";
/// How long the old version stays after starting the new one, to show that the
/// new one waits.
pub const LINGER: Duration = Duration::from_millis(500);
const LIFETIME: Duration = Duration::from_secs(40);

/// Comes before the version at the very end of the file, where Windows does
/// not look. A program without it is version 1.0.0.
const MARKER: &[u8] = b"\nearrust-dummy-version=";
const LONGEST_TRAILER: usize = 64;

pub fn as_version(program: &[u8], version: &Version) -> Vec<u8> {
    [program, MARKER, version.to_string().as_bytes()].concat()
}

fn version_of(program: &[u8]) -> Result<Version, Box<dyn Error>> {
    let tail = &program[program.len().saturating_sub(LONGEST_TRAILER)..];
    let marker = tail.windows(MARKER.len()).position(|part| part == MARKER);
    Ok(match marker {
        Some(at) => Version::parse(std::str::from_utf8(&tail[at + MARKER.len()..])?)?,
        None => Version::new(1, 0, 0),
    })
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    crate::exit_after(LIFETIME);
    let [server, reports, rest @ ..] = args else {
        return Err("a dummy needs a server and a report folder".into());
    };
    let exe = std::env::current_exe()?;
    let version = version_of(&fs::read(&exe)?)?;

    let mut waited = Duration::ZERO;
    if let [flag, pid] = rest
        && flag == HANDOVER_FLAG
    {
        let start = Instant::now();
        await_predecessor(pid.parse()?, Duration::from_secs(10));
        waited = start.elapsed();
    }
    clean_up(&exe);

    let outcome = if rest.is_empty() {
        let relaunch = [ROLE, server, reports].map(OsString::from);
        update(&exe, version.clone(), server, &relaunch)
            .unwrap_or_else(|error| format!("{error:?}"))
    } else {
        "started by an update".to_owned()
    };

    // Written under another name first, so that nobody reads half a report.
    let report = json!({
        "version": version.to_string(),
        "pid": std::process::id(),
        "exe": exe,
        "outcome": outcome,
        "arguments": rest,
        "waited_ms": waited.as_millis() as u64,
    });
    let path = Path::new(reports).join(version.to_string());
    let unfinished = path.with_extension("part");
    fs::write(&unfinished, report.to_string())?;
    fs::rename(&unfinished, &path)?;
    Ok(())
}

fn update(
    exe: &Path,
    version: Version,
    server: &str,
    relaunch: &[OsString],
) -> earrust_update::Result<String> {
    let me = format!("  [{version}, pid {}]", std::process::id());
    println!("{me} running, asks {server}");
    let updater = Updater::new(Config {
        endpoint: Endpoint::local(server)?,
        current: version,
        prereleases: false,
        exe: exe.to_owned(),
    });
    let Check::Available(release) = updater.check()? else {
        println!("{me} is up to date");
        return Ok("up to date".to_owned());
    };
    println!("{me} found {}, {} bytes", release.version(), release.size());

    let mut quarters = 0;
    let staged = updater.download(&release, &Cancel::default(), &mut |progress| {
        let now = progress.received * 4 / progress.total.max(1);
        if now > quarters {
            quarters = now;
            println!("{me} downloaded {} %", now * 25);
        }
    })?;
    println!("{me} verified the download");
    let installed = staged.install()?;
    let folder = exe.parent().map(list).transpose()?.unwrap_or_default();
    println!(
        "{me} replaced its own file and still runs: {}",
        folder.join(", ")
    );
    installed
        .relaunch(relaunch)
        .inspect_err(|error| println!("{me} stays: {error}"))?;
    println!("{me} started the new version and ends in {LINGER:?}");
    thread::sleep(LINGER);
    Ok("updated".to_owned())
}
