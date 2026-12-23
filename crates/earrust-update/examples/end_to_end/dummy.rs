//! The program that updates itself, in place of EarRust.

use std::error::Error;
use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

use earrust_update::{
    Cancel, Check, Config, Endpoint, HANDOVER_FLAG, Predecessor, QUIT_BY_USER, Updater, Version,
    clean_up, embedded_version,
};
use serde_json::json;

use crate::support::folder::list;

/// The first argument of a dummy; the server and the report folder follow.
pub const ROLE: &str = "dummy";
/// How long the old version stays after starting the new one, to show that the
/// new one waits.
pub const LINGER: Duration = Duration::from_millis(500);
/// In this version the user quits before the old one has ended.
pub const IS_QUIT: Version = Version::new(4, 0, 0);
/// This version crashes right after it has reported in.
pub const CRASHES: Version = Version::new(5, 0, 0);
const LIFETIME: Duration = Duration::from_secs(40);

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    crate::exit_after(LIFETIME);
    let [server, reports, rest @ ..] = args else {
        return Err("a dummy needs a server and a report folder".into());
    };
    let exe = std::env::current_exe()?;
    let version = embedded_version(&exe).ok_or("a dummy needs a version")?;

    let mut waited = Duration::ZERO;
    if let [flag, pid] = rest
        && flag == HANDOVER_FLAG
    {
        let start = Instant::now();
        let predecessor = Predecessor::find(pid.parse()?).ok_or("nobody waits for this dummy")?;
        if version == IS_QUIT {
            println!("  [{version}] the user quits it before it has reported in");
            std::process::exit(QUIT_BY_USER);
        }
        predecessor.report_in();
        if version == CRASHES {
            println!("  [{version}] reports in and crashes");
            std::process::exit(7);
        }
        predecessor.wait();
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
        .relaunch(relaunch, &Cancel::default())
        .inspect_err(|error| println!("{me} stays: {error}"))?;
    println!("{me} started the new version and ends in {LINGER:?}");
    thread::sleep(LINGER);
    Ok("updated".to_owned())
}
