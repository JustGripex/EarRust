//! Updates with real processes: copies of this test program and of `PING.EXE`.
//!
//! A copy of this test program is told by its arguments to run [`role`] and
//! nothing else. For the test harness these arguments are names of tests that
//! do not exist.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_DIR_NOT_EMPTY, ERROR_SHARING_VIOLATION, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

use super::files::{Disk, Files, while_denied};
use super::names::Names;
use super::testing::program::{stamped, unusable};
use super::testing::{
    Folder, Junction, NEW_VERSION, digest_of, in_capitals, newer, shortened, source,
};
use super::{HANDOVER_FLAG, Installed, Predecessor, QUIT_BY_USER, Successor, Workspace, clean_up};
use crate::{Cancel, Error, embedded_version};

const PING: &str = r"C:\Windows\System32\PING.EXE";
const PATIENCE: Duration = Duration::from_secs(10);
const PROGRAM: &str = "sağ kulak.exe";

const PARENT: &str = "role: parent";
const CHILD: &str = "role: child";
/// Runs, but never reports in.
const SILENT_CHILD: &str = "role: silent child";
/// Reports in and lives until there is a file "stop".
const REPORTING_CHILD: &str = "role: reporting child";
/// Ends with the code after [`EXIT`], with [`REPORTS`] after reporting in.
const ENDING_CHILD: &str = "role: ending child";
const REPORTS: &str = "reports first";
const EXIT: &str = "exit code";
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

/// Installs a program as the version that it says it is.
fn install(exe: &Path, contents: &[u8]) -> Installed {
    let workspace = Workspace::open(exe).expect("workspace");
    let mut part = workspace.create_part().expect("part");
    part.write_all(contents).expect("written");
    let version = embedded_version(&Names::of(exe).expect("names").part);
    let staged = workspace.stage(
        part,
        contents.len() as u64,
        &digest_of(contents),
        &version.expect("a version"),
    );
    staged.expect("staged").install().expect("installed")
}

/// The contents of a program that can be run, as [`NEW_VERSION`].
fn as_new_version(program: &[u8]) -> Vec<u8> {
    let folder = Folder::new("stamp");
    stamped(program, &NEW_VERSION, &folder.path("program.exe")).expect("stamped")
}

fn own_program() -> Vec<u8> {
    fs::read(std::env::current_exe().expect("own path")).expect("readable")
}

fn ping() -> Vec<u8> {
    fs::read(PING).expect("readable")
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
    let predecessor = || {
        let flag = args.iter().position(|arg| arg == HANDOVER_FLAG);
        let pid = args[flag.expect("flag") + 1].parse().expect("process id");
        Predecessor::find(pid).expect("a process that waits for this one")
    };
    if is(PARENT) {
        let new = fs::read(exe.with_file_name("download")).expect("download");
        let installed = install(&exe, &new);
        let result = installed.relaunch(&role_arguments(CHILD), &Cancel::default());
        let result = result.map(drop);
        report("parent", format!("{result:?}, exe: {} ", exe.display()));
        // Long enough to show that the new version waits for the end.
        thread::sleep(Duration::from_millis(500));
        report("parent-ends", String::new());
    } else if is(CHILD) {
        let predecessor = predecessor();
        if exe.with_file_name("slow").exists() {
            thread::sleep(Duration::from_millis(1000));
        }
        let was_early = exe.with_file_name("parent").exists();
        assert!(predecessor.report_in());
        predecessor.wait();
        let waited = !was_early && exe.with_file_name("parent-ends").exists();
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
    } else if is(SILENT_CHILD) {
        let _predecessor = predecessor();
        report("silent", format!("{} ", std::process::id()));
        thread::sleep(Duration::from_secs(30));
    } else if is(REPORTING_CHILD) {
        report("pid", format!("{} ", std::process::id()));
        assert!(predecessor().report_in());
        let start = Instant::now();
        while !exe.with_file_name("stop").exists() && start.elapsed().as_secs() < 30 {
            thread::sleep(Duration::from_millis(20));
        }
    } else if is(ENDING_CHILD) {
        let predecessor = predecessor();
        if is(REPORTS) {
            assert!(predecessor.report_in());
        }
        let at = args.iter().position(|arg| arg == EXIT).expect("exit code");
        std::process::exit(args[at + 1].parse().expect("a number"));
    }
}

/// Lets a copy of this program update itself to another copy. It is started
/// through the path that `alias` makes of its real one, and that has to be the
/// path that both versions see: EarRust registers it to start with Windows.
fn hand_over(folder: &Folder, alias: impl Fn(&Path) -> PathBuf) {
    let own = own_program();
    let exe = folder.file(PROGRAM, &own);
    let started_as = alias(&exe);
    let new = as_new_version(&own);
    folder.file("download", &new);

    let mut parent = Running::start(&started_as, &role_arguments(PARENT));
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
    hand_over(&Folder::new("hand-over"), Path::to_path_buf);
}

#[test]
fn a_program_started_through_a_junction_stays_there() {
    let folder = Folder::new("hand-over-junction");
    let junction = Junction::to(folder.root());
    hand_over(&folder, |_| junction.path(PROGRAM));
}

#[test]
fn a_program_started_in_capitals_keeps_its_name() {
    hand_over(&Folder::new("hand-over-capitals"), in_capitals);
}

#[test]
fn a_program_started_by_its_short_name_keeps_its_long_one() {
    hand_over(&Folder::new("hand-over-short"), shortened);
}

#[test]
fn a_program_started_through_a_symbolic_link_stays_there() {
    let folder = Folder::new("hand-over-link");
    let link = folder.path("bağlantı.exe");
    if let Err(error) = std::os::windows::fs::symlink_file(folder.path(PROGRAM), &link) {
        eprintln!("skipped, this user may not create links: {error}");
        return;
    }
    hand_over(&folder, |_| link.clone());
    assert!(link.is_symlink());
}

#[test]
fn a_new_version_may_take_its_time() {
    let folder = Folder::new("slow");
    folder.file("slow", b"");
    hand_over(&folder, Path::to_path_buf);
}

/// Swaps a running program, tries to start the new version, and expects the old
/// one back. Returns why it did not start and how long that took.
fn rolled_back(
    test: &str,
    contents: &[u8],
    args: &[OsString],
    patience: Duration,
    cancel: &Cancel,
) -> (Error, Duration) {
    let folder = Folder::new(test);
    let old = ping();
    let exe = folder.file("kulak.exe", &old);
    let mut running = Running::ping(&exe);
    let installed = install(&exe, contents);
    assert!(running.is_alive());

    let _turn = one_relaunch_at_a_time();
    let start = Instant::now();
    let result = thread::scope(|scope| {
        if args.iter().any(|arg| arg == CANCEL_WHEN_UP) {
            scope.spawn(|| {
                read_when_there(&folder.path("silent"));
                cancel.cancel();
            });
        }
        installed.relaunch_within(args, cancel, patience)
    });
    let took = start.elapsed();
    let error = result.expect_err("not started");
    assert!(running.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), old);
    if let Ok(report) = fs::read_to_string(folder.path("silent")) {
        let pid = report.split(' ').next().expect("process id");
        assert!(has_ended(pid.parse().expect("process id")));
        fs::remove_file(folder.path("silent")).expect("no longer in use");
    }
    assert_eq!(folder.list(), ["kulak.exe"]);
    (error, took)
}

/// Installs a copy of this test program and starts it with these arguments.
fn try_out(folder: &Folder, args: &[OsString]) -> crate::Result<Successor> {
    let exe = folder.file("kulak.exe", b"old");
    let installed = install(&exe, &as_new_version(&own_program()));
    let _turn = one_relaunch_at_a_time();
    installed.relaunch_within(args, &Cancel::default(), PATIENCE)
}

fn ending_child(code: i32, reports: bool) -> Vec<OsString> {
    let mut args = role_arguments(ENDING_CHILD);
    args.extend([EXIT.into(), code.to_string().into()]);
    args.extend(reports.then(|| REPORTS.into()));
    args
}

#[test]
fn a_version_that_ends_is_rolled_back_even_after_its_report() {
    const STILL_ACTIVE: i32 = 259;
    for (code, reports) in [
        (0, false),
        (0, true),
        (3, true),
        (STILL_ACTIVE, false),
        (STILL_ACTIVE, true),
    ] {
        let context = format!("{code}, reports: {reports}");
        let folder = Folder::new("ends");
        let result = try_out(&folder, &ending_child(code, reports));
        let Err(Error::StartFailed(cause)) = result else {
            panic!("{context}: {result:?}");
        };
        assert_eq!(
            cause.to_string(),
            format!("it ended with code {code:#010x}")
        );
        assert_eq!(folder.list(), ["kulak.exe"], "{context}");
        let contents = fs::read(folder.path("kulak.exe")).expect("readable");
        assert_eq!(contents, b"old", "{context}");
    }
}

#[test]
fn a_version_that_the_user_quits_stays() {
    for reports in [false, true] {
        let folder = Folder::new("quit");
        let successor = try_out(&folder, &ending_child(QUIT_BY_USER, reports));
        assert!(successor.expect("works").end(), "it has ended already");
        assert_eq!(folder.list(), ["kulak.exe", "kulak.exe.update-old"]);
        let version = embedded_version(&folder.path("kulak.exe"));
        assert_eq!(version, Some(NEW_VERSION));
    }
}

#[test]
fn a_successor_can_be_ended_and_its_file_stays() {
    for end in [true, false] {
        let folder = Folder::new("successor");
        let successor = try_out(&folder, &role_arguments(REPORTING_CHILD)).expect("works");
        let report = read_when_there(&folder.path("pid"));
        let pid = report.split(' ').next().expect("process id");
        let pid = pid.parse().expect("process id");
        assert!(!has_ended(pid));
        // The update is over: nothing is locked any more.
        assert_eq!(folder.list(), ["kulak.exe", "kulak.exe.update-old", "pid"]);
        if end {
            assert!(successor.end());
            assert!(has_ended(pid));
        } else {
            drop(successor);
            thread::sleep(Duration::from_millis(100));
            assert!(!has_ended(pid), "left alone");
            folder.file("stop", b"");
        }
        let version = embedded_version(&folder.path("kulak.exe"));
        assert_eq!(version, Some(NEW_VERSION));
    }
}

/// For the harness one more name of a test that does not exist.
const CANCEL_WHEN_UP: &str = "cancel when up";

fn has_ended(pid: u32) -> bool {
    // SAFETY: plain values; nobody else owns the returned handle.
    let process = unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE, false, pid)
            .map(|process| OwnedHandle::from_raw_handle(process.0))
    };
    process.map_or(true, |process| {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), 0) == WAIT_OBJECT_0 }
    })
}

fn why_it_did_not_start(test: &str, contents: &[u8]) -> io::Error {
    match rolled_back(test, contents, &[], PATIENCE, &Cancel::default()) {
        (Error::StartFailed(cause), took) => {
            assert!(took < PATIENCE, "noticed at once");
            cause
        }
        (error, _) => panic!("{error:?}"),
    }
}

#[test]
fn a_version_that_ends_at_once_is_rolled_back() {
    // Without a host name it prints its help and ends.
    let cause = why_it_did_not_start("dies", &as_new_version(&ping()));
    assert_eq!(cause.raw_os_error(), None);
    let text = "it ended with code 0x00000001";
    assert_eq!(cause.to_string(), text);
}

#[test]
fn a_file_that_is_no_program_is_rolled_back() {
    let cause = why_it_did_not_start("unusable", newer());
    // Which code it is depends on the Windows version (193 or 216).
    assert!(cause.raw_os_error().is_some(), "{cause:?}");
}

#[test]
fn a_version_with_a_missing_library_is_rolled_back() {
    let mut ping = as_new_version(&ping());
    let library = b"IPHLPAPI.DLL";
    let at = ping
        .windows(library.len())
        .position(|bytes| bytes.eq_ignore_ascii_case(library))
        .expect("an import of PING.EXE");
    ping[at..at + 4].copy_from_slice(b"XXXX");
    let cause = why_it_did_not_start("missing-library", &ping);
    // STATUS_DLL_NOT_FOUND
    assert!(cause.to_string().contains("0xc0000135"), "{cause}");
}

#[test]
fn a_version_that_lives_but_does_not_report_in_is_ended_and_rolled_back() {
    let new = as_new_version(&own_program());
    let args = role_arguments(SILENT_CHILD);
    let patience = Duration::from_secs(3);
    let (error, _) = rolled_back("silent", &new, &args, patience, &Cancel::default());
    let Error::StartFailed(cause) = error else {
        panic!("{error:?}");
    };
    assert_eq!(cause.to_string(), "it did not report in");
}

#[test]
fn cancelling_ends_the_new_version_and_puts_the_old_one_back() {
    let new = as_new_version(&own_program());
    let mut args = role_arguments(SILENT_CHILD);
    args.push(CANCEL_WHEN_UP.into());
    let (error, took) = rolled_back("cancel", &new, &args, PATIENCE * 2, &Cancel::default());
    assert!(matches!(error, Error::Cancelled), "{error:?}");
    assert!(took < PATIENCE * 2);
}

#[test]
fn a_relaunch_that_is_already_cancelled_starts_nothing() {
    let cancel = Cancel::default();
    cancel.cancel();
    // It would fail with something else if it were started.
    let (error, _) = rolled_back("cancelled", newer(), &[], PATIENCE, &cancel);
    assert!(matches!(error, Error::Cancelled), "{error:?}");
}

#[test]
fn a_running_program_is_replaced_and_its_backup_deleted_after_its_end() {
    let folder = Folder::new("running");
    let exe = folder.file("kulak.exe", &ping());
    let mut running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    drop(install(&exe, newer()));
    assert!(running.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), newer());
    let backup = folder.path("kulak.exe.update-old");
    assert!(fs::remove_file(&backup).is_err(), "still running from it");

    // A second update while the first version still runs somewhere.
    let newest = unusable("2.0.1");
    drop(install(&exe, &newest));
    assert_eq!(
        folder.list(),
        ["kulak.exe", "kulak.exe.update-old", "kulak.exe.update-old2"]
    );

    thread::scope(|scope| {
        scope.spawn(|| clean_up(&exe));
        thread::sleep(Duration::from_millis(300));
        assert!(backup.exists());
        drop(running);
    });
    assert_eq!(folder.list(), ["kulak.exe"]);
    assert_eq!(fs::read(&exe).expect("readable"), newest);
}

#[test]
fn a_running_program_is_replaced_in_one_step() {
    let folder = Folder::new("one-step");
    let exe = folder.file("kulak.exe", &ping());
    let new = folder.file("new", newer());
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
    assert_eq!(fs::read(&exe).expect("readable"), newer());
}

#[test]
fn two_renames_replace_a_running_program_too() {
    use super::testing::{Faults, Faulty};

    for no_links in [true, false] {
        let folder = Folder::new("running-two-renames");
        let exe = folder.file("kulak.exe", &ping());
        let mut running = Running::ping(&exe);
        thread::sleep(Duration::from_millis(100));
        let faults = Faults {
            no_links,
            refuse_replacing: (!no_links).then(|| exe.clone()),
            ..Faults::default()
        };
        let files = Box::new(Faulty::new(faults, &Default::default()));
        let workspace = Workspace::open_with(&exe, files).expect("workspace");
        let mut part = workspace.create_part().expect("part");
        part.write_all(newer()).expect("written");
        let size = newer().len() as u64;
        let staged = workspace.stage(part, size, &digest_of(newer()), &NEW_VERSION);
        drop(staged.expect("staged").install().expect("installed"));
        assert!(running.is_alive());
        assert_eq!(fs::read(&exe).expect("readable"), newer());
    }
}

#[test]
fn undoing_works_while_the_new_version_runs() {
    let folder = Folder::new("undo-running");
    let ping = as_new_version(&ping());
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

/// What [`swap::undo`](super::swap::undo) relies on to know when to wait.
#[test]
fn replacing_a_program_in_use_is_denied() {
    let folder = Folder::new("denied");
    let exe = folder.file("kulak.exe", &ping());
    let old = folder.file("old", b"old");
    let denied = |why: &str| {
        let error = Disk.rename(&old, &exe).expect_err(why);
        assert_eq!(
            error.raw_os_error(),
            Some(ERROR_ACCESS_DENIED.0 as i32),
            "{why}"
        );
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    };
    let running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    denied("it runs");
    drop(running);

    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(&exe)
        .expect("open");
    denied("somebody reads it and does not share it");
    drop(reader);
    while_denied(|| Disk.rename(&old, &exe)).expect("no longer in use");
    assert_eq!(fs::read(&exe).expect("readable"), b"old");
}

#[test]
fn undoing_waits_until_the_new_version_has_ended() {
    let folder = Folder::new("undo-dying");
    let exe = folder.file("kulak.exe", b"old");
    let Installed { claim, backup } = install(&exe, &as_new_version(&ping()));
    let running = Running::ping(&exe);
    let dies = thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));
        drop(running);
    });
    let start = Instant::now();
    super::swap::undo(&*claim.files, &claim.names, backup).expect("undone");
    // With two renames it would have been done at once.
    assert!(start.elapsed() >= Duration::from_millis(400));
    drop(claim);
    assert_eq!(folder.list(), ["kulak.exe"]);
    assert_eq!(fs::read(&exe).expect("readable"), b"old");
    dies.join().expect("ended");
}

#[test]
fn a_process_that_waits_for_nobody_is_not_a_predecessor() {
    let folder = Folder::new("foreign");
    let running = Running::ping(&folder.file("kulak.exe", &ping()));
    let id = running.0.id();
    assert!(Predecessor::find(id).is_none());
    drop(running);
    for pid in [id, 0, 4, u32::MAX] {
        assert!(Predecessor::find(pid).is_none(), "{pid}");
    }
    let _turn = one_relaunch_at_a_time();
    assert!(Predecessor::find(std::process::id()).is_none());
}

#[test]
fn both_sides_can_be_moved_to_another_thread() {
    fn is_send<T: Send>() {}
    is_send::<Predecessor>();
    is_send::<Successor>();
}

/// Removes itself to the path after it and lives until there is a file "stop"
/// next to that.
const REMOVING: &str = "role: removing itself";

/// Not a test of its own, like [`role`].
#[test]
fn removing_role() {
    let args: Vec<_> = std::env::args().collect();
    let Some(at) = args.iter().position(|arg| arg == REMOVING) else {
        return;
    };
    let exe = std::env::current_exe().expect("own path");
    let aside = PathBuf::from(&args[at + 1]);
    let result = super::remove(&exe, &aside, super::FolderRule::DeleteIfEmpty);
    let gone = !exe.parent().expect("folder").exists();
    let text = format!("{result:?}, folder gone: {gone} end");
    fs::write(aside.with_file_name("report"), text).expect("writable");
    let start = Instant::now();
    while !aside.with_file_name("stop").exists() && start.elapsed().as_secs() < 30 {
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_running_program_removes_itself_and_its_folder() {
    let folder = Folder::new("remove-running");
    let temp = Folder::new("remove-aside");
    let home = folder.path("EarRust");
    fs::create_dir(&home).expect("folder");
    let own = own_program();
    let exe = home.join(PROGRAM);
    fs::write(&exe, &own).expect("writable");
    let aside = temp.path("aside.exe");

    let test = "install::process_tests::removing_role";
    let mut args = ["--exact", test, "--test-threads=1", "--", REMOVING]
        .map(OsString::from)
        .to_vec();
    args.push(aside.clone().into());
    let mut running = Running::start(&exe, &args);
    let report = read_when_there(&temp.path("report"));
    assert_eq!(
        report,
        "Ok(Removed { in_use: [], folder: Deleted }), folder gone: true end"
    );
    assert!(running.is_alive());
    assert!(!home.exists());
    assert_eq!(fs::read(&aside).expect("readable"), own);
    assert!(fs::remove_file(&aside).is_err(), "it still runs from there");
    // With its folder gone, there can be a new setup at once.
    let placed = super::place(&exe, &mut source(newer())).expect("placed");
    placed.swap().expect("swapped").commit();
    assert!(running.is_alive());

    temp.file("stop", b"");
    assert!(running.0.wait().expect("ended").success());
    fs::remove_file(&aside).expect("no longer in use");
}

#[test]
fn a_running_program_is_set_up_over_and_put_back() {
    let folder = Folder::new("place-running");
    let old = ping();
    let exe = folder.file(PROGRAM, &old);
    let mut running = Running::ping(&exe);
    thread::sleep(Duration::from_millis(100));
    let swap = || {
        super::place(&exe, &mut source(newer()))
            .expect("placed")
            .swap()
    };
    swap().expect("swapped").undo().expect("undone");
    assert_eq!(fs::read(&exe).expect("readable"), old);
    assert_eq!(folder.list(), [PROGRAM]);

    swap().expect("swapped").commit();
    assert!(running.is_alive());
    assert_eq!(fs::read(&exe).expect("readable"), newer());
    // Still in use, and left to the next clean-up.
    assert!(folder.path(&format!("{PROGRAM}.update-old")).exists());
    drop(running);
    clean_up(&exe);
    assert_eq!(folder.list(), [PROGRAM]);
}

/// As after an update that was undone while the new version ran.
#[test]
fn a_version_that_was_taken_back_and_still_runs_is_in_nobodys_way() {
    let new = |folder: &Folder| folder.path(&format!("{PROGRAM}.update-new"));
    let old = |folder: &Folder| folder.path(&format!("{PROGRAM}.update-old"));
    let ways: [fn(&Path); 2] = [
        |exe| {
            let placed = super::place(exe, &mut source(newer())).expect("placed");
            placed.swap().expect("swapped").commit();
        },
        |exe| drop(install(exe, newer())),
    ];
    for set_up in ways {
        let folder = Folder::new("taken-back");
        let exe = folder.file(PROGRAM, b"old");
        let mut running = Running::ping(&folder.file(&format!("{PROGRAM}.update-new"), &ping()));
        thread::sleep(Duration::from_millis(100));
        let denied = fs::remove_file(new(&folder)).expect_err("it runs");
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);

        set_up(&exe);
        assert!(running.is_alive());
        assert_eq!(fs::read(&exe).expect("readable"), newer());
        assert!(!new(&folder).exists());
        assert_eq!(fs::read(old(&folder)).expect("readable"), ping());
        drop(running);
        clean_up(&exe);
        assert_eq!(folder.list(), [PROGRAM]);
    }
}

/// A process that runs from elsewhere and works in `folder`.
fn working_in(folder: &Path) -> Running {
    let mut child = Command::new(PING)
        .args(["-n", "30", "127.0.0.1"])
        .current_dir(folder)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    // It opens the folder itself, before it can print anything. The pipe stays
    // with the child, so that it can go on printing.
    let output = child.stdout.as_mut().expect("a pipe");
    let first = output.read(&mut [0; 1]);
    let running = Running(child);
    assert_eq!(first.expect("readable"), 1, "it says something");
    running
}

/// Why [`remove`](super::remove) looks for itself whether a folder is empty.
#[test]
fn windows_does_not_say_whether_a_folder_that_is_worked_in_is_empty() {
    let answer = |has_file: bool, is_worked_in: bool| {
        let parent = Folder::new("folder-answers");
        let folder = parent.path("folder");
        fs::create_dir(&folder).expect("folder");
        if has_file {
            fs::write(folder.join("notes.txt"), b"mine").expect("writable");
        }
        let _process = is_worked_in.then(|| working_in(&folder));
        let answer = fs::remove_dir(&folder);
        answer.map_err(|error| error.raw_os_error().expect("a code of Windows") as u32)
    };
    assert_eq!(answer(false, false), Ok(()));
    assert_eq!(answer(true, false), Err(ERROR_DIR_NOT_EMPTY.0));
    assert_eq!(answer(false, true), Err(ERROR_SHARING_VIOLATION.0));
    assert_eq!(answer(true, true), Err(ERROR_SHARING_VIOLATION.0));
}

#[test]
fn a_folder_that_is_worked_in_is_only_called_empty_when_it_is() {
    use super::{FolderOutcome, FolderRule, remove};

    for has_file in [true, false] {
        let parent = Folder::new("remove-worked-in");
        let folder = parent.path("Downloads");
        fs::create_dir(&folder).expect("folder");
        let exe = folder.join(PROGRAM);
        fs::write(&exe, b"old").expect("writable");
        let notes = folder.join("notes.txt");
        if has_file {
            fs::write(&notes, b"mine").expect("writable");
        }
        let _process = working_in(&folder);
        let aside = parent.path("aside.exe");
        let removed = remove(&exe, &aside, FolderRule::DeleteIfEmpty).expect("removed");
        assert!(removed.in_use.is_empty());
        let expected = if has_file {
            FolderOutcome::NotEmpty
        } else {
            FolderOutcome::Empty
        };
        assert_eq!(removed.folder, expected);
        assert!(folder.exists() && !exe.exists());
        assert_eq!(notes.exists(), has_file);
    }
}
