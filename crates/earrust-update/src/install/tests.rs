//! Every state an update can end or be interrupted in, on real folders with
//! dummy files.

use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::files::{Disk, Files};
use super::lock::Lock;
use super::names::Names;
use super::startup::clean_up_within;
use super::testing::program::unusable;
use super::testing::{
    Faults, Faulty, Folder, Junction, NEW_VERSION, OLD, digest_of, in_capitals, newer, shortened,
};
use super::{Installed, Staged, Workspace, can_install, clean_up, put_back, swap};
use crate::{Error, Result};

const EXE: &str = "sağ kulak.exe";

fn name(suffix: &str) -> String {
    format!("{EXE}{suffix}")
}

fn download(workspace: Workspace, contents: &[u8]) -> Result<Staged> {
    let mut part = workspace.create_part()?;
    part.write_all(contents)?;
    let size = contents.len() as u64;
    workspace.stage(part, size, &digest_of(contents), &NEW_VERSION)
}

fn stage(exe: &Path) -> Staged {
    download(Workspace::open(exe).expect("workspace"), newer()).expect("staged")
}

fn read(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

/// Stages [`newer`] as another version than it is.
fn stage_as(exe: &Path, version: &str) -> Result<Staged> {
    let workspace = Workspace::open(exe)?;
    let mut part = workspace.create_part()?;
    part.write_all(newer())?;
    let version = version.parse().expect("version");
    workspace.stage(part, newer().len() as u64, &digest_of(newer()), &version)
}

/// One of the ways the exchange can go.
#[derive(Clone, Copy, Debug)]
enum Way {
    Atomic,
    NoLinks,
    ReplacingRefused,
}

impl Way {
    const ALL: [Self; 3] = [Self::Atomic, Self::NoLinks, Self::ReplacingRefused];

    fn faults(self, exe: &Path) -> Faults {
        Faults {
            no_links: matches!(self, Self::NoLinks),
            refuse_replacing: matches!(self, Self::ReplacingRefused).then(|| exe.to_path_buf()),
            ..Faults::default()
        }
    }
}

/// A whole update with a stale download from before. Returns the number of
/// steps it took, those of the drops included.
fn update(exe: &Path, faults: Faults) -> (Result<()>, usize) {
    let steps = Arc::new(AtomicUsize::new(0));
    let files = Box::new(Faulty::new(faults, &steps));
    let result = Workspace::open_with(exe, files)
        .and_then(|workspace| download(workspace, newer()))
        .and_then(Staged::install)
        .map(drop::<Installed>);
    (result, steps.load(Ordering::Relaxed))
}

fn fresh(test: &str) -> (Folder, PathBuf) {
    let folder = Folder::new(test);
    let exe = folder.file(EXE, OLD);
    folder.file(&name(".update-part"), b"half a downl");
    (folder, exe)
}

/// Asserts what must hold after an update that ran to its end.
fn assert_outcome(folder: &Folder, exe: &Path, result: &Result<()>, context: &str) {
    match result {
        Ok(()) => {
            assert_eq!(read(exe).as_deref(), Some(newer()), "{context}");
            assert_eq!(
                read(&folder.path(&name(".update-old"))).as_deref(),
                Some(OLD),
                "{context}"
            );
        }
        Err(Error::RollbackFailed { backup }) => {
            assert_eq!(read(exe), None, "{context}");
            assert_eq!(read(backup).as_deref(), Some(OLD), "{context}");
        }
        Err(_) => assert_eq!(read(exe).as_deref(), Some(OLD), "{context}"),
    }
}

#[test]
fn a_failure_at_any_step_leaves_the_old_or_the_new_version() {
    for way in Way::ALL {
        let mut failures = 0;
        for step in 0.. {
            let context = format!("{way:?}, step {step}");
            let (folder, exe) = fresh("fail");
            let faults = Faults {
                at: vec![step],
                ..way.faults(&exe)
            };
            let (result, steps) = update(&exe, faults);
            assert_outcome(&folder, &exe, &result, &context);
            assert!(
                !matches!(result, Err(Error::RollbackFailed { .. })),
                "{context}"
            );
            // Without the stale file being removable the update never starts.
            if step > 0 {
                assert!(!folder.path(&name(".update-part")).exists(), "{context}");
            }
            assert!(!folder.path(&name(".update-new")).exists(), "{context}");
            assert!(!folder.path(&name(".update-lock")).exists(), "{context}");
            failures += usize::from(result.is_err());
            if step >= steps {
                assert!(result.is_ok(), "{context}: {result:?}");
                assert_eq!(folder.list(), [EXE, &name(".update-old")], "{context}");
                break;
            }
        }
        assert!(failures >= 6, "{way:?}: {failures}");
    }
}

#[test]
fn two_failures_leave_a_version_that_the_error_names() {
    let mut lost = 0;
    for way in Way::ALL {
        for first in 0.. {
            let mut steps_after_first = 0;
            for second in first + 1.. {
                let context = format!("{way:?}, steps {first} and {second}");
                let (folder, exe) = fresh("fail-twice");
                let faults = Faults {
                    at: vec![first, second],
                    ..way.faults(&exe)
                };
                let (result, steps) = update(&exe, faults);
                assert_outcome(&folder, &exe, &result, &context);
                lost += usize::from(matches!(result, Err(Error::RollbackFailed { .. })));
                steps_after_first = steps;
                if let Err(Error::RollbackFailed { backup }) = &result {
                    put_back(&exe, backup).expect("nothing is in the way any more");
                    assert_eq!(folder.list(), [EXE], "{context}");
                    assert_eq!(read(&exe).as_deref(), Some(OLD), "{context}");
                }
                clean_up_within(
                    &Disk,
                    &Names::of(&exe).unwrap_or(names(&folder)),
                    Duration::ZERO,
                );
                if exe.exists() {
                    assert_eq!(folder.list(), [EXE], "{context}");
                }
                if second >= steps {
                    break;
                }
            }
            if first >= steps_after_first {
                break;
            }
        }
    }
    assert!(lost > 0, "the double failure must have been reached");
}

/// The names for a program that may be missing.
fn names(folder: &Folder) -> Names {
    let other = Folder::new("names-only");
    let mut names = Names::of(&other.file(EXE, OLD)).expect("names");
    names.exe = folder.path(EXE);
    names.part = folder.path(&name(".update-part"));
    names.new = folder.path(&name(".update-new"));
    names.lock = folder.path(&name(".update-lock"));
    names
}

#[test]
fn a_crash_at_any_step_leaves_a_complete_version() {
    for way in Way::ALL {
        let mut windows = 0;
        for step in 0.. {
            let context = format!("{way:?}, step {step}");
            let (folder, exe) = fresh("crash");
            let faults = Faults {
                crash: Some(step),
                ..way.faults(&exe)
            };
            let (_, steps) = update(&exe, faults);
            // The lock file outlives a power loss.
            folder.file(&name(".update-lock"), b"");

            clean_up_within(&Disk, &names(&folder), Duration::ZERO);
            if exe.exists() {
                let contents = read(&exe).expect("readable");
                assert!(contents == OLD || contents == newer(), "{context}");
                assert_eq!(folder.list(), [EXE], "{context}");
                // And nothing is in the way of the next attempt.
                folder.file(EXE, OLD);
                let (result, _) = update(&exe, way.faults(&exe));
                assert!(result.is_ok(), "{context}: {result:?}");
                assert_eq!(read(&exe).as_deref(), Some(newer()), "{context}");
            } else {
                windows += 1;
                let backup = folder.path(&name(".update-old"));
                assert_eq!(read(&backup).as_deref(), Some(OLD), "{context}");
            }
            if step >= steps {
                break;
            }
        }
        // Between the two renames, and only there, the path is empty.
        let expected = usize::from(!matches!(way, Way::Atomic));
        assert_eq!(windows, expected, "{way:?}");
    }
}

/// Undoes an installed update with the given faults.
fn undo(folder: &Folder, faults: Faults) -> (Result<()>, usize) {
    let exe = folder.file(EXE, newer());
    let backup = folder.file(&name(".update-old"), OLD);
    let steps = Arc::new(AtomicUsize::new(0));
    let files = Faulty::new(faults, &steps);
    let names = Names::of(&exe).expect("names");
    let result = swap::undo(&files, &names, backup);
    (result, steps.load(Ordering::Relaxed))
}

#[test]
fn undoing_survives_any_two_failures_and_any_crash() {
    for busy in [false, true] {
        let mut combinations = vec![Faults::default()];
        for first in 0..8 {
            combinations.push(Faults {
                crash: Some(first),
                ..Faults::default()
            });
            for second in first..8 {
                combinations.push(Faults {
                    at: vec![first, second],
                    ..Faults::default()
                });
            }
        }
        for mut faults in combinations {
            let folder = Folder::new("undo");
            let exe = folder.path(EXE);
            faults.refuse_replacing = busy.then(|| exe.clone());
            let context = format!("{faults:?}");
            let crashed = faults.crash.is_some();
            let clean = !crashed && faults.at.is_empty();
            // Steps 0 to 2 are the replacement, the way out and the way back.
            let only_way_back_failed = busy && faults.at == [2, 2];
            let (result, _) = undo(&folder, faults);
            let backup = folder.path(&name(".update-old"));
            let present = read(&exe);
            match result {
                Ok(()) => assert_eq!(present.as_deref(), Some(OLD), "{context}"),
                Err(Error::RollbackFailed { backup: named }) => {
                    assert_eq!(named, backup, "{context}");
                    assert_eq!(read(&backup).as_deref(), Some(OLD), "{context}");
                    assert!(
                        present.is_none_or(|contents| contents == newer()),
                        "{context}"
                    );
                }
                Err(error) => panic!("{context}: {error}"),
            }
            if only_way_back_failed {
                assert_eq!(read(&exe).as_deref(), Some(newer()), "{context}");
            }
            if clean {
                assert_eq!(folder.list(), [EXE], "{context}");
            }
        }
    }
}

#[test]
fn an_update_keeps_the_old_version_until_the_clean_up() {
    let folder = Folder::new("success");
    let exe = folder.file(EXE, OLD);
    let staged = stage(&exe);
    assert_eq!(
        folder.list(),
        [EXE, &name(".update-lock"), &name(".update-new")]
    );
    assert_eq!(read(&exe).as_deref(), Some(OLD));
    let installed = staged.install().expect("installed");
    assert_eq!(
        folder.list(),
        [EXE, &name(".update-lock"), &name(".update-old")]
    );
    // Nobody may delete the backup while it can still be needed.
    clean_up(&exe);
    assert!(folder.path(&name(".update-old")).exists());
    drop(installed);
    assert_eq!(folder.list(), [EXE, &name(".update-old")]);
    assert_eq!(read(&exe).as_deref(), Some(newer()));
    clean_up(&exe);
    assert_eq!(folder.list(), [EXE]);
    assert_eq!(read(&exe).as_deref(), Some(newer()));
}

#[test]
fn what_is_not_installed_is_deleted() {
    let folder = Folder::new("drop");
    let exe = folder.file(EXE, OLD);
    drop(stage(&exe));
    assert_eq!(folder.list(), [EXE]);

    let workspace = Workspace::open(&exe).expect("workspace");
    let mut part = workspace.create_part().expect("part");
    part.write_all(b"half").expect("written");
    // The writer may still have its file open.
    drop(workspace);
    drop(part);
    assert_eq!(folder.list(), [EXE]);
}

#[test]
fn a_wrong_download_is_refused_and_deleted() {
    let folder = Folder::new("mismatch");
    let exe = folder.file(EXE, OLD);
    for (contents, size) in [
        (&newer()[1..], newer().len() - 1),
        (&b""[..], 0),
        (newer(), newer().len() + 1),
    ] {
        let workspace = Workspace::open(&exe).expect("workspace");
        let mut part = workspace.create_part().expect("part");
        part.write_all(contents).expect("written");
        let result = workspace.stage(part, size as u64, &digest_of(newer()), &NEW_VERSION);
        assert!(matches!(result, Err(Error::DigestMismatch)));
        assert_eq!(folder.list(), [EXE]);
    }
    assert_eq!(read(&exe).as_deref(), Some(OLD));
}

#[test]
fn a_staged_file_that_changed_is_not_installed() {
    let folder = Folder::new("tampered");
    let exe = folder.file(EXE, OLD);
    let staged = stage(&exe);
    fs::write(folder.path(&name(".update-new")), b"something else").expect("writable");
    assert!(matches!(staged.install(), Err(Error::DigestMismatch)));
    assert_eq!(folder.list(), [EXE]);

    let staged = stage(&exe);
    fs::remove_file(folder.path(&name(".update-new"))).expect("deletable");
    assert!(matches!(staged.install(), Err(Error::Io(_))));
    assert_eq!(folder.list(), [EXE]);
    assert_eq!(read(&exe).as_deref(), Some(OLD));
}

#[test]
fn a_verified_file_cannot_change_while_it_is_open() {
    let folder = Folder::new("guard");
    let new = folder.file("new", newer());
    let exe = folder.file(EXE, OLD);
    let guard = swap::open_verified(&Disk, &new, &digest_of(newer())).expect("verified");
    assert!(fs::OpenOptions::new().write(true).open(&new).is_err());
    assert!(fs::remove_file(&new).is_err());
    assert!(fs::rename(&new, folder.path("elsewhere")).is_err());
    assert_eq!(
        read(&new).as_deref(),
        Some(newer()),
        "reading stays possible"
    );
    Disk.rename_open(&guard, &exe).expect("renamed");
    assert!(fs::OpenOptions::new().write(true).open(&exe).is_err());
    drop(guard);
    assert_eq!(folder.list(), [EXE]);
    assert_eq!(read(&exe).as_deref(), Some(newer()));
}

#[test]
fn a_writer_keeps_a_file_from_being_verified() {
    let folder = Folder::new("writer");
    let new = folder.file("new", newer());
    let writer = fs::OpenOptions::new().write(true).open(&new).expect("open");
    let result = swap::open_verified(&Disk, &new, &digest_of(newer()));
    assert!(matches!(result, Err(Error::Io(_))));
    drop(writer);
    assert!(swap::open_verified(&Disk, &new, &digest_of(newer())).is_ok());
}

#[test]
fn one_update_at_a_time() {
    let folder = Folder::new("busy");
    let exe = folder.file(EXE, OLD);
    let other = folder.file("other.exe", OLD);
    let first = Workspace::open(&exe).expect("workspace");
    assert!(matches!(Workspace::open(&exe), Err(Error::Busy)));
    assert!(can_install(&exe), "busy, but possible");
    drop(Workspace::open(&other).expect("another program is not in the way"));

    // The lock goes with the workspace through all of its stages.
    let staged = download(first, newer()).expect("staged");
    assert!(matches!(Workspace::open(&exe), Err(Error::Busy)));
    let installed = staged.install().expect("installed");
    assert!(matches!(Workspace::open(&exe), Err(Error::Busy)));
    drop(installed);
    assert!(Workspace::open(&exe).is_ok());
}

#[test]
fn a_lock_file_without_an_owner_blocks_nobody() {
    let folder = Folder::new("stale-lock");
    let exe = folder.file(EXE, OLD);
    folder.file(&name(".update-lock"), b"");
    clean_up(&exe);
    assert_eq!(folder.list(), [EXE]);
    folder.file(&name(".update-lock"), b"");
    drop(stage(&exe).install().expect("installed"));
    assert_eq!(folder.list(), [EXE, &name(".update-old")]);
}

#[test]
fn a_read_only_program_is_replaced() {
    for way in Way::ALL {
        let folder = Folder::new("read-only");
        let exe = folder.file(EXE, OLD);
        let mut permissions = fs::metadata(&exe).expect("metadata").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&exe, permissions).expect("read-only");
        assert!(can_install(&exe));
        let (result, _) = update(&exe, way.faults(&exe));
        assert!(result.is_ok(), "{way:?}: {result:?}");
        assert_eq!(read(&exe).as_deref(), Some(newer()));
        clean_up_within(&Disk, &Names::of(&exe).expect("names"), Duration::ZERO);
        assert_eq!(folder.list(), [EXE], "{way:?}");
    }
}

#[test]
fn a_missing_program_changes_nothing() {
    let folder = Folder::new("missing");
    let exe = folder.path(EXE);
    folder.file(&name(".update-old"), OLD);
    folder.file(&name(".update-new"), newer());
    let before = folder.list();
    assert!(!can_install(&exe));
    assert!(matches!(Workspace::open(&exe), Err(Error::Io(_))));
    clean_up(&exe);
    // The program can also disappear after its names were made.
    clean_up_within(&Disk, &names(&folder), Duration::ZERO);
    assert_eq!(folder.list(), before);
}

#[test]
fn folders_with_our_names_are_left_alone() {
    let folder = Folder::new("squatters");
    let exe = folder.file(EXE, OLD);
    let squat = |suffix: &str| {
        let path = folder.path(&name(suffix));
        fs::create_dir(&path).expect("folder");
        path
    };

    let old = squat(".update-old");
    drop(stage(&exe).install().expect("the next backup name is used"));
    assert_eq!(
        read(&folder.path(&name(".update-old2"))).as_deref(),
        Some(OLD)
    );
    let start = Instant::now();
    clean_up(&exe);
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "not worth waiting for"
    );
    assert_eq!(folder.list(), [EXE, &name(".update-old")]);
    fs::remove_dir(old).expect("still there");

    let part = squat(".update-part");
    let workspace = Workspace::open(&exe).expect("workspace");
    assert!(matches!(workspace.create_part(), Err(Error::Io(_))));
    drop(workspace);
    fs::remove_dir(part).expect("still there");

    let new = squat(".update-new");
    let workspace = Workspace::open(&exe).expect("workspace");
    assert!(matches!(download(workspace, newer()), Err(Error::Io(_))));
    assert_eq!(folder.list(), [EXE, &name(".update-new")]);
    fs::remove_dir(new).expect("still there");

    let lock = squat(".update-lock");
    assert!(!can_install(&exe));
    assert!(matches!(Workspace::open(&exe), Err(Error::NotWritable)));
    fs::remove_dir(lock).expect("still there");
    assert_eq!(folder.list(), [EXE]);
}

#[test]
fn without_a_free_backup_name_nothing_changes() {
    let folder = Folder::new("no-backup");
    let exe = folder.file(EXE, OLD);
    let staged = stage(&exe);
    for path in names(&folder).backups() {
        fs::write(
            folder.path(path.file_name().unwrap().to_str().unwrap()),
            b"x",
        )
        .unwrap();
    }
    assert!(matches!(staged.install(), Err(Error::Io(_))));
    assert_eq!(read(&exe).as_deref(), Some(OLD));
    clean_up(&exe);
    assert_eq!(folder.list(), [EXE]);
}

#[test]
fn the_clean_up_deletes_exactly_our_names() {
    let folder = Folder::new("clean-up");
    let exe = folder.file(EXE, OLD);
    let ours = [
        ".update-part",
        ".update-new",
        ".update-old",
        ".update-old2",
        ".update-old3",
        ".update-old4",
        ".update-old5",
        ".update-old6",
        ".update-old7",
        ".update-old8",
        ".update-old9",
    ];
    let foreign = [
        // What people and other programs call their backups.
        ".old",
        ".old2",
        ".new",
        ".part",
        ".bak",
        // Almost ours.
        ".update-old0",
        ".update-old1",
        ".update-old10",
        ".update-old2.bak",
        ".update-older",
        ".update-new2",
        ".update-partial",
        ".update",
    ]
    .map(name);
    let mut expected = vec![
        EXE.to_owned(),
        "other.exe.update-old".to_owned(),
        "sağ kulak.update-old".to_owned(),
    ];
    expected.extend(foreign);
    expected.sort();
    for path in &expected {
        folder.file(path, OLD);
    }
    for suffix in ours {
        folder.file(&name(suffix), OLD);
    }
    assert_eq!(folder.list().len(), expected.len() + ours.len());
    clean_up(&exe);
    assert_eq!(folder.list(), expected);
}

#[test]
fn the_clean_up_waits_for_a_file_in_use_but_does_not_hold_the_lock() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = Folder::new("clean-up-waits");
    let exe = folder.file(EXE, OLD);
    let old = folder.file(&name(".update-old"), OLD);
    let in_use = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&old)
        .expect("open");
    std::thread::scope(|scope| {
        scope.spawn(|| clean_up(&exe));
        std::thread::sleep(Duration::from_millis(100));
        drop(Lock::acquire(&Names::of(&exe).expect("names")).expect("free in between"));
        assert!(old.exists());
        drop(in_use);
    });
    assert_eq!(folder.list(), [EXE]);
}

#[test]
fn a_folder_that_is_not_writable_is_noticed() {
    let folder = Folder::new("denied");
    let exe = folder.file(EXE, OLD);
    assert!(can_install(&exe));
    assert_eq!(folder.list(), [EXE], "asking leaves nothing behind");
    // Everyone (S-1-1-0) may no longer add files.
    let status = Command::new(r"C:\Windows\System32\icacls.exe")
        .arg(folder.root())
        .args(["/deny", "*S-1-1-0:(WD)"])
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdout(Stdio::null())
        .status()
        .expect("icacls");
    assert!(status.success());
    assert!(!can_install(&exe));
    assert!(matches!(Workspace::open(&exe), Err(Error::NotWritable)));
    clean_up(&exe);
    assert_eq!(folder.list(), [EXE]);
}

#[test]
fn a_linked_program_is_replaced_at_its_real_place() {
    let folder = Folder::new("link");
    let exe = folder.file(EXE, OLD);
    let links = Folder::new("link-elsewhere");
    let link = links.path("link.exe");
    if let Err(error) = std::os::windows::fs::symlink_file(&exe, &link) {
        eprintln!("skipped, this user may not create links: {error}");
        return;
    }
    drop(stage(&link).install().expect("installed"));
    assert!(link.is_symlink());
    assert_eq!(read(&link).as_deref(), Some(newer()));
    assert_eq!(folder.list(), [EXE, &name(".update-old")]);
    clean_up(&link);
    assert_eq!(folder.list(), [EXE]);
    assert_eq!(links.list(), ["link.exe"]);
}

#[test]
fn a_very_long_path_works() {
    let folder = Folder::new("long");
    let deep = folder.path(&"derin".repeat(30)).join("klasör".repeat(20));
    fs::create_dir_all(&deep).expect("folders");
    let exe = deep.join(EXE);
    assert!(exe.as_os_str().len() > 300);
    for way in Way::ALL {
        fs::write(&exe, OLD).expect("writable");
        assert!(can_install(&exe));
        // The refusal is by path, so ask for the one that will be used.
        let real = Names::of(&exe).expect("names").exe;
        let (result, _) = update(&exe, way.faults(&real));
        assert!(result.is_ok(), "{way:?}: {result:?}");
        assert_eq!(read(&exe).as_deref(), Some(newer()));
        clean_up(&exe);
        assert_eq!(fs::read_dir(&deep).expect("folder").count(), 1);
    }
}

#[test]
fn different_paths_to_a_program_are_one_program() {
    let folder = Folder::new("aliases");
    let exe = folder.file(EXE, OLD);
    let junction = Junction::to(folder.root());
    let aliases = [
        exe.clone(),
        junction.path(EXE),
        in_capitals(&exe),
        shortened(&exe),
    ];
    for updating in &aliases {
        for other in &aliases {
            let context = format!("{} and {}", updating.display(), other.display());
            folder.file(EXE, OLD);
            let staged = stage(updating);
            assert!(
                matches!(Workspace::open(other), Err(Error::Busy)),
                "{context}"
            );
            let installed = staged.install().expect("installed");
            assert!(
                matches!(Workspace::open(other), Err(Error::Busy)),
                "{context}"
            );
            clean_up(other);
            assert!(folder.path(&name(".update-old")).exists(), "{context}");
            drop(installed);
            // The program keeps its name, whatever it was called here.
            assert_eq!(folder.list(), [EXE, &name(".update-old")], "{context}");
            assert_eq!(read(other).as_deref(), Some(newer()), "{context}");
            clean_up(other);
            assert_eq!(folder.list(), [EXE], "{context}");
        }
    }
}

#[test]
fn a_file_that_is_another_version_is_never_staged() {
    let folder = Folder::new("wrong-version");
    let exe = folder.file(EXE, OLD);
    for version in ["1.9.9", "2.0.1", "2.0.0-rc.1", "2.0.0+1"] {
        let result = stage_as(&exe, version);
        assert!(matches!(result, Err(Error::WrongVersion)), "{version}");
        assert_eq!(folder.list(), [EXE]);
    }
    assert!(stage_as(&exe, "2.0.0").is_ok());

    // No version at all, or not one of ours.
    for contents in [b"text".to_vec(), unusable("2.0.0.0"), unusable("")] {
        let result = download(Workspace::open(&exe).expect("workspace"), &contents);
        assert!(matches!(result, Err(Error::WrongVersion)));
        assert_eq!(folder.list(), [EXE]);
    }
    assert_eq!(read(&exe).as_deref(), Some(OLD));
}

#[test]
fn only_an_older_program_is_replaced() {
    for (on_disk, is_replaced) in [
        ("1.9.9", true),
        ("2.0.0-rc.1", true),
        ("not a version", true),
        ("2.0.0", false),
        ("2.0.0+5", false),
        ("2.0.1-rc.1", false),
        ("10.0.0", false),
    ] {
        let folder = Folder::new("superseded");
        let exe = folder.file(EXE, OLD);
        let staged = stage(&exe);
        // Somebody else was faster.
        let other = unusable(on_disk);
        folder.file(EXE, &other);
        let result = staged.install().map(drop);
        if is_replaced {
            assert!(result.is_ok(), "{on_disk}: {result:?}");
            assert_eq!(read(&exe).as_deref(), Some(newer()), "{on_disk}");
        } else {
            assert!(matches!(result, Err(Error::Superseded)), "{on_disk}");
            assert_eq!(read(&exe).as_deref(), Some(&other[..]), "{on_disk}");
            assert_eq!(folder.list(), [EXE], "{on_disk}");
        }
    }
}

#[test]
fn a_rollback_can_be_tried_again() {
    // The program is gone, or it is the version that did not start.
    for left_behind in [None, Some(newer())] {
        let folder = Folder::new("put-back");
        let exe = folder.path(EXE);
        if let Some(contents) = left_behind {
            folder.file(EXE, contents);
        }
        for number in ["", "2"] {
            let backup = folder.file(&name(&format!(".update-old{number}")), OLD);
            put_back(&exe, &backup).expect("put back");
            assert_eq!(folder.list(), [EXE]);
            assert_eq!(read(&exe).as_deref(), Some(OLD));
        }
    }
}

#[test]
fn without_a_backup_all_is_well_if_there_is_a_program() {
    let folder = Folder::new("put-back-nothing");
    let backup = folder.path(&name(".update-old"));
    let exe = folder.path(EXE);
    // Neither: there is nothing to run, and that is not success.
    let result = put_back(&exe, &backup);
    assert!(matches!(result, Err(Error::RollbackFailed { .. })));
    // Not a program either.
    fs::create_dir(&exe).expect("folder");
    let result = put_back(&exe, &backup);
    assert!(matches!(result, Err(Error::RollbackFailed { .. })));
    fs::remove_dir(&exe).expect("deletable");

    // The user renamed the backup by hand.
    folder.file(EXE, OLD);
    put_back(&exe, &backup).expect("nothing to do");
    assert_eq!(folder.list(), [EXE]);
    assert_eq!(read(&exe).as_deref(), Some(OLD));
}

#[test]
fn undoing_waits_for_a_program_that_is_about_to_end() {
    let folder = Folder::new("undo-denied");
    let faults = Faults {
        deny_replacing: Some((folder.path(EXE), 5)),
        ..Faults::default()
    };
    let (result, steps) = undo(&folder, faults);
    assert!(result.is_ok(), "{result:?}");
    // The sixth attempt, and never the way with two renames.
    assert_eq!(steps, 6);
    assert_eq!(folder.list(), [EXE]);
}

#[test]
fn installing_does_not_wait_when_access_is_denied() {
    let (_refused, exe) = fresh("install-refused");
    let (result, expected) = update(&exe, Way::ReplacingRefused.faults(&exe));
    assert!(result.is_ok(), "{result:?}");
    let (_denied, exe) = fresh("install-denied");
    let faults = Faults {
        deny_replacing: Some((exe.clone(), 1)),
        ..Faults::default()
    };
    let (result, steps) = update(&exe, faults);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(steps, expected);
}

#[test]
fn a_rollback_that_fails_again_says_so_and_loses_nothing() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = Folder::new("put-back-fails");
    let exe = folder.path(EXE);
    let backup = folder.file(&name(".update-old"), OLD);
    let fails = |exe: &Path, backup: &Path| {
        let before = folder.list();
        let result = put_back(exe, backup);
        let Err(Error::RollbackFailed { backup: named }) = result else {
            panic!("{result:?}");
        };
        assert_eq!(named, backup);
        assert_eq!(folder.list(), before);
    };

    // Somebody has it open and does not let it be renamed.
    let in_use = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&backup)
        .expect("open");
    fails(&exe, &backup);
    drop(in_use);

    // Files that are not the backup of this program stay where they are.
    fails(&exe, &folder.file(&name(".old"), OLD));
    let other = folder.file("other.exe", newer());
    fails(&exe, &folder.file("other.exe.update-old", OLD));
    fails(&other, &backup);
    fails(&exe, &folder.file(".update-old", OLD));

    put_back(&exe, &backup).expect("put back");
    assert_eq!(read(&exe).as_deref(), Some(OLD));
    let backup = folder.file(&name(".update-old"), OLD);
    let _updating = Workspace::open(&exe).expect("workspace");
    let result = put_back(&exe, &backup);
    assert!(matches!(result, Err(Error::RollbackFailed { .. })));
}
