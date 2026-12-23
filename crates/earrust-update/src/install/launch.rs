//! Starts the new version and learns whether it came up.
//!
//! The old process creates a named event and passes its process id to the new
//! one, which derives the name from it and sets the event as soon as it works.
//! What counts as working is decided by [`verdict`] alone.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};
use std::{io, iter, process, thread};

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_FAILED, WAIT_OBJECT_0,
};
use windows::Win32::System::Diagnostics::Debug::{
    GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode, THREAD_ERROR_MODE,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, CreateProcessW, EVENT_MODIFY_STATE, GetExitCodeProcess,
    INFINITE, OpenEventW, OpenProcess, PROCESS_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW,
    SetEvent, TerminateProcess, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::HANDOVER_FLAG;
use super::names::Names;
use crate::{Cancel, Error, Result};

const QUOTE: u16 = b'"' as u16;
const BACKSLASH: u16 = b'\\' as u16;
const SPACE: u16 = b' ' as u16;

/// The exit code of a new version that *the user* quits while its
/// [`Predecessor`] is still running, before or after it has reported in. It
/// could be operated, so it works and stays installed. Every other code, 0
/// included, means that it did not start. (The number is `ERROR_CANCELLED`.)
pub const QUIT_BY_USER: i32 = 1223;

/// How long a cancellation can go unnoticed.
const SLICE: Duration = Duration::from_millis(50);
/// Between a report and the last look at who sent it. Not noticeable, because
/// the new version is already on the screen.
const LAST_LOOK: Duration = Duration::from_millis(250);
/// For the end of a process that was told to end.
const END_PATIENCE: Duration = Duration::from_secs(3);
/// The exit code of a new version that we ended.
const ENDED_BY_US: u32 = 1;

/// Starts the program and waits until it has shown whether it works. After an
/// error the new process is gone, unless the error says that it could not be
/// ended.
pub(super) fn start(
    names: &Names,
    args: &[OsString],
    cancel: &Cancel,
    patience: Duration,
) -> Result<Successor> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let own_id = process::id();
    let reported = create_event(&event_name(own_id)).map_err(Error::StartFailed)?;
    let child = spawn_successor(names, args, own_id).map_err(Error::StartFailed)?;
    let why = match watch(&reported, &child, cancel, patience) {
        Verdict::Reported | Verdict::QuitByUser => return Ok(Successor { process: child }),
        Verdict::Failed(code) => return Err(failed(ended_early(code))),
        Verdict::Silent => "it did not report in",
        Verdict::Cancelled => "cancelled",
    };
    match end(&child) {
        Ok(()) if cancel.is_cancelled() => Err(Error::Cancelled),
        Ok(()) => Err(failed(why.to_owned())),
        Err(error) => Err(failed(format!("{why}, and it could not be ended: {error}"))),
    }
}

fn failed(why: String) -> Error {
    Error::StartFailed(io::Error::other(why))
}

fn spawn_successor(names: &Names, args: &[OsString], own_id: u32) -> io::Result<OwnedHandle> {
    let mut line = quoted(names.started_as.as_os_str());
    let hand_over = [HANDOVER_FLAG.into(), own_id.to_string().into()];
    for arg in args.iter().chain(&hand_over) {
        line.push(SPACE);
        line.extend(quoted(arg));
    }
    // A process keeps its working directory from being deleted or renamed. The
    // program's own folder is already kept by the program running in it.
    spawn(&names.started_as, names.exe.parent(), line)
}

/// What can be seen of a new version at one moment.
#[derive(Clone, Copy, Debug)]
struct Sight {
    cancelled: bool,
    child: State,
    reported: bool,
    time_over: bool,
}

#[derive(Clone, Copy, Debug)]
enum State {
    Alive,
    /// With this exit code, if it could be read.
    Ended(Option<u32>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Cancelled,
    QuitByUser,
    /// It has ended with this exit code.
    Failed(Option<u32>),
    Reported,
    /// Alive, but the time is over.
    Silent,
}

/// `None` as long as nothing is decided. What comes first here wins when
/// several things are true at the same moment.
fn verdict(sight: Sight) -> Option<Verdict> {
    if sight.cancelled {
        return Some(Verdict::Cancelled);
    }
    if let State::Ended(code) = sight.child {
        return Some(if code == Some(QUIT_BY_USER as u32) {
            Verdict::QuitByUser
        } else {
            Verdict::Failed(code)
        });
    }
    if sight.reported {
        return Some(Verdict::Reported);
    }
    sight.time_over.then_some(Verdict::Silent)
}

/// The time a new version has left. Only waiting uses it up: a computer that
/// sleeps for an hour in between takes no more than one long turn away.
struct Patience {
    left: Duration,
}

impl Patience {
    /// Under load a wait takes longer than its slice, and that is real time
    /// for the new version too. More than this is not.
    const LONGEST_TURN: Duration = SLICE.saturating_mul(4);

    fn spend(&mut self, turn: Duration) {
        self.left = self.left.saturating_sub(turn.min(Self::LONGEST_TURN));
    }

    fn is_over(&self) -> bool {
        self.left.is_zero()
    }
}

/// Watches a process that has just been started until there is a verdict.
fn watch(
    reported: &OwnedHandle,
    child: &OwnedHandle,
    cancel: &Cancel,
    patience: Duration,
) -> Verdict {
    let mut patience = Patience { left: patience };
    let mut has_reported = false;
    loop {
        match verdict(look(reported, child, cancel, patience.is_over())) {
            // One that crashes at once after its report is caught by looking
            // again, a moment later.
            Some(Verdict::Reported) if !has_reported => {
                has_reported = true;
                wait_for_any(&[handle(child)], LAST_LOOK);
            }
            Some(verdict) => return verdict,
            None => {
                let turn = Instant::now();
                wait_for_any(&[handle(reported), handle(child)], SLICE);
                patience.spend(turn.elapsed());
            }
        }
    }
}

fn look(reported: &OwnedHandle, child: &OwnedHandle, cancel: &Cancel, time_over: bool) -> Sight {
    // The report first, so that the child is never judged by an older look
    // than the report.
    let reported = is_signalled(reported);
    let child = if is_signalled(child) {
        State::Ended(exit_code(child).ok())
    } else {
        // Not judged by the exit code: "still active" is a number that a
        // process can also end with.
        State::Alive
    };
    Sight {
        cancelled: cancel.is_cancelled(),
        child,
        reported,
        time_over,
    }
}

fn is_signalled(object: &OwnedHandle) -> bool {
    // SAFETY: the handle is open.
    unsafe { WaitForSingleObject(handle(object), 0) == WAIT_OBJECT_0 }
}

/// Returns when one of them is signalled, or after `limit`. Which of them it
/// was is for [`look`] to find out.
fn wait_for_any(handles: &[HANDLE], limit: Duration) {
    // SAFETY: the callers' borrows keep the handles open.
    let result = unsafe { WaitForMultipleObjects(handles, false, millis(limit)) };
    if result == WAIT_FAILED {
        // Keeps the caller's loop from spinning.
        thread::sleep(limit);
    }
}

fn ended_early(code: Option<u32>) -> String {
    code.map_or_else(
        || "it ended".to_owned(),
        |code| format!("it ended with code {code:#010x}"),
    )
}

/// Ends the process that [`spawn`] returned, and waits until it is gone: its
/// file cannot be replaced before that.
fn end(child: &OwnedHandle) -> io::Result<()> {
    // SAFETY: the handle is open and came with every right to the process.
    let terminated = unsafe { TerminateProcess(handle(child), ENDED_BY_US) };
    // It fails for a process that has just ended by itself, so only this says
    // whether it is gone.
    // SAFETY: the handle is open.
    if unsafe { WaitForSingleObject(handle(child), millis(END_PATIENCE)) } == WAIT_OBJECT_0 {
        return Ok(());
    }
    terminated?;
    Err(io::Error::other("it is still running"))
}

/// The new version, started by [`Installed::relaunch`](super::Installed) and
/// found to work. Dropping this leaves it alone.
#[derive(Debug)]
pub struct Successor {
    process: OwnedHandle,
}

impl Successor {
    /// Ends the new version, for a user who has quit in the meantime. Its file
    /// stays: it has shown that it works. Says whether the process is gone,
    /// which it also is if it had ended before; waits up to three seconds.
    pub fn end(self) -> bool {
        end(&self.process).is_ok()
    }
}

/// The process that started this one after an update, and that ends when this
/// one has come up. The two are separate steps, because in between the new
/// version has to prove that it works.
///
/// If the user quits this version while the other one is still running, it has
/// to end with the exit code [`QUIT_BY_USER`].
#[derive(Debug)]
pub struct Predecessor {
    process: OwnedHandle,
    reported: OwnedHandle,
}

impl Predecessor {
    /// `pid` came as the argument after [`HANDOVER_FLAG`]. `Some` only while
    /// that process is waiting for its successor.
    pub fn find(pid: u32) -> Option<Self> {
        // The process first: once its event is open as well, it was that very
        // process and not a later one with the same id, because the event ends
        // with the process that made it.
        // SAFETY: plain values; nobody else owns the returned handle.
        let process = unsafe {
            OpenProcess(PROCESS_SYNCHRONIZE, false, pid)
                .map(|process| OwnedHandle::from_raw_handle(process.0))
        }
        .ok()?;
        // SAFETY: the name is a terminated string that outlives the call, and
        // nobody else owns the returned handle.
        let reported = unsafe {
            OpenEventW(EVENT_MODIFY_STATE, false, &event_name(pid))
                .map(|event| OwnedHandle::from_raw_handle(event.0))
        }
        .ok()?;
        Some(Self { process, reported })
    }

    /// Tells it that this version has come up. It ends soon after.
    pub fn report_in(&self) -> bool {
        // SAFETY: the handle is open and has the right to modify the event.
        unsafe { SetEvent(handle(&self.reported)) }.is_ok()
    }

    /// Blocks until it has ended. Without a limit; use a thread.
    pub fn wait(&self) {
        // SAFETY: the handle is open and may be waited for.
        unsafe { WaitForSingleObject(handle(&self.process), INFINITE) };
    }
}

fn handle(owned: &OwnedHandle) -> HANDLE {
    HANDLE(owned.as_raw_handle())
}

fn exit_code(process: &OwnedHandle) -> io::Result<u32> {
    let mut code = 0;
    // SAFETY: the handle is open and came with every right to the process;
    // `code` is a valid place for the result.
    unsafe { GetExitCodeProcess(handle(process), &mut code)? };
    Ok(code)
}

/// Never `INFINITE`.
fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).map_or(INFINITE - 1, |millis| millis.min(INFINITE - 1))
}

/// Visible in this Windows session only.
fn event_name(parent: u32) -> HSTRING {
    format!(r"Local\EarRust.Update.{parent}").into()
}

fn create_event(name: &HSTRING) -> io::Result<OwnedHandle> {
    // SAFETY: the name is a terminated string that outlives the call; the last
    // error is read before anything can change it.
    let (event, existed) = unsafe {
        let event = CreateEventW(None, true, false, name)?;
        (event, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    // SAFETY: just created, and nobody else owns it.
    let event = unsafe { OwnedHandle::from_raw_handle(event.0) };
    if existed {
        // It could already be set, which would say nothing about our child.
        return Err(io::Error::other("the hand-over event is already in use"));
    }
    Ok(event)
}

/// Starts a process that inherits no handles. `std::process::Command` always
/// lets a child inherit whatever happens to be inheritable in this process.
fn spawn(exe: &Path, folder: Option<&Path>, mut line: Vec<u16>) -> io::Result<OwnedHandle> {
    if line.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "an argument contains a NUL character",
        ));
    }
    line.push(0);
    let application = HSTRING::from(exe);
    let directory = folder.map(HSTRING::from);
    let directory = directory
        .as_ref()
        .map_or(PCWSTR::null(), |path| PCWSTR(path.as_ptr()));
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();

    let quiet = QuietErrors::new();
    // SAFETY: the strings are terminated, the command line is writable, and all
    // of them and both structures outlive the call.
    unsafe {
        CreateProcessW(
            &application,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            directory,
            &startup,
            &mut process,
        )?;
    }
    drop(quiet);
    // SAFETY: both handles were just created for us.
    unsafe {
        drop(OwnedHandle::from_raw_handle(process.hThread.0));
        Ok(OwnedHandle::from_raw_handle(process.hProcess.0))
    }
}

/// A child inherits the error mode. With this one, a program that cannot load
/// (a missing DLL) ends at once; otherwise it would stay behind a message box
/// and look alive.
struct QuietErrors(THREAD_ERROR_MODE);

impl QuietErrors {
    fn new() -> Self {
        // SAFETY: takes and returns plain numbers.
        unsafe {
            let before = THREAD_ERROR_MODE(GetErrorMode());
            SetErrorMode(THREAD_ERROR_MODE(before.0 | SEM_FAILCRITICALERRORS.0));
            Self(before)
        }
    }
}

impl Drop for QuietErrors {
    fn drop(&mut self) {
        // SAFETY: takes and returns plain numbers.
        unsafe { SetErrorMode(self.0) };
    }
}

/// `arg` in quotes, so that the usual command line parsers read it back as it
/// is: backslashes count only in front of a quote, where they are doubled.
fn quoted(arg: &OsStr) -> Vec<u16> {
    let mut line = vec![QUOTE];
    let mut backslashes = 0;
    for unit in arg.encode_wide() {
        if unit == BACKSLASH {
            backslashes += 1;
        } else {
            if unit == QUOTE {
                line.extend(iter::repeat_n(BACKSLASH, backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(unit);
    }
    line.extend(iter::repeat_n(BACKSLASH, backslashes));
    line.push(QUOTE);
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        for (arg, expected) in [
            ("", r#""""#),
            ("plain", r#""plain""#),
            (r"C:\a b\ç.exe", r#""C:\a b\ç.exe""#),
            (r"C:\a b\", r#""C:\a b\\""#),
            (r#"say "hi""#, r#""say \"hi\"""#),
            (r#"a\"b"#, r#""a\\\"b""#),
        ] {
            let line = String::from_utf16(&quoted(arg.as_ref())).expect("text");
            assert_eq!(line, expected);
        }
    }

    fn event() -> OwnedHandle {
        // SAFETY: an event without a name; nobody else owns its handle.
        unsafe {
            let event = CreateEventW(None, true, false, None).expect("event");
            OwnedHandle::from_raw_handle(event.0)
        }
    }

    fn set(event: &OwnedHandle) {
        // SAFETY: the handle is open and was made here.
        unsafe { SetEvent(handle(event)) }.expect("set");
    }

    #[test]
    fn every_combination_has_its_verdict() {
        const STILL_ACTIVE: u32 = 259;
        let ended = [0, 1, STILL_ACTIVE, 0xc000_0005].map(|code| State::Ended(Some(code)));
        let quit = State::Ended(Some(1223));
        let both = [false, true];
        for (reported, time_over) in both.into_iter().flat_map(|a| both.map(|b| (a, b))) {
            let judge = |cancelled, child| {
                verdict(Sight {
                    cancelled,
                    child,
                    reported,
                    time_over,
                })
            };
            for child in ended
                .into_iter()
                .chain([State::Ended(None), quit, State::Alive])
            {
                assert_eq!(judge(true, child), Some(Verdict::Cancelled));
            }
            for child in ended.into_iter().chain([State::Ended(None)]) {
                let State::Ended(code) = child else {
                    unreachable!()
                };
                assert_eq!(judge(false, child), Some(Verdict::Failed(code)));
            }
            assert_eq!(judge(false, quit), Some(Verdict::QuitByUser));
            let alive = match (reported, time_over) {
                (true, _) => Some(Verdict::Reported),
                (false, true) => Some(Verdict::Silent),
                (false, false) => None,
            };
            assert_eq!(judge(false, State::Alive), alive);
        }
    }

    /// How many turns of this length a new version gets.
    fn turns(patience: Duration, turn: Duration) -> u32 {
        let mut patience = Patience { left: patience };
        let mut turns = 0;
        while !patience.is_over() {
            patience.spend(turn);
            turns += 1;
        }
        turns
    }

    #[test]
    fn a_minute_is_a_minute_of_waiting() {
        let minute = Duration::from_secs(60);
        assert_eq!(turns(minute, SLICE), 1200);
        // Woken a little late, as usual, and very late, under load.
        assert_eq!(turns(minute, Duration::from_millis(60)), 1000);
        assert_eq!(turns(minute, Duration::from_millis(200)), 300);
        // Waits that take seconds are no longer time that the child had.
        assert_eq!(turns(minute, Duration::from_secs(5)), 300);
        assert_eq!(turns(Duration::ZERO, SLICE), 0);
    }

    #[test]
    fn a_computer_that_sleeps_takes_hardly_any_time_away() {
        let mut patience = Patience {
            left: Duration::from_secs(60),
        };
        patience.spend(Duration::from_secs(3600));
        assert_eq!(patience.left, Duration::from_millis(59_800));
        patience.spend(Duration::MAX);
        assert_eq!(patience.left, Duration::from_millis(59_600));
    }

    #[test]
    fn what_is_already_so_is_seen_without_waiting() {
        // An event that is set looks like a process that has ended. Windows
        // even makes up an exit code for it.
        let (reported, child, cancel) = (event(), event(), Cancel::default());
        let look = |patience| watch(&reported, &child, &cancel, patience);
        let long = Duration::from_secs(60);
        assert_eq!(look(Duration::ZERO), Verdict::Silent);
        set(&reported);
        assert_eq!(look(Duration::ZERO), Verdict::Reported);
        assert_eq!(look(long), Verdict::Reported);
        set(&child);
        assert!(matches!(look(long), Verdict::Failed(_)));
        cancel.cancel();
        assert_eq!(look(long), Verdict::Cancelled);
    }

    #[test]
    fn a_process_that_does_not_end_is_an_error() {
        // It never becomes a process that has ended, and cannot be terminated.
        let error = end(&event()).expect_err("still there");
        assert!(error.raw_os_error().is_some(), "{error:?}");
    }

    #[test]
    fn waits_are_never_infinite() {
        assert_eq!(millis(Duration::from_secs(10)), 10_000);
        assert_eq!(millis(Duration::MAX), INFINITE - 1);
        assert_eq!(
            millis(Duration::from_millis(u64::from(INFINITE))),
            INFINITE - 1
        );
    }

    #[test]
    fn a_nul_character_cannot_cut_the_command_line() {
        assert!(spawn(Path::new(r"C:\no\such.exe"), None, vec![QUOTE, 0, QUOTE]).is_err());
    }
}
