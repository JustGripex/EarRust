//! Updates with real processes: copies of this test program and of `PING.EXE`.
//!
//! A copy of this test program is told by its arguments to run [`role`] and
//! nothing else. For the test harness these arguments are names of tests that
//! do not exist.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::testing::{Folder, Junction, NEW, digest_of, in_capitals, shortened};
use super::{HANDOVER_FLAG, Installed, Workspace, await_predecessor, clean_up};
use crate::Error;

const PING: &str = r"C:\Windows\System32\PING.EXE";
const PATIENCE: Duration = Duration::from_secs(10);
const PROGRAM: &str = "sağ kulak.exe";

const PARENT: &str = "role: parent";
const IMPATIENT_PARENT: &str = "role: impatient parent";
const CHILD: &str = "role: child";
/// A spelling that shows whether arguments survive the command line.
const TRICKY: &str = r#"tricky "çift" \" \\ sağ\"#;

/// The hand-over event is named after the process, so that only one relaunch at
/// a time makes sense in it. Tests run in parallel.
fn one_relaunch_at_a_time() -> MutexGuard<'static, ()> {
    static RELAUNCH: Mutex<()> = Mutex::new(());
    RELAUNCH.lock().unwrap_or_else(PoisonError::into_inner)
}

fn role_arguments(role: &str) -> Vec<OsString> {
    let test = "install::process_tests::role";
    ["--exact", test, "--test-threads=1", "--", role, TRICKY]
        .map(OsString::from)
        .to_vec()
}

fn install(exe: &Path, contents: &[u8]) -> Installed {
    let workspace = Workspace::open(exe).expect("workspace");
    let mut part = workspace.create_part().expect("part");
    part.write_all(contents).expect("written");
    let digest = digest_of(contents);
    let staged = workspace.stage(part, contents.len() as u64, &digest);
    staged.expect("staged").install().expect("installed")
}

/// Waits for a file that another process writes.
fn read_when_there(path: &Path) -> String {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match fs::read_to_string(path) {
            Ok(text) if text.ends_with("end") => return text,
            _ if Instant::now() > deadline => panic!("{} is missing", path.display()),
            _ => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// A process of ours; ended with the test, whatever happens in it.
struct Running(Child);

impl Running {
    fn start(exe: &Path, args: &[OsString]) -> Self {
        let child = Command::new(exe)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("started");
        Self(child)
    }

    fn ping(exe: &Path) -> Self {
        Self::start(exe, &["-n", "30", "127.0.0.1"].map(OsString::from))
    }

    fn is_alive(&mut self) -> bool {
        self.0.try_wait().expect("status").is_none()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Not a test of its own: what the copies of this program do.
#[test]
fn role() {
    let args: Vec<_> = std::env::args().collect();
    let is = |role: &str| args.iter().any(|arg| arg == role);
    let exe = std::env::current_exe().expect("own path");
    let report = |file: &str, text: String| {
        fs::write(exe.with_file_name(file), text + "end").expect("writable");
    };
    if is(PARENT) || is(IMPATIENT_PARENT) {
        let new = fs::read(exe.with_file_name("download")).expect("download");
        let installed = install(&exe, &new);
        let patience = if is(PARENT) { PATIENCE } else { Duration::ZERO };
        let result = installed.relaunch_within(&role_arguments(CHILD), patience);
        report("parent", format!("{result:?}, exe: {} ", exe.display()));
        // Long enough to show that even a slow new version waits for the end.
        thread::sleep(Duration::from_millis(900));
        report("parent-ends", String::new());
    } else if is(CHILD) {
        if exe.with_file_name("slow").exists() {
            thread::sleep(Duration::from_millis(300));
        }
        let flag = args.iter().position(|arg| arg == HANDOVER_FLAG);
        let pid = args[flag.expect("flag") + 1].parse().expect("process id");
        await_predecessor(pid, PATIENCE);
        let waited = exe.with_file_name("parent-ends").exists();
        clean_up(&exe);
        let folder = std::env::current_dir().expect("folder");
        report(
            "child",
            format!(
                "waited: {waited}, tricky: {}, exe: {}, folder: {} ",
                is(TRICKY),
                exe.display(),
                folder.display()
            ),
        );
    }
}

/// Lets a copy of this program update itself to another copy. It is started
/// through the path that `alias` makes of its real one, and that has to be the
/// path that both versions see: EarRust registers it to start with Windows.
fn hand_over(role: &str, folder: &Folder, alias: impl Fn(&Path) -> PathBuf) {
    let own = fs::read(std::env::current_exe().expect("own path")).expect("readable");
    let exe = folder.file(PROGRAM, &own);
    let started_as = alias(&exe);
    // The same program with a different digest: the loader ignores what
    // follows the image.
    let new = [&own[..], b"new"].concat();
    folder.file("download", &new);

    let mut parent = Running::start(&started_as, &role_arguments(role));
    let expected = format!("Ok(()), exe: {} end", started_as.display());
    assert_eq!(read_when_there(&folder.path("parent")), expected);
    let expected = format!(
        "waited: true, tricky: true, exe: {}, folder: {} end",
        started_as.display(),
        folder.root().display()
    );
    assert_eq!(read_when_there(&folder.path("child")), expected);
    assert!(!parent.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), new);
    let leftovers = folder
        .list()
        .into_iter()
        .filter(|name| name.to_lowercase().starts_with(PROGRAM));
    assert!(leftovers.eq([PROGRAM]), "the new version cleaned up");
}

#[test]
fn a_program_updates_itself_and_hands_over() {
    hand_over(PARENT, &Folder::new("hand-over"), Path::to_path_buf);
}

#[test]
fn a_program_started_through_a_junction_stays_there() {
    let folder = Folder::new("hand-over-junction");
    let junction = Junction::to(folder.root());
    hand_over(PARENT, &folder, |_| junction.path(PROGRAM));
}

#[test]
fn a_program_started_in_capitals_keeps_its_name() {
    hand_over(PARENT, &Folder::new("hand-over-capitals"), in_capitals);
}

#[test]
fn a_program_started_by_its_short_name_keeps_its_long_one() {
    hand_over(PARENT, &Folder::new("hand-over-short"), shortened);
}

#[test]
fn a_program_started_through_a_symbolic_link_stays_there() {
    let folder = Folder::new("hand-over-link");
    let link = folder.path("bağlantı.exe");
    if let Err(error) = std::os::windows::fs::symlink_file(folder.path(PROGRAM), &link) {
        eprintln!("skipped, this user may not create links: {error}");
        return;
    }
    hand_over(PARENT, &folder, |_| link.clone());
    assert!(link.is_symlink());
}

#[test]
fn a_slow_new_version_still_waits_for_the_old_one() {
    let folder = Folder::new("slow");
    folder.file("slow", b"");
    hand_over(IMPATIENT_PARENT, &folder, Path::to_path_buf);
}

/// Swaps a running program, tries to start the new version, and expects the old
/// one back. Returns why it did not start.
fn rolled_back(test: &str, contents: &[u8]) -> io::Error {
    let folder = Folder::new(test);
    let old = fs::read(PING).expect("readable");
    let exe = folder.file("kulak.exe", &old);
    let mut running = Running::ping(&exe);
    let installed = install(&exe, contents);
    assert!(running.is_alive());

    let _turn = one_relaunch_at_a_time();
    let start = Instant::now();
    let result = installed.relaunch(&[]);
    let Err(Error::StartFailed(cause)) = result else {
        panic!("{result:?}");
    };
    assert!(start.elapsed() < Duration::from_secs(5), "noticed at once");
    assert!(running.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), old);
    assert_eq!(folder.list(), ["kulak.exe"]);
    cause
}

#[test]
fn a_version_that_ends_at_once_is_rolled_back() {
    // Without a host name it prints its help and ends.
    let ping = [&fs::read(PING).expect("readable")[..], b"new"].concat();
    let cause = rolled_back("dies", &ping);
    assert_eq!(cause.raw_os_error(), None);
    let text = "it ended with code 0x00000001 before it reported in";
    assert_eq!(cause.to_string(), text);
}

#[test]
fn a_file_that_is_no_program_is_rolled_back() {
    let cause = rolled_back("text", NEW);
    // Which code it is depends on the Windows version (193 or 216).
    assert!(cause.raw_os_error().is_some(), "{cause:?}");
}

#[test]
fn a_version_with_a_missing_library_is_rolled_back() {
    let mut ping = fs::read(PING).expect("readable");
    let library = b"IPHLPAPI.DLL";
    let at = ping
        .windows(library.len())
        .position(|bytes| bytes.eq_ignore_ascii_case(library))
        .expect("an import of PING.EXE");
    ping[at..at + 4].copy_from_slice(b"XXXX");
    let cause = rolled_back("missing-library", &ping);
    // STATUS_DLL_NOT_FOUND
    assert!(cause.to_string().contains("0xc0000135"), "{cause}");
}

#[test]
fn a_running_program_is_replaced_and_its_backup_deleted_after_its_end() {
    let folder = Folder::new("running");
    let exe = folder.file("kulak.exe", &fs::read(PING).expect("readable"));
    let mut running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    drop(install(&exe, NEW));
    assert!(running.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), NEW);
    let backup = folder.path("kulak.exe.old");
    assert!(fs::remove_file(&backup).is_err(), "still running from it");

    // A second update while the first version still runs somewhere.
    drop(install(&exe, b"even newer"));
    assert_eq!(
        folder.list(),
        ["kulak.exe", "kulak.exe.old", "kulak.exe.old2"]
    );

    thread::scope(|scope| {
        scope.spawn(|| clean_up(&exe));
        thread::sleep(Duration::from_millis(300));
        assert!(backup.exists());
        drop(running);
    });
    assert_eq!(folder.list(), ["kulak.exe"]);
    assert_eq!(fs::read(&exe).expect("readable"), b"even newer");
}

#[test]
fn a_running_program_is_replaced_in_one_step() {
    use super::files::{Disk, Files};

    let folder = Folder::new("one-step");
    let exe = folder.file("kulak.exe", &fs::read(PING).expect("readable"));
    let new = folder.file("new", NEW);
    let mut running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    assert!(
        Disk.rename(&new, &exe).is_err(),
        "not without a second name"
    );
    let second = folder.path("second");
    Disk.hard_link(&exe, &second).expect("linked");
    // Giving up again is possible as long as the first name exists.
    Disk.remove(&second).expect("removed");
    Disk.hard_link(&exe, &second).expect("linked again");
    Disk.rename(&new, &exe).expect("replaced");
    assert!(running.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), NEW);
}

#[test]
fn two_renames_replace_a_running_program_too() {
    use super::testing::{Faults, Faulty};

    let folder = Folder::new("running-no-links");
    let exe = folder.file("kulak.exe", &fs::read(PING).expect("readable"));
    let mut running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    let refuse_replacing: [Option<PathBuf>; 2] = [None, Some(exe.clone())];
    for refuse_replacing in refuse_replacing {
        let faults = Faults {
            no_links: refuse_replacing.is_none(),
            refuse_replacing,
            ..Faults::default()
        };
        let files = Box::new(Faulty::new(faults, &Default::default()));
        let workspace = Workspace::open_with(&exe, files).expect("workspace");
        let mut part = workspace.create_part().expect("part");
        part.write_all(NEW).expect("written");
        let staged = workspace.stage(part, NEW.len() as u64, &digest_of(NEW));
        drop(staged.expect("staged").install().expect("installed"));
        assert!(running.is_alive());
        assert_eq!(fs::read(&exe).expect("readable"), NEW);
    }
}

#[test]
fn undoing_works_while_the_new_version_runs() {
    let folder = Folder::new("undo-running");
    let ping = fs::read(PING).expect("readable");
    let exe = folder.file("kulak.exe", b"old");
    let Installed { claim, backup } = install(&exe, &ping);
    let running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    super::swap::undo(&*claim.files, &claim.names, backup).expect("undone");
    drop(claim);
    assert_eq!(fs::read(&exe).expect("readable"), b"old");
    drop(running);
    clean_up(&exe);
    assert_eq!(folder.list(), ["kulak.exe"]);
}

#[test]
fn a_process_that_waits_for_nobody_is_not_waited_for() {
    let folder = Folder::new("foreign");
    let exe = folder.file("kulak.exe", &fs::read(PING).expect("readable"));
    let running = Running::ping(&exe);
    let start = Instant::now();
    await_predecessor(running.0.id(), PATIENCE);
    let id = running.0.id();
    drop(running);
    await_predecessor(id, PATIENCE);
    await_predecessor(0, PATIENCE);
    await_predecessor(u32::MAX, PATIENCE);
    assert!(start.elapsed() < Duration::from_secs(5));
}
