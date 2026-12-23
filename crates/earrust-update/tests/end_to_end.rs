//! Updates over real HTTP against a local server, through the public API only.
//! `examples/end_to_end` shows the same with a program that updates itself.

mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use std::{env, fs};

use earrust_update::{
    Cancel, Check, Config, Endpoint, Error, HANDOVER_FLAG, Predecessor, Progress, Release, Result,
    Staged, Updater, Version, can_install, clean_up, embedded_version,
};
use support::folder::{TempFolder, list};
use support::program::{stamped, unusable};
use support::{Fault, Published, ReleaseServer};

const OLD: &[u8] = b"the old version";
const PATIENCE: Duration = Duration::from_secs(20);

/// An installed program and a server that offers version 2.0.0 of it.
struct Scene {
    server: ReleaseServer,
    exe: PathBuf,
    folder: TempFolder,
}

impl Scene {
    fn new(name: &str, program: Vec<u8>, version: &str, fault: Fault) -> Self {
        let published = Published {
            version: Version::parse(version).unwrap(),
            program: Arc::new(program),
        };
        Self::with(name, Some(published), fault)
    }

    fn with(name: &str, published: Option<Published>, fault: Fault) -> Self {
        let folder = TempFolder::new(name).unwrap();
        let exe = folder.path().join("sağ kulak.exe");
        fs::write(&exe, OLD).unwrap();
        Self {
            server: ReleaseServer::start(published, fault).unwrap(),
            exe,
            folder,
        }
    }

    fn updater(&self, prereleases: bool) -> Updater {
        Updater::new(Config {
            endpoint: Endpoint::local(&self.server.url()).unwrap(),
            current: Version::new(1, 0, 0),
            prereleases,
            exe: self.exe.clone(),
        })
    }

    fn find(&self) -> Release {
        match self.updater(false).check() {
            Ok(Check::Available(release)) => release,
            other => panic!("{other:?}"),
        }
    }

    fn download(&self) -> Result<Staged> {
        let release = self.find();
        self.updater(false)
            .download(&release, &Cancel::default(), &mut |_| ())
    }

    fn assert_untouched(&self) {
        assert_eq!(fs::read(&self.exe).unwrap(), OLD);
        assert_eq!(list(self.folder.path()).unwrap(), ["sağ kulak.exe"]);
    }
}

/// Not a test of its own: the new version, when an update has started it. For
/// the test harness the arguments are names of tests that do not exist.
#[test]
fn successor() {
    let args: Vec<_> = env::args().collect();
    let Some(flag) = args.iter().position(|arg| arg == HANDOVER_FLAG) else {
        return;
    };
    let exe = env::current_exe().unwrap();
    fs::write(exe.with_file_name("report"), args[flag + 1].as_bytes()).unwrap();
    let predecessor = Predecessor::find(args[flag + 1].parse().unwrap()).unwrap();
    assert!(predecessor.report_in());
    // The test process that started this one does not end now, but ends this.
    thread::sleep(PATIENCE);
}

#[test]
fn a_release_is_found_downloaded_installed_and_started() {
    let own = fs::read(env::current_exe().unwrap()).unwrap();
    let scratch = TempFolder::new("stamp").unwrap();
    let scratch = scratch.path().join("program.exe");
    let new = stamped(&own, &Version::new(2, 0, 0), &scratch).unwrap();
    let scene = Scene::new("flow", new.clone(), "2.0.0", Fault::None);
    assert!(can_install(&scene.exe));

    let release = scene.find();
    assert_eq!(release.version(), &Version::new(2, 0, 0));
    assert_eq!(release.size(), new.len() as u64);
    let page = "https://github.com/JustGripex/EarRust/releases/tag/v2.0.0";
    assert_eq!(release.notes_url(), page);

    let mut seen = Vec::new();
    let mut progress = |now: Progress| seen.push((now.received, now.total));
    let staged = scene
        .updater(false)
        .download(&release, &Cancel::default(), &mut progress)
        .unwrap();
    assert_eq!(fs::read(&scene.exe).unwrap(), OLD, "not before install()");
    assert!(seen.is_sorted() && seen.iter().all(|(_, total)| *total == release.size()));
    assert_eq!(seen.last(), Some(&(release.size(), release.size())));

    let args = ["--exact", "successor", "--"].map(Into::into);
    let successor = staged
        .install()
        .unwrap()
        .relaunch(&args, &Cancel::default())
        .unwrap();
    assert!(successor.end());
    clean_up(&scene.exe);
    let report = scene.folder.path().join("report");
    assert_eq!(
        fs::read_to_string(&report).unwrap(),
        std::process::id().to_string()
    );
    assert_eq!(fs::read(&scene.exe).unwrap(), new);
    assert_eq!(
        list(scene.folder.path()).unwrap(),
        ["report", "sağ kulak.exe"]
    );
}

#[test]
fn bad_downloads_are_refused() {
    for (fault, expected) in [
        (Fault::WrongDigest, "DigestMismatch"),
        (Fault::Truncated, "Network"),
        (Fault::ForeignRedirect, "UntrustedUrl"),
    ] {
        let scene = Scene::new("bad", vec![7; 300_000], "2.0.0", fault);
        let error = scene.download().unwrap_err();
        assert!(format!("{error:?}").starts_with(expected), "{error:?}");
        scene.assert_untouched();
        let reached = scene.server.requests();
        let reached = reached
            .iter()
            .any(|path| path.starts_with("/release-assets"));
        assert_eq!(reached, fault != Fault::ForeignRedirect);
    }
}

#[test]
fn a_program_that_is_not_the_announced_version_is_refused() {
    let another = Scene::new("wrong", unusable("2.0.0"), "2.0.0", Fault::WrongVersion);
    let none = Scene::new("versionless", vec![7; 300_000], "2.0.0", Fault::None);
    for scene in [another, none] {
        let result = scene.download();
        assert!(matches!(result, Err(Error::WrongVersion)), "{result:?}");
        scene.assert_untouched();
    }
}

#[test]
fn a_newer_program_that_came_first_is_not_replaced() {
    let scene = Scene::new("superseded", unusable("2.0.0"), "2.0.0", Fault::None);
    let staged = scene.download().unwrap();
    fs::write(&scene.exe, unusable("2.1.0")).unwrap();
    let result = staged.install();
    assert!(matches!(result, Err(Error::Superseded)), "{result:?}");
    let on_disk = embedded_version(&scene.exe);
    assert_eq!(on_disk, Some(Version::new(2, 1, 0)));
    assert_eq!(list(scene.folder.path()).unwrap(), ["sağ kulak.exe"]);
}

#[test]
fn a_rate_limit_says_how_long_to_wait() {
    let scene = Scene::new("limit", vec![7; 10], "2.0.0", Fault::RateLimited);
    let result = scene.updater(false).check();
    let Err(Error::RateLimited { retry_after }) = result else {
        panic!("{result:?}");
    };
    assert_eq!(retry_after, Duration::from_secs(120));
}

#[test]
fn nothing_newer_is_up_to_date() {
    let nothing = Scene::with("none", None, Fault::None);
    assert_eq!(nothing.updater(false).check().unwrap(), Check::UpToDate);
    assert_eq!(nothing.updater(true).check().unwrap(), Check::UpToDate);
    for version in ["1.0.0", "0.9.0", "2.0.0-beta.1"] {
        let scene = Scene::new("old", vec![7; 10], version, Fault::None);
        assert_eq!(scene.updater(false).check().unwrap(), Check::UpToDate);
    }
}

#[test]
fn prereleases_are_offered_on_request() {
    let scene = Scene::new("beta", vec![7; 10], "2.0.0-beta.1", Fault::None);
    assert!(matches!(
        scene.updater(true).check(),
        Ok(Check::Available(_))
    ));
}

#[test]
fn cancelling_a_slow_download_leaves_nothing_behind() {
    let scene = Scene::new("cancel", vec![7; 1_000_000], "2.0.0", Fault::Slow);
    let release = scene.find();
    let cancel = Cancel::default();
    let start = Instant::now();
    let result = scene
        .updater(false)
        .download(&release, &cancel, &mut |_| cancel.cancel());
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(start.elapsed() < Duration::from_secs(5));
    scene.assert_untouched();
}
