//! The desktop of whoever is signed in. This process can have other rights than
//! the programs there, or even be somebody else's.
//!
//! No test gets here: what the desktop starts runs outside of any sandbox.

use std::ffi::OsString;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::Duration;

use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_SHUTDOWN_IN_PROGRESS, HANDLE};
use windows::Win32::Security::{
    GetLengthSid, GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation,
    TokenUser,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoCreateInstance, IDispatch, IServiceProvider,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetShellWindow, GetSystemMetrics, SM_SHUTTINGDOWN, SW_SHOWNORMAL,
};
use windows::core::{BSTR, Interface, Result};

use super::processes::{self, command_line, process_of};
use crate::platform::shortcut::with_com_within;

/// How long the desktop has for starting a program. It can hang, and then the
/// setup must not.
const PATIENCE: Duration = Duration::from_secs(10);

/// Whether this process belongs to the user of the desktop, with whatever
/// rights. `true` if there is no desktop, whose programs we could disturb, but
/// never for an account of Windows itself: tools that distribute programs use
/// those, where there is no desktop, and no user would get to see EarRust.
pub fn is_own() -> io::Result<bool> {
    // SAFETY: only returns a value, which stands for this process.
    let own = user_of(unsafe { GetCurrentProcess() })?;
    if is_of_windows(&own) {
        return Ok(false);
    }
    // SAFETY: only asks for a window.
    let id = process_of(unsafe { GetShellWindow() });
    if id == 0 {
        return Ok(true);
    }
    match user_of_process(id) {
        Ok(user) => Ok(user == own),
        // Nobody is kept away from their own processes, and an administrator is
        // from those of others.
        Err(error) if error.code() == E_ACCESSDENIED => Ok(false),
        // It has just ended, and will be started again.
        Err(_) => Ok(true),
    }
}

/// Whether a security identifier is that of `LocalSystem` (S-1-5-18),
/// `LocalService` (S-1-5-19) or `NetworkService` (S-1-5-20).
fn is_of_windows(user: &[u8]) -> bool {
    // The revision, how many numbers follow, the authority, and one number.
    const HEAD: [u8; 8] = [1, 1, 0, 0, 0, 0, 0, 5];
    let number = user.strip_prefix(&HEAD);
    matches!(number, Some([18..=20, 0, 0, 0]))
}

fn user_of_process(id: u32) -> Result<Vec<u8>> {
    // SAFETY: a handle from here is valid and belongs to nobody else.
    let process = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id)?;
        OwnedHandle::from_raw_handle(process.0)
    };
    user_of(HANDLE(process.as_raw_handle()))
}

/// The security identifier of the user that an open process belongs to.
fn user_of(process: HANDLE) -> Result<Vec<u8>> {
    // For the structure and the longest identifier, which is 68 bytes.
    let mut buffer = [0u64; 16];
    // SAFETY: the buffer is aligned for the structure and passed with its
    // length. The identifier that the structure points to is in the buffer too.
    unsafe {
        let token = token_of(process)?;
        GetTokenInformation(
            HANDLE(token.as_raw_handle()),
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut 0,
        )?;
        let user = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let length = GetLengthSid(user) as usize;
        Ok(std::slice::from_raw_parts(user.0.cast::<u8>(), length).to_vec())
    }
}

fn token_of(process: HANDLE) -> Result<OwnedHandle> {
    let mut token = HANDLE::default();
    // SAFETY: the result goes to a variable that outlives the call, and is
    // valid and nobody else's afterwards.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
        Ok(OwnedHandle::from_raw_handle(token.0))
    }
}

/// Starts a program with the rights that programs of the user have. This process
/// can have more than that.
///
/// Fails while Windows is ending the session: the program would end with it, or
/// be shown to the user as one that stands in the way. Another program can still
/// stop the shutdown, so nobody may take the program for running then.
pub fn start(exe: &Path, arguments: &[OsString]) -> io::Result<()> {
    if cfg!(test) {
        panic!("tests must not use the real desktop");
    }
    // SAFETY: only returns a value.
    if unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0 {
        return Err(shutting_down());
    }
    if is_elevated()? {
        start_from_desktop(exe, arguments)
    } else {
        processes::start(exe, arguments)
    }
}

fn shutting_down() -> io::Error {
    io::Error::from_raw_os_error(ERROR_SHUTDOWN_IN_PROGRESS.0 as i32)
}

fn is_elevated() -> io::Result<bool> {
    let mut elevation = TOKEN_ELEVATION::default();
    let size = size_of_val(&elevation) as u32;
    // SAFETY: the result has the size that is passed with it.
    unsafe {
        let token = token_of(GetCurrentProcess())?;
        GetTokenInformation(
            HANDLE(token.as_raw_handle()),
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size,
            &mut 0,
        )?;
    }
    Ok(elevation.TokenIsElevated != 0)
}

/// Lets the desktop start a program, as if the user had double-clicked it: it
/// gets the rights of the desktop. This is the way that Microsoft describes for
/// a program with administrator rights, and unlike `explorer.exe <path>` it can
/// pass on arguments and says when there is no desktop.
///
/// Whether the program really starts is not known: that happens afterwards.
fn start_from_desktop(exe: &Path, arguments: &[OsString]) -> io::Result<()> {
    if !exe.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let folder = text(exe.parent().unwrap_or(exe));
    let (exe, arguments) = (text(exe), command_line(arguments));
    with_com_within(PATIENCE, move || {
        // SAFETY: calls with strings that outlive them, on objects of this
        // thread.
        unsafe {
            desktop()?.ShellExecute(
                &BSTR::from(&exe),
                &VARIANT::from(&*arguments),
                &VARIANT::from(&*folder),
                &VARIANT::from("open"),
                &VARIANT::from(SW_SHOWNORMAL.0),
            )
        }
    })
}

/// The part of the desktop that starts programs. It lives in the process of the
/// desktop. For a thread that is ready for COM.
fn desktop() -> Result<IShellDispatch2> {
    // SAFETY: only calls on objects of this thread.
    unsafe {
        // Otherwise Windows would start a desktop for this, with our rights.
        if GetShellWindow().is_invalid() {
            return Err(io::Error::from(io::ErrorKind::NotFound).into());
        }
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let nowhere = VARIANT::default();
        let desktop =
            windows.FindWindowSW(&nowhere, &nowhere, SWC_DESKTOP, &mut 0, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let view: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        let view: IShellFolderViewDual = view.cast()?;
        view.Application()?.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::Reason;

    #[test]
    fn users_are_told_apart_by_their_identifier() {
        // SAFETY: only returns a value.
        let own = user_of(unsafe { GetCurrentProcess() }).expect("known");
        let same = user_of_process(std::process::id()).expect("known");
        assert_eq!(own, same);
        // Its first two numbers: the revision, and how many parts follow a
        // head of eight bytes.
        assert_eq!(own[0], 1);
        assert_eq!(own.len(), 8 + own[1] as usize * 4);
        // The process that has always the id 4 is nobody's.
        assert_ne!(user_of_process(4).ok(), Some(own));
    }

    #[test]
    fn the_accounts_of_windows_itself_are_nobodys() {
        let identifier = |numbers: &[u32]| {
            let mut bytes = vec![1, numbers.len() as u8, 0, 0, 0, 0, 0, 5];
            bytes.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
            bytes
        };
        for number in [18, 19, 20] {
            assert!(is_of_windows(&identifier(&[number])), "{number}");
        }
        // A user, a group, and what is not one at all.
        assert!(!is_of_windows(&identifier(&[21, 1, 2, 3, 1001])));
        assert!(!is_of_windows(&identifier(&[18, 1])));
        assert!(!is_of_windows(&identifier(&[11])));
        assert!(!is_of_windows(&identifier(&[18 + 256])));
        assert!(!is_of_windows(&[]));
    }

    #[test]
    fn the_end_of_the_session_has_a_code_that_the_window_can_show() {
        let reason = Reason::from(shutting_down());
        assert!(
            matches!(
                reason,
                Reason::Other {
                    code: Some(1115),
                    ..
                }
            ),
            "{reason:?}"
        );
    }

    #[test]
    #[should_panic(expected = "tests must not use the real desktop")]
    fn no_test_starts_anything_from_the_desktop() {
        let _ = start(Path::new("earrust-that-does-not-exist.exe"), &[]);
    }
}
