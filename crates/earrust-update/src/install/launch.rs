//! Starts the new version and learns whether it came up.
//!
//! The old process creates a named event and passes its process id to the new
//! one, which derives the name from it and sets the event.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::path::Path;
use std::time::Duration;
use std::{io, iter, process};

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_EVENT, WAIT_OBJECT_0,
};
use windows::Win32::System::Diagnostics::Debug::{
    GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode, THREAD_ERROR_MODE,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, CreateProcessW, EVENT_MODIFY_STATE, GetExitCodeProcess,
    INFINITE, OpenEventW, PROCESS_INFORMATION, STARTUPINFOW, SetEvent, WaitForMultipleObjects,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::HANDOVER_FLAG;
use super::names::Names;

const QUOTE: u16 = b'"' as u16;
const BACKSLASH: u16 = b'\\' as u16;
const SPACE: u16 = b' ' as u16;

/// Starts the program and waits until it reports in. A process that is still alive
/// when `patience` runs out counts as started; one that ended is an error.
pub(super) fn start(names: &Names, args: &[OsString], patience: Duration) -> io::Result<()> {
    let own_id = process::id();
    let reported = create_event(&event_name(own_id))?;
    let mut line = quoted(names.started_as.as_os_str());
    let hand_over = [HANDOVER_FLAG.into(), own_id.to_string().into()];
    for arg in args.iter().chain(&hand_over) {
        line.push(SPACE);
        line.extend(quoted(arg));
    }
    // A process keeps its working directory from being deleted or renamed. The
    // program's own folder is already kept by the program running in it.
    let child = spawn(&names.started_as, names.exe.parent(), line)?;

    let handles = [handle(&reported), handle(&child)];
    // SAFETY: both handles are open until the end of this function.
    let outcome = unsafe { WaitForMultipleObjects(&handles, false, millis(patience)) };
    if outcome == WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
        return Err(io::Error::other(format!(
            "it ended with code {:#010x} before it reported in",
            exit_code(&child)?
        )));
    }
    // Left open until this process ends: by the event, a new version that is
    // slow to come up knows that this process is the one to wait for.
    let _ = reported.into_raw_handle();
    Ok(())
}

/// Tells the process `parent` that its successor is running. `false` when that
/// process is not waiting for one.
pub(super) fn report_in(parent: u32) -> bool {
    let name = event_name(parent);
    // SAFETY: the name is a terminated string that outlives the call.
    let Ok(event) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name) }) else {
        return false;
    };
    // SAFETY: just opened, and nobody else owns it.
    let event = unsafe { OwnedHandle::from_raw_handle(event.0) };
    // SAFETY: the handle is open and has the right to modify the event.
    unsafe { SetEvent(handle(&event)) }.is_ok()
}

pub(super) fn handle(owned: &OwnedHandle) -> HANDLE {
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
pub(super) fn millis(duration: Duration) -> u32 {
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
