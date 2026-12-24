//! Setting up and removing, on real folders with dummy files.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::files::{Disk, Files};
use super::lock::Lock;
use super::names::Names;
use super::place::{place_with, remove_with};
use super::startup::clean_up_within;
use super::testing::program::unusable;
use super::testing::{
    Faults, Faulty, Folder, Junction, NEW_VERSION, OLD, digest_of, newer, skipped, source,
};
use super::{
    FolderOutcome, FolderRule, Placed, Removed, Swapped, Workspace, clean_up, is_linked, place,
    put_back, remove,
};
use crate::{Error, Result};

const EXE: &str = "sağ kulak.exe";
/// Two folders that a new Windows account does not have.
const FOLDERS: &str = r"Programs\EarRust";

/// Everything below a folder, with the contents of the files.
type State = Vec<(PathBuf, Option<Vec<u8>>)>;

fn state(folder: &Path) -> State {
    let mut state = Vec::new();
    for entry in fs::read_dir(folder).expect("folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            state.push((path.clone(), None));
            state.extend(self::state(&path));
        } else {
            let contents = fs::read(&path).expect("readable");
            state.push((path, Some(contents)));
        }
    }
    state.sort();
    state
}

/// What a setup can find.
#[derive(Clone, Copy, Debug)]
enum Start {
    NoFolder,
    NoProgram,
    Program,
    /// Without hard links, as on FAT.
    ProgramNoLinks,
}

impl Start {
    const ALL: [Self; 4] = [
        Self::NoFolder,
        Self::NoProgram,
        Self::Program,
        Self::ProgramNoLinks,
    ];

    fn make(self) -> (Folder, PathBuf) {
        let folder = Folder::new("place");
        let home = folder.path(FOLDERS);
        let exe = home.join(EXE);
        if !matches!(self, Self::NoFolder) {
            fs::create_dir_all(&home).expect("folders");
        }
        if matches!(self, Self::Program | Self::ProgramNoLinks) {
            fs::write(&exe, OLD).expect("writable");
        }
        (folder, exe)
    }

    fn files(self, mut faults: Faults, steps: &Arc<AtomicUsize>) -> Arc<dyn Files> {
        faults.no_links = matches!(self, Self::ProgramNoLinks);
        Arc::new(Faulty::new(faults, steps))
    }

    fn swapped(self, exe: &Path, faults: Faults, steps: &Arc<AtomicUsize>) -> Result<Swapped> {
        let files = self.files(faults, steps);
        place_with(exe, &mut newer(), newer().len() as u64, files).and_then(Placed::swap)
    }
}

fn placed(exe: &Path) -> Placed {
    place(exe, &mut source(newer())).expect("placed")
}

fn swapped(exe: &Path) -> Swapped {
    placed(exe).swap().expect("swapped")
}

const DELETE: FolderRule = FolderRule::DeleteIfEmpty;

fn all_gone() -> Removed {
    removed(&[], FolderOutcome::Deleted)
}

fn removed(in_use: &[PathBuf], folder: FolderOutcome) -> Removed {
    let in_use = in_use.to_vec();
    Removed { in_use, folder }
}

fn read(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

fn beside(exe: &Path, suffix: &str) -> PathBuf {
    exe.with_file_name(format!("{EXE}{suffix}"))
}

/// Lets everybody read the file, but neither rename nor delete it.
fn hold(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
        .expect("open")
}

/// Takes a right to a folder away from everyone (S-1-1-0).
fn deny(folder: &Path, right: &str) {
    let status = Command::new(r"C:\Windows\System32\icacls.exe")
        .arg(folder)
        .args(["/deny", &format!("*S-1-1-0:({right})")])
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdout(Stdio::null())
        .status()
        .expect("icacls");
    assert!(status.success());
}

#[test]
fn a_first_setup_creates_the_folder() {
    let (folder, exe) = Start::NoFolder.make();
    let placed = placed(&exe);
    assert!(!exe.exists(), "not before the swap");
    assert!(beside(&exe, ".update-new").exists());
    let swapped = placed.swap().expect("swapped");
    assert_eq!(read(&exe).as_deref(), Some(newer()));
    swapped.commit();
    let expected: State = vec![
        (folder.path("Programs"), None),
        (folder.path(FOLDERS), None),
        (exe, Some(newer().to_vec())),
    ];
    assert_eq!(state(folder.root()), expected);
}

#[test]
fn undoing_brings_back_exactly_what_was_there() {
    for start in Start::ALL {
        let (folder, exe) = start.make();
        let before = state(folder.root());
        let steps = Arc::default();
        let swapped = start.swapped(&exe, Faults::default(), &steps);
        let swapped = swapped.expect("swapped");
        assert_eq!(read(&exe).as_deref(), Some(newer()), "{start:?}");
        swapped.undo().expect("undone");
        assert_eq!(state(folder.root()), before, "{start:?}");
    }
}

#[test]
fn what_is_dropped_is_undone() {
    for start in Start::ALL {
        let (folder, exe) = start.make();
        let before = state(folder.root());
        drop(placed(&exe));
        assert_eq!(state(folder.root()), before, "{start:?}");
        drop(swapped(&exe));
        assert_eq!(state(folder.root()), before, "{start:?}");
    }
}

#[test]
fn any_program_is_replaced_and_the_backup_goes_with_the_commit() {
    for old in [
        unusable("1.0.0"),
        unusable("9.0.0"),
        newer().to_vec(),
        newer()[..100].to_vec(),
        Vec::new(),
    ] {
        let (_folder, exe) = Start::NoProgram.make();
        fs::write(&exe, &old).expect("writable");
        let backup = beside(&exe, ".update-old");
        let swapped = swapped(&exe);
        assert_eq!(read(&backup), Some(old.clone()));
        swapped.undo().expect("undone");
        assert_eq!(read(&exe), Some(old));
        assert!(!backup.exists());

        self::swapped(&exe).commit();
        assert_eq!(read(&exe).as_deref(), Some(newer()));
        assert_eq!(fs::read_dir(exe.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn a_failure_at_any_step_of_a_setup_changes_nothing() {
    for start in Start::ALL {
        let mut failures = 0;
        for step in 0.. {
            let context = format!("{start:?}, step {step}");
            let (folder, exe) = start.make();
            let before = state(folder.root());
            let steps = Arc::default();
            let faults = Faults {
                at: vec![step],
                ..Faults::default()
            };
            let result = start.swapped(&exe, faults, &steps);
            if step >= steps.load(Ordering::Relaxed) {
                result.expect("no fault was left").commit();
                break;
            }
            match result {
                Ok(swapped) => swapped.undo().expect("undone"),
                Err(error) => {
                    assert!(matches!(error, Error::Io(_)), "{context}: {error:?}");
                    failures += 1;
                }
            }
            assert_eq!(state(folder.root()), before, "{context}");
        }
        assert!(failures >= 6, "{start:?}: {failures}");
    }
}

#[test]
fn an_undo_that_failed_says_so() {
    let mut torn = 0;
    let mut stuck = 0;
    let mut installed = 0;
    for start in Start::ALL {
        let steps = Arc::default();
        let (_folder, exe) = start.make();
        let swapped = start.swapped(&exe, Faults::default(), &steps);
        // The steps from here on are those of the undo.
        let first = steps.load(Ordering::Relaxed);
        drop(swapped);
        let mut combinations = vec![Faults {
            crash: Some(first),
            ..Faults::default()
        }];
        for one in first..first + 5 {
            combinations.extend((one..first + 5).map(|other| Faults {
                at: vec![one, other],
                ..Faults::default()
            }));
        }
        for faults in combinations {
            let context = format!("{start:?}, {faults:?}");
            let (folder, exe) = start.make();
            let before = state(folder.root());
            let swapped = start.swapped(&exe, faults, &Arc::default());
            match swapped.expect("swapped").undo() {
                Ok(()) => assert_eq!(state(folder.root()), before, "{context}"),
                Err(Error::RollbackFailed { backup }) => {
                    assert_eq!(read(&backup).as_deref(), Some(OLD), "{context}");
                    put_back(&exe, &backup).expect("nothing is in the way any more");
                    assert_eq!(read(&exe).as_deref(), Some(OLD), "{context}");
                    torn += 1;
                }
                Err(Error::Io(_)) => {
                    // Either the new program is still there, whole and alone,
                    // or only the folder is.
                    assert!(matches!(start, Start::NoFolder | Start::NoProgram));
                    let files: Vec<_> = state(folder.root())
                        .into_iter()
                        .filter_map(|(path, contents)| Some((path, contents?)))
                        .collect();
                    if exe.exists() {
                        assert_eq!(files, [(exe, newer().to_vec())], "{context}");
                        installed += 1;
                    } else {
                        assert!(files.is_empty(), "{context}: {files:?}");
                        assert!(matches!(start, Start::NoFolder), "{context}");
                    }
                    stuck += 1;
                }
                Err(error) => panic!("{context}: {error:?}"),
            }
        }
    }
    assert!(torn > 0, "{torn}");
    assert!(installed > 0 && stuck > installed, "{installed} of {stuck}");
}

#[test]
fn a_swap_that_lost_the_program_names_its_backup() {
    let start = Start::ProgramNoLinks;
    let mut lost = 0;
    for step in 0..20 {
        let (_folder, exe) = start.make();
        let faults = Faults {
            at: vec![step, step + 1],
            ..Faults::default()
        };
        if let Err(Error::RollbackFailed { backup }) =
            start.swapped(&exe, faults, &Arc::default()).map(drop)
        {
            assert!(!exe.exists());
            put_back(&exe, &backup).expect("put back");
            assert_eq!(read(&exe).as_deref(), Some(OLD));
            lost += 1;
        }
    }
    assert_eq!(lost, 1);
}

#[test]
fn a_new_program_in_use_is_not_reported_as_undone() {
    let (_folder, exe) = Start::NoFolder.make();
    let swapped = swapped(&exe);
    let in_use = hold(&exe);
    assert!(matches!(swapped.undo(), Err(Error::Io(_))));
    drop(in_use);
    assert_eq!(read(&exe).as_deref(), Some(newer()));
}

#[test]
fn undoing_keeps_a_created_folder_with_a_foreign_file() {
    let (folder, exe) = Start::NoFolder.make();
    let swapped = swapped(&exe);
    let foreign = exe.with_file_name("notes.txt");
    fs::write(&foreign, b"mine").expect("writable");
    swapped.undo().expect("undone");
    let expected: State = vec![
        (folder.path("Programs"), None),
        (folder.path(FOLDERS), None),
        (foreign, Some(b"mine".to_vec())),
    ];
    assert_eq!(state(folder.root()), expected);
}

/// Gives a part of the program and then fails, or just ends.
struct Source<'a> {
    first: &'a [u8],
    then_fails: bool,
}

impl Read for Source<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.first.is_empty() && self.then_fails {
            return Err(io::Error::other("broken"));
        }
        self.first.read(buffer)
    }
}

#[test]
fn a_source_that_breaks_or_ends_early_changes_nothing() {
    let size = newer().len();
    let longer = [newer(), b"x"].concat();
    for (first, then_fails) in [
        (&newer()[..10], true),
        (&[][..], true),
        (&[][..], false),
        (&newer()[..10], false),
        (&newer()[..size - 1], false),
        // It has grown since its length was asked for.
        (&longer[..], false),
    ] {
        for start in Start::ALL {
            let (folder, exe) = start.make();
            let before = state(folder.root());
            let mut source = Source { first, then_fails };
            let result = place_with(&exe, &mut source, size as u64, Arc::new(Disk)).map(drop);
            let Err(Error::Io(error)) = result else {
                panic!("{start:?}: {result:?}");
            };
            let is_partial = error.kind() == io::ErrorKind::UnexpectedEof;
            assert_eq!(is_partial, !then_fails, "{error}");
            assert_eq!(state(folder.root()), before, "{start:?}");
        }
    }
}

#[test]
fn a_file_that_was_already_read_is_installed_whole() {
    for already in [1, newer().len()] {
        let (_folder, exe) = Start::Program.make();
        let mut source = source(newer());
        source.read_exact(&mut vec![0; already]).expect("readable");
        let placed = place(&exe, &mut source).expect("placed");
        placed.swap().expect("swapped").commit();
        assert_eq!(read(&exe).as_deref(), Some(newer()));
    }
}

#[test]
fn a_file_that_is_no_program_of_ours_is_refused() {
    for contents in [
        &b""[..],
        b"text",
        &newer()[..newer().len() / 2],
        &unusable("2.0.0.0"),
    ] {
        for start in Start::ALL {
            let (folder, exe) = start.make();
            let before = state(folder.root());
            let result = place(&exe, &mut source(contents)).map(drop);
            assert!(matches!(result, Err(Error::WrongVersion)), "{result:?}");
            assert_eq!(state(folder.root()), before, "{start:?}");
        }
    }
}

/// Sets up until the machine stops at `step`. Returns whether it got to the end.
fn crash_at(start: Start, exe: &Path, step: usize) -> bool {
    let steps = Arc::default();
    let faults = Faults {
        crash: Some(step),
        ..Faults::default()
    };
    if let Ok(swapped) = start.swapped(exe, faults, &steps) {
        swapped.commit();
    }
    if let Some(home) = exe.parent().filter(|home| home.exists()) {
        // The lock file outlives a power loss.
        fs::write(home.join(format!("{EXE}.update-lock")), b"").expect("writable");
    }
    step >= steps.load(Ordering::Relaxed)
}

#[test]
fn a_crash_at_any_step_leaves_a_whole_program_and_blocks_nobody() {
    for start in Start::ALL {
        let had_program = matches!(start, Start::Program | Start::ProgramNoLinks);
        let mut gaps = 0;
        let mut backups = 0;
        for step in 0.. {
            let context = format!("{start:?}, step {step}");
            let (_folder, exe) = start.make();
            let is_done = crash_at(start, &exe, step);
            let home = exe.parent().expect("folder");
            let backup = beside(&exe, ".update-old");
            backups += usize::from(backup.exists() && read(&exe).as_deref() == Some(newer()));
            match read(&exe) {
                Some(contents) => {
                    let is_old = had_program && contents == OLD;
                    assert!(is_old || contents == newer(), "{context}");
                    let names = Names::of(&exe).expect("names");
                    clean_up_within(&Disk, &names, Duration::ZERO);
                    assert_eq!(state(home), [(exe.clone(), Some(contents))], "{context}");
                }
                None if had_program => {
                    // Between the two renames, as in an update.
                    assert_eq!(read(&backup).as_deref(), Some(OLD), "{context}");
                    gaps += 1;
                }
                None => {}
            }

            // The same again, and this time without the clean-up in between.
            let (folder, exe) = start.make();
            crash_at(start, &exe, step);
            swapped(&exe).commit();
            assert_eq!(read(&exe).as_deref(), Some(newer()), "{context}");
            clean_up(&exe);
            let home = exe.parent().expect("folder");
            let expected = [(exe.clone(), Some(newer().to_vec()))];
            assert_eq!(state(home), expected, "{context}");

            // Nor is anything in the way of an uninstall.
            crash_at(start, &exe, step);
            let result = remove(&exe, &folder.path("aside.exe"), DELETE);
            assert_eq!(result.expect("removed"), all_gone(), "{context}");
            if is_done {
                break;
            }
        }
        let expected = usize::from(matches!(start, Start::ProgramNoLinks));
        assert_eq!(gaps, expected, "{start:?}");
        assert_eq!(backups > 0, had_program, "{start:?}");
    }
}

#[test]
fn a_backup_that_cannot_be_deleted_is_left_to_the_clean_up() {
    for start in [Start::Program, Start::ProgramNoLinks] {
        for lasts in [false, true] {
            let steps = Arc::default();
            let (_folder, exe) = start.make();
            drop(
                start
                    .swapped(&exe, Faults::default(), &steps)
                    .map(Swapped::commit),
            );
            // The deletion of the backup is the last step.
            let last = steps.load(Ordering::Relaxed) - 1;

            let (_folder, exe) = start.make();
            let faults = Faults {
                at: vec![last],
                crash: lasts.then_some(last),
                ..Faults::default()
            };
            let swapped = start.swapped(&exe, faults, &Arc::default());
            swapped.expect("swapped").commit();
            assert_eq!(read(&exe).as_deref(), Some(newer()));
            let backup = beside(&exe, ".update-old");
            assert_eq!(backup.exists(), lasts, "tried again");
            assert!(!beside(&exe, ".update-lock").exists());
            clean_up(&exe);
            assert!(!backup.exists());
            assert_eq!(read(&exe).as_deref(), Some(newer()));
        }
    }
}

#[test]
fn a_program_that_suddenly_appears_is_not_replaced() {
    let folder = Folder::new("appears");
    let exe = folder.file(EXE, OLD);
    let names = Names::of(&exe).expect("names");
    fs::write(&names.new, newer()).expect("writable");
    let result = super::swap::install_first(&Disk, &names, &digest_of(newer()));
    let Err(Error::Io(error)) = result else {
        panic!("{result:?}");
    };
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(read(&exe).as_deref(), Some(OLD));
}

/// Writes something else than it is told to.
#[derive(Debug)]
struct BadDisk(Disk);

impl Files for BadDisk {
    fn create(&self, path: &Path) -> io::Result<File> {
        self.0.create(path)
    }
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        let mut bytes = bytes.to_vec();
        bytes[0] ^= 1;
        self.0.write(file, &bytes)
    }
    fn sync(&self, file: &File) -> io::Result<()> {
        self.0.sync(file)
    }
    fn open_guarded(&self, path: &Path) -> io::Result<File> {
        self.0.open_guarded(path)
    }
    fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.0.hard_link(from, to)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.0.rename(from, to)
    }
    fn rename_open(&self, file: &File, to: &Path) -> io::Result<()> {
        self.0.rename_open(file, to)
    }
    fn move_open(&self, file: &File, to: &Path) -> io::Result<()> {
        self.0.move_open(file, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.0.remove(path)
    }
    fn create_folder(&self, path: &Path) -> io::Result<()> {
        self.0.create_folder(path)
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        self.0.remove_folder(path)
    }
}

#[test]
fn a_copy_that_differs_on_disk_is_refused() {
    for start in Start::ALL {
        let (folder, exe) = start.make();
        let before = state(folder.root());
        let files = Arc::new(BadDisk(Disk));
        let result = place_with(&exe, &mut newer(), newer().len() as u64, files);
        assert!(matches!(result, Err(Error::DigestMismatch)), "{result:?}");
        assert_eq!(state(folder.root()), before, "{start:?}");
    }
}

#[test]
fn a_staged_copy_that_changed_is_not_swapped() {
    for start in Start::ALL {
        let (folder, exe) = start.make();
        let before = state(folder.root());
        let placed = placed(&exe);
        fs::write(beside(&exe, ".update-new"), b"something else").expect("writable");
        assert!(matches!(placed.swap(), Err(Error::DigestMismatch)));
        assert_eq!(state(folder.root()), before, "{start:?}");
    }
}

#[test]
fn the_mark_of_the_web_is_not_copied() {
    let (folder, exe) = Start::NoFolder.make();
    let source = folder.file("EarRustSetup.exe", newer());
    let mark = |path: &Path| PathBuf::from(format!("{}:Zone.Identifier", path.display()));
    if fs::write(mark(&source), b"[ZoneTransfer]\r\nZoneId=3\r\n").is_err() {
        skipped("this drive has no alternate streams");
        return;
    }
    let mut file = File::open(&source).expect("open");
    let placed = place(&exe, &mut file).expect("placed");
    placed.swap().expect("swapped").commit();
    assert_eq!(read(&exe).as_deref(), Some(newer()));
    assert!(mark(&source).exists());
    assert!(!mark(&exe).exists());
}

#[test]
fn a_setup_and_an_update_wait_for_each_other() {
    let (_folder, exe) = Start::Program.make();
    let is_busy = || {
        assert!(matches!(Workspace::open(&exe), Err(Error::Busy)));
        let result = place(&exe, &mut source(newer()));
        assert!(matches!(result, Err(Error::Busy)), "{result:?}");
        let aside = exe.with_file_name("aside");
        assert!(matches!(remove(&exe, &aside, DELETE), Err(Error::Busy)));
        assert!(!aside.exists());
    };
    let placed = placed(&exe);
    is_busy();
    let swapped = placed.swap().expect("swapped");
    is_busy();
    // Nor does a clean-up take the backup away.
    clean_up(&exe);
    assert!(beside(&exe, ".update-old").exists());
    swapped.undo().expect("undone");

    let workspace = Workspace::open(&exe).expect("free again");
    is_busy();
    let mut part = workspace.create_part().expect("part");
    part.write_all(newer()).expect("written");
    let size = newer().len() as u64;
    let staged = workspace.stage(part, size, &digest_of(newer()), &NEW_VERSION);
    let installed = staged.expect("staged").install().expect("installed");
    is_busy();
    drop(installed);
    self::swapped(&exe).commit();
    assert!(Workspace::open(&exe).is_ok());
}

#[test]
fn a_held_lock_stops_a_first_setup_too() {
    let (folder, exe) = Start::NoProgram.make();
    let lock = Lock::acquire(&Names::at(&exe).expect("names")).expect("free");
    let junction = Junction::to(folder.root());
    for path in [&exe, &junction.path(FOLDERS).join(EXE)] {
        let result = place(path, &mut source(newer()));
        assert!(matches!(result, Err(Error::Busy)), "{result:?}");
    }
    drop(lock);
    let placed = placed(&exe);
    assert!(matches!(
        place(&exe, &mut source(newer())),
        Err(Error::Busy)
    ));
    drop(placed);
}

#[test]
fn a_folder_without_write_access_is_noticed_before_anything_changes() {
    // WD: no new files. AD: no new folders.
    let (folder, exe) = Start::Program.make();
    let before = state(folder.root());
    deny(exe.parent().expect("folder"), "WD");
    let result = place(&exe, &mut source(newer()));
    assert!(matches!(result, Err(Error::NotWritable)), "{result:?}");
    assert_eq!(state(folder.root()), before);

    let (folder, exe) = Start::NoFolder.make();
    deny(folder.root(), "AD");
    let result = place(&exe, &mut source(newer()));
    assert!(matches!(result, Err(Error::NotWritable)), "{result:?}");
    assert!(folder.list().is_empty());
}

#[test]
fn a_program_that_cannot_be_replaced_is_noticed_before_the_swap() {
    let (folder, exe) = Start::Program.make();
    let before = state(folder.root());
    let in_use = hold(&exe);
    let result = place(&exe, &mut source(newer()));
    assert!(matches!(result, Err(Error::Io(_))), "{result:?}");
    drop(in_use);
    assert_eq!(state(folder.root()), before);
}

#[test]
fn a_folder_in_the_place_of_the_program_is_left_alone() {
    let (folder, exe) = Start::NoProgram.make();
    fs::create_dir(&exe).expect("folder");
    let before = state(folder.root());
    assert!(matches!(
        place(&exe, &mut source(newer())),
        Err(Error::Io(_))
    ));
    let aside = folder.path("aside.exe");
    assert!(matches!(remove(&exe, &aside, DELETE), Err(Error::Io(_))));
    assert_eq!(state(folder.root()), before);
}

#[test]
fn what_an_interrupted_setup_left_is_in_nobodys_way() {
    let (_folder, exe) = Start::NoProgram.make();
    for suffix in [".update-part", ".update-new", ".update-lock"] {
        fs::write(beside(&exe, suffix), b"half").expect("writable");
    }
    swapped(&exe).commit();
    assert_eq!(read(&exe).as_deref(), Some(newer()));
    assert_eq!(fs::read_dir(exe.parent().unwrap()).unwrap().count(), 1);
}

const LEFTOVERS: [&str; 5] = [
    ".update-part",
    ".update-new",
    ".update-old",
    ".update-old9",
    ".update-lock",
];

/// An installed program with everything that updates can leave.
fn installed() -> (Folder, PathBuf, PathBuf) {
    let (folder, exe) = Start::Program.make();
    for suffix in LEFTOVERS {
        fs::write(beside(&exe, suffix), b"left").expect("writable");
    }
    let aside = folder.path("aside.exe");
    (folder, exe, aside)
}

#[test]
fn removing_leaves_nothing_but_the_file_aside() {
    let (folder, exe, aside) = installed();
    assert_eq!(remove(&exe, &aside, DELETE).expect("removed"), all_gone());
    let expected: State = vec![
        // Not ours alone.
        (folder.path("Programs"), None),
        (aside.clone(), Some(OLD.to_vec())),
    ];
    assert_eq!(state(folder.root()), expected);

    // Once more: there is nothing left to do, not even the folder.
    let other = folder.path("other.exe");
    let result = remove(&exe, &other, DELETE).expect("nothing to do");
    assert_eq!(result, removed(&[], FolderOutcome::Untouched));
    assert_eq!(state(folder.root()), expected);
}

#[test]
fn removing_works_when_the_program_is_already_gone() {
    let (folder, exe, aside) = installed();
    fs::remove_file(&exe).expect("deletable");
    assert_eq!(remove(&exe, &aside, DELETE).expect("removed"), all_gone());
    assert_eq!(state(folder.root()), [(folder.path("Programs"), None)]);
}

#[test]
fn removing_deletes_no_foreign_file() {
    let (folder, exe, aside) = installed();
    let home = exe.parent().expect("folder");
    let mut expected: State = vec![
        (folder.path("Programs"), None),
        (home.to_path_buf(), None),
        (home.join("folder"), None),
        (aside.clone(), Some(OLD.to_vec())),
    ];
    fs::create_dir(home.join("folder")).expect("folder");
    for path in [
        home.join("notes.txt"),
        home.join("other.exe"),
        home.join("other.exe.update-old"),
        beside(&exe, ".old"),
        beside(&exe, ".update-old10"),
        home.join("folder").join(EXE),
    ] {
        fs::write(&path, b"mine").expect("writable");
        expected.push((path, Some(b"mine".to_vec())));
    }
    expected.sort();
    let result = remove(&exe, &aside, DELETE).expect("removed");
    assert_eq!(result, removed(&[], FolderOutcome::NotEmpty));
    assert_eq!(state(folder.root()), expected);
}

#[test]
fn a_program_that_cannot_be_moved_keeps_everything() {
    let (folder, exe, aside) = installed();
    // Taking the lock deletes the stale file of it.
    fs::remove_file(beside(&exe, ".update-lock")).expect("deletable");
    let taken = folder.file("taken.exe", b"mine");
    let before = state(folder.root());
    let fails = |aside: &Path| match remove(&exe, aside, DELETE) {
        Err(Error::Io(error)) => {
            assert_eq!(state(folder.root()), before);
            error.kind()
        }
        result => panic!("{result:?}"),
    };
    assert_eq!(fails(&taken), io::ErrorKind::AlreadyExists);
    // Beside the program it would stay for ever, or be deleted as a leftover.
    for name in [
        EXE.to_owned(),
        format!("{EXE}.update-old"),
        format!("{EXE}.UPDATE-OLD3"),
        "aside.exe".to_owned(),
    ] {
        let kind = fails(&exe.with_file_name(name));
        assert_eq!(kind, io::ErrorKind::InvalidInput);
    }
    let missing = folder.path("missing").join("aside.exe");
    assert_eq!(fails(&missing), io::ErrorKind::NotFound);
    let in_use = hold(&exe);
    fails(&aside);
    drop(in_use);

    for step in [0, 1] {
        let faults = Faults {
            at: vec![step],
            ..Faults::default()
        };
        let files = Faulty::new(faults, &Arc::default());
        assert!(remove_with(&exe, &aside, DELETE, &files).is_err());
        assert_eq!(state(folder.root()), before);
    }
    assert!(remove(&exe, &aside, DELETE).is_ok());
}

/// Needs a second drive and creates nothing on it: Windows refuses the move.
#[test]
fn another_volume_is_an_error_of_its_own() {
    let (folder, exe, _) = installed();
    fs::remove_file(beside(&exe, ".update-lock")).expect("deletable");
    let before = state(folder.root());
    let name = folder.root().file_name().expect("a unique name");
    let own = folder.root().components().next();
    let mut tested = false;
    for letter in 'C'..='Z' {
        let drive = PathBuf::from(format!(r"{letter}:\"));
        if drive.components().next() == own || !drive.is_dir() {
            continue;
        }
        let aside = drive.join(name);
        match remove(&exe, &aside, DELETE) {
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::CrossesDevices => tested = true,
            Err(error) => eprintln!("{} does not count: {error}", drive.display()),
            Ok(_) => panic!("{} is the same volume", drive.display()),
        }
        assert!(!aside.exists());
        assert_eq!(state(folder.root()), before);
    }
    if !tested {
        skipped("there is no other drive to write to");
    }
}

#[test]
fn removing_names_what_is_still_in_use() {
    let (_folder, exe, aside) = installed();
    let backup = beside(&exe, ".update-old");
    let in_use = hold(&backup);
    // It is also the reason why the folder is still there.
    let result = remove(&exe, &aside, DELETE).expect("removed");
    assert_eq!(result, removed(&[backup], FolderOutcome::NotEmpty));
    assert!(!exe.exists());
    drop(in_use);
    assert_eq!(remove(&exe, &aside, DELETE).expect("removed"), all_gone());
    assert!(!exe.parent().expect("folder").exists());
}

#[test]
fn after_the_move_a_failure_no_longer_stops_the_removal() {
    // Steps 0 and 1 are the move, 2 to 5 the leftovers and 6 is the folder.
    for step in 2..=6 {
        let (_folder, exe, aside) = installed();
        let faults = Faults {
            at: vec![step],
            ..Faults::default()
        };
        let files = Faulty::new(faults, &Arc::default());
        let result = remove_with(&exe, &aside, DELETE, &files).expect("removed");
        assert_eq!(read(&aside).as_deref(), Some(OLD));
        // A file is tried again, a folder is not.
        let outcome = if step == 6 {
            FolderOutcome::Empty
        } else {
            FolderOutcome::Deleted
        };
        assert_eq!(result, removed(&[], outcome), "step {step}");
        let home = exe.parent().expect("folder");
        assert_eq!(home.exists(), step == 6);
        assert_eq!(fs::read_dir(home).map_or(0, Iterator::count), 0);
    }
}

#[test]
fn a_folder_that_is_not_ours_is_kept() {
    let untouched = removed(&[], FolderOutcome::Untouched);
    let (folder, exe, aside) = installed();
    let result = remove(&exe, &aside, FolderRule::Keep).expect("removed");
    assert_eq!(result, untouched);
    let home = exe.parent().expect("folder");
    let expected: State = vec![
        (folder.path("Programs"), None),
        (home.to_path_buf(), None),
        (aside.clone(), Some(OLD.to_vec())),
    ];
    assert_eq!(state(folder.root()), expected);

    // Whatever is allowed, an empty folder without a program is a wrong path.
    let other = folder.path("other.exe");
    let result = remove(&exe, &other, DELETE).expect("nothing to do");
    assert_eq!(result, untouched);
    assert_eq!(state(folder.root()), expected);
}

/// The first letter that no drive has. A locked drive has one.
fn missing_drive() -> Option<PathBuf> {
    ('D'..='Z')
        .map(|letter| PathBuf::from(format!(r"{letter}:\")))
        .find(|drive| super::names::is_free(drive))
}

#[test]
fn a_missing_drive_is_not_a_missing_program() {
    let folder = Folder::new("missing-drive");
    let aside = folder.path("aside.exe");
    let cannot_tell = |target: &Path| {
        let result = remove(target, &aside, DELETE);
        let Err(Error::Io(error)) = result else {
            panic!("{result:?}");
        };
        assert_eq!(
            error.kind(),
            io::ErrorKind::NotFound,
            "{target:?}: {error:?}"
        );
    };
    if let Some(drive) = missing_drive() {
        cannot_tell(&drive.join(FOLDERS).join(EXE));
    } else {
        skipped("every letter has a drive");
    }
    // `Programs` was moved to a drive that is not there.
    let elsewhere = Folder::new("unplugged");
    let junction = Junction::to(elsewhere.root());
    let target = junction.path("EarRust").join(EXE);
    let gone = remove(&target, &aside, DELETE).expect("nothing there");
    assert_eq!(gone, removed(&[], FolderOutcome::Untouched));
    drop(elsewhere);
    cannot_tell(&target);
    assert!(folder.list().is_empty());
}

#[test]
fn links_are_refused_for_the_program_and_its_folder_only() {
    let refused = |result: Result<()>| match result {
        Err(Error::Io(error)) => assert_eq!(error.kind(), io::ErrorKind::InvalidInput),
        result => panic!("{result:?}"),
    };
    let (folder, exe, aside) = installed();
    fs::remove_file(beside(&exe, ".update-lock")).expect("deletable");
    let before = state(folder.root());
    let home = Junction::to(exe.parent().expect("folder"));
    let through = home.path(EXE);
    assert!(is_linked(&through) && !is_linked(&exe));
    refused(place(&through, &mut source(newer())).map(drop));
    refused(remove(&through, &aside, DELETE).map(drop));
    let links = Folder::new("links");
    let link = links.path("link.exe");
    if let Err(error) = std::os::windows::fs::symlink_file(&exe, &link) {
        skipped(&format!("this user may not create links: {error}"));
    } else {
        assert!(is_linked(&link));
        refused(place(&link, &mut source(newer())).map(drop));
        refused(remove(&link, &aside, DELETE).map(drop));
        assert_eq!(links.list(), ["link.exe"]);
    }
    assert_eq!(state(folder.root()), before);

    // Further up they are the user's way to another drive.
    let programs = Junction::to(&folder.path("Programs"));
    let through = programs.path("EarRust").join(EXE);
    assert!(!is_linked(&through));
    let swapped = place(&through, &mut source(newer())).and_then(Placed::swap);
    swapped.expect("swapped").commit();
    assert_eq!(read(&exe).as_deref(), Some(newer()));
    let result = remove(&through, &aside, DELETE).expect("removed");
    assert_eq!(result, all_gone());
    assert!(!exe.parent().expect("folder").exists());
}

#[test]
fn a_setup_can_be_moved_to_another_thread() {
    fn is_send<T: Send>() {}
    is_send::<Placed>();
    is_send::<Swapped>();
}
