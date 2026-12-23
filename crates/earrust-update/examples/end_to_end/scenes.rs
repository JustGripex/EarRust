use std::error::Error;
use std::sync::Arc;

use earrust_update::{Cancel, Check, Config, Endpoint, HANDOVER_FLAG, Updater, Version};

use crate::checks::Checks;
use crate::dummy;
use crate::setup::{self, Setup};
use crate::support::program::unusable;
use crate::support::{Fault, Published, ReleaseServer};

type Outcome = Result<(), Box<dyn Error>>;

fn publish(version: Version, program: Vec<u8>) -> Option<Published> {
    Some(Published {
        version,
        program: Arc::new(program),
    })
}

/// Version 1.0.0 becomes 2.0.0.
pub fn update(setup: &Setup, checks: &mut Checks) -> Outcome {
    println!("Update from 1.0.0 to 2.0.0 in {}", setup.path().display());
    setup.install_original()?;
    let version = Version::new(2, 0, 0);
    let new = setup.as_version(&version)?;
    let server = ReleaseServer::start(publish(version, new.clone()), Fault::None)?;
    setup.run_dummy(&server)?;

    let old = setup.report("1.0.0")?;
    let report = setup.report("2.0.0")?;
    println!("  report of the new version: {report}");
    checks.expect(
        "the old version reports success",
        old["outcome"] == "updated",
    );
    checks.expect(
        "the new version has another process",
        report["pid"] != old["pid"],
    );
    let handover = [HANDOVER_FLAG.to_owned(), old["pid"].to_string()];
    checks.expect(
        "it was told the old one's process id",
        report["arguments"] == serde_json::json!(handover),
    );
    // Some of the time passes before the new version starts to wait.
    let least = dummy::LINGER.as_millis() as u64 / 2;
    checks.expect(
        "it waited for the old one to end",
        report["waited_ms"]
            .as_u64()
            .is_some_and(|waited| waited >= least),
    );
    checks.expect(
        "the path is unchanged",
        report["exe"] == old["exe"] && report["exe"] == serde_json::json!(setup.exe),
    );
    checks.expect("both processes have ended", setup::no_dummy_runs());
    println!("  the folder now: {}", setup.files()?.join(", "));
    checks.expect(
        "only the new version is left, no backup",
        setup.is_exactly(&new)?,
    );
    Ok(())
}

/// Releases that must not be installed. The dummy is not running here.
pub fn refusals(setup: &Setup, checks: &mut Checks) -> Outcome {
    println!("\nRefusals, with 1.0.0 installed");
    let (one, two) = (Version::new(1, 0, 0), Version::new(2, 0, 0));
    let new = setup.as_version(&two)?;
    let release = |version: &Version| publish(version.clone(), new.clone());
    let older = Version::new(0, 9, 0);
    let cases = [
        (
            "wrong digest",
            release(&two),
            Fault::WrongDigest,
            "DigestMismatch",
        ),
        (
            "another version than announced",
            release(&two),
            Fault::WrongVersion,
            "WrongVersion",
        ),
        (
            "not a program",
            publish(two.clone(), b"text".repeat(1000)),
            Fault::None,
            "WrongVersion",
        ),
        (
            "download cut off",
            release(&two),
            Fault::Truncated,
            "Network",
        ),
        (
            "redirect to a foreign host",
            release(&two),
            Fault::ForeignRedirect,
            "UntrustedUrl",
        ),
        (
            "rate limit",
            release(&two),
            Fault::RateLimited,
            "RateLimited { retry_after: 120s }",
        ),
        ("older version", release(&older), Fault::None, "UpToDate"),
        ("same version", release(&one), Fault::None, "UpToDate"),
        ("no release yet", None, Fault::None, "UpToDate"),
    ];
    for (what, published, fault, expected) in cases {
        setup.install_original()?;
        let server = ReleaseServer::start(published, fault)?;
        let updater = Updater::new(Config {
            endpoint: Endpoint::local(&server.url())?,
            current: one.clone(),
            prereleases: false,
            exe: setup.exe.clone(),
        });
        let answer = attempt(&updater);
        checks.expect(&format!("{what}: {answer}"), answer.starts_with(expected));
        checks.expect(
            "      1.0.0 is untouched and alone",
            setup.is_exactly(&setup.original)?,
        );
        if fault == Fault::ForeignRedirect {
            let reached = server
                .requests()
                .iter()
                .any(|path| path.starts_with("/release-assets"));
            checks.expect("      the foreign host was not contacted", !reached);
        }
    }
    Ok(())
}

fn attempt(updater: &Updater) -> String {
    let download = |release| updater.download(&release, &Cancel::default(), &mut |_| ());
    match updater.check() {
        Ok(Check::UpToDate) => "UpToDate".to_owned(),
        Ok(Check::Available(release)) => match download(release) {
            Ok(_) => "downloaded and verified".to_owned(),
            Err(error) => format!("{error:?}"),
        },
        Err(error) => format!("{error:?}"),
    }
}

/// A release that arrives intact and says the right version, but cannot run.
pub fn rollback(setup: &Setup, checks: &mut Checks) -> Outcome {
    println!("\nA release that cannot be started");
    setup.install_original()?;
    let version = Version::new(3, 0, 0);
    let program = unusable("3.0.0");
    let server = ReleaseServer::start(publish(version, program), Fault::None)?;
    setup.run_dummy(&server)?;
    let report = setup.report("1.0.0")?;
    checks.expect(
        "the old version was told so",
        report["outcome"]
            .as_str()
            .is_some_and(|outcome| outcome.starts_with("StartFailed(")),
    );
    checks.expect(
        "1.0.0 is back in place",
        std::fs::read(&setup.exe)? == setup.original,
    );
    println!("  the folder now: {}", setup.files()?.join(", "));

    still_works(setup, checks)
}

/// A release that starts and reports in, and ends at once.
pub fn crash(setup: &Setup, checks: &mut Checks) -> Outcome {
    println!("\nA release that crashes right after its report");
    setup.install_original()?;
    let new = setup.as_version(&dummy::CRASHES)?;
    let server = ReleaseServer::start(publish(dummy::CRASHES, new), Fault::None)?;
    setup.run_dummy(&server)?;
    let report = setup.report("1.0.0")?;
    checks.expect(
        "the old version was told so",
        report["outcome"]
            .as_str()
            .is_some_and(|outcome| outcome.contains("it ended with code 0x00000007")),
    );
    still_works(setup, checks)
}

/// The user quits the new version while the old one still waits for it.
pub fn quit(setup: &Setup, checks: &mut Checks) -> Outcome {
    println!("\nA new version that the user quits at once");
    setup.install_original()?;
    let new = setup.as_version(&dummy::IS_QUIT)?;
    let server = ReleaseServer::start(publish(dummy::IS_QUIT, new.clone()), Fault::None)?;
    setup.run_dummy(&server)?;
    let report = setup.report("1.0.0")?;
    checks.expect(
        "the old version takes it for a success",
        report["outcome"] == "updated",
    );
    checks.expect("no process is left", setup::no_dummy_runs());
    checks.expect(
        "the new version stays installed",
        std::fs::read(&setup.exe)? == new,
    );

    println!("  4.0.0 is started again, with no release to be found");
    setup.forget_reports()?;
    let server = ReleaseServer::start(None, Fault::None)?;
    setup.run_dummy(&server)?;
    let report = setup.report("4.0.0")?;
    checks.expect("it works", report["outcome"] == "up to date");
    checks.expect("it has deleted the backup", setup.is_exactly(&new)?);
    Ok(())
}

fn still_works(setup: &Setup, checks: &mut Checks) -> Outcome {
    println!("  1.0.0 is started again, with no release to be found");
    setup.forget_reports()?;
    let server = ReleaseServer::start(None, Fault::None)?;
    setup.run_dummy(&server)?;
    let report = setup.report("1.0.0")?;
    checks.expect("it still works", report["outcome"] == "up to date");
    checks.expect("nothing else is left", setup.is_exactly(&setup.original)?);
    Ok(())
}
