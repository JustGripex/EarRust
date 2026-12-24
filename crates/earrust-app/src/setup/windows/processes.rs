//! Running copies of EarRust: finding them, asking them to quit, and starting
//! one.

use std::ffi::OsString;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, OpenProcess, PROCESS_INFORMATION, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindow, PostMessageW, WM_CLOSE,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, PWSTR};

use super::sandbox::{is_same_place, resolved};
use crate::setup::layout::{is_inside, quoted};
use crate::setup::system::Running;

/// A process with a window of the class that was looked for.
pub struct RunningCopy {
    window: HWND,
    id: u32,
    /// `None` if this user may not even wait for it.
    process: Option<OwnedHandle>,
    exe: Option<PathBuf>,
}

/// Every process of this desktop that has a window of `class`. One that is in a
/// folder of `known`, however that is written, gets its path from there: Windows
/// only knows where a program really is, not the way it was started.
pub fn find(class: &HSTRING, known: &[PathBuf]) -> Vec<RunningCopy> {
    let mut copies: Vec<RunningCopy> = Vec::new();
    let windows = all_windows(
        // SAFETY: the class is a terminated string, and Windows checks the
        // window.
        |last| unsafe { FindWindowExW(None, last, class, PCWSTR::null()) }.ok(),
        // SAFETY: only asks whether there is one.
        |window| unsafe { IsWindow(Some(window)) }.as_bool(),
    );
    for window in windows {
        let id = process_of(window);
        if id == 0 || copies.iter().any(|copy| copy.id == id) {
            continue;
        }
        if let Some(mut copy) = RunningCopy::open(window, id) {
            if let Some(exe) = &mut copy.exe
                && let (Some(folder), Some(name)) = (exe.parent(), exe.file_name())
                && let Some(known) = known.iter().find(|known| is_same_place(known, folder))
            {
                *exe = known.join(name);
            }
            copies.push(copy);
        }
    }
    copies
}

/// All windows that a search finds, each one `after` the last. If that is gone
/// meanwhile, Windows ends the search as if there were no more, so it begins
/// anew.
fn all_windows(
    after: impl Fn(Option<HWND>) -> Option<HWND>,
    exists: impl Fn(HWND) -> bool,
) -> Vec<HWND> {
    /// Far more often than programs end in the time that this takes.
    const ATTEMPTS: usize = 10;

    let mut windows = Vec::new();
    for _ in 0..ATTEMPTS {
        let mut last = None;
        while let Some(window) = after(last) {
            if !windows.contains(&window) {
                windows.push(window);
            }
            last = Some(window);
        }
        if last.is_none_or(&exists) {
            break;
        }
    }
    windows
}

/// 0 if the window is gone.
pub fn process_of(window: HWND) -> u32 {
    let mut id = 0;
    // SAFETY: only fills a variable that outlives the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
    id
}

impl RunningCopy {
    /// `None` if it has just ended.
    fn open(window: HWND, id: u32) -> Option<Self> {
        let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: a handle from here is valid and belongs to nobody else.
        let process = match unsafe { OpenProcess(access, false, id) } {
            Ok(HANDLE(process)) => Some(unsafe { OwnedHandle::from_raw_handle(process) }),
            Err(error) if error.code() == HRESULT::from(ERROR_INVALID_PARAMETER) => return None,
            Err(_) => None,
        };
        // Otherwise the id is that of another process already.
        (process_of(window) == id).then(|| Self {
            window,
            id,
            exe: process.as_ref().and_then(|process| image_of(process).ok()),
            process,
        })
    }

    pub fn is_in(&self, folder: &Path) -> bool {
        let exe = self.exe.as_deref();
        exe.is_some_and(|exe| is_inside(&resolved(exe), &resolved(folder)))
    }
}

fn image_of(process: &OwnedHandle) -> windows::core::Result<PathBuf> {
    let mut path = vec![0; 32 * 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is open, and the buffer is as long as `length` says.
    unsafe {
        QueryFullProcessImageNameW(
            HANDLE(process.as_raw_handle()),
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )?;
    }
    path.truncate(length as usize);
    Ok(HSTRING::from_wide(&path).to_os_string().into())
}

impl Running for RunningCopy {
    fn exe(&self) -> Option<&Path> {
        self.exe.as_deref()
    }

    fn ask_to_quit(&self) -> io::Result<()> {
        // A window can be given the handle of an earlier one.
        if process_of(self.window) != self.id {
            return Ok(());
        }
        // SAFETY: a message without anything in it, for a window that is
        // checked by Windows.
        unsafe { PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) }?;
        Ok(())
    }

    fn wait(&self, time: Duration) -> io::Result<bool> {
        let Some(process) = &self.process else {
            // The window is all there is to go by. It goes just before the end.
            thread::sleep(time);
            return Ok(process_of(self.window) != self.id);
        };
        let time = u32::try_from(time.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is open.
        match unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), time) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

/// Starts a program in its own folder, with the rights of this process. It gets
/// none of our handles: whoever reads the output of a setup through a pipe would
/// wait for its end until the program quits.
pub fn start(exe: &Path, arguments: &[OsString]) -> io::Result<()> {
    if !exe.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let line = format!("{} {}", quoted(exe), command_line(arguments));
    let mut line: Vec<_> = line.encode_utf16().chain([0]).collect();
    let folder = exe.parent().unwrap_or(exe);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: all strings are terminated and outlive the call, and the command
    // line may be changed. The two handles are valid and nobody else's; nobody
    // needs them.
    unsafe {
        CreateProcessW(
            &HSTRING::from(exe),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            &HSTRING::from(folder),
            &startup,
            &mut started,
        )?;
        drop(OwnedHandle::from_raw_handle(started.hProcess.0));
        drop(OwnedHandle::from_raw_handle(started.hThread.0));
    }
    Ok(())
}

/// None of them may have quotes in it.
pub fn command_line(arguments: &[OsString]) -> String {
    let arguments: Vec<_> = arguments
        .iter()
        .map(|argument| quoted(Path::new(argument)))
        .collect();
    arguments.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_there_is_not_started() {
        let missing = std::env::temp_dir().join("earrust-that-does-not-exist.exe");
        let error = start(&missing, &[]).expect_err("missing");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_window_that_goes_during_the_search_does_not_end_it() {
        let window = |number: usize| HWND(number as *mut _);
        // The first one is gone as soon as it was found.
        let there = std::cell::RefCell::new(vec![window(1), window(2), window(3)]);
        let after = |last: Option<HWND>| {
            let mut there = there.borrow_mut();
            let Some(last) = last else {
                return there.first().copied();
            };
            there.retain(|it| *it != window(1));
            let at = there.iter().position(|it| *it == last)?;
            there.get(at + 1).copied()
        };
        let found = all_windows(after, |it| there.borrow().contains(&it));
        assert_eq!(found, [window(1), window(2), window(3)]);
        assert!(all_windows(|_| None, |_| true).is_empty());
    }

    /// As with a copy that runs with administrator rights, if those keep us
    /// away from it.
    #[test]
    fn without_a_process_the_window_says_when_it_is_over() {
        let copy = RunningCopy {
            // Belongs to no process, like one that is gone.
            window: HWND::default(),
            id: std::process::id(),
            process: None,
            exe: None,
        };
        assert!(copy.wait(Duration::ZERO).expect("known"));
    }
}
