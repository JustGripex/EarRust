//! Running copies of EarRust: finding them, asking them to quit, and starting
//! one.

use std::ffi::OsString;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoCreateInstance, IDispatch, IServiceProvider,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    WaitForSingleObject,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetShellWindow, GetWindowThreadProcessId, PostMessageW, SW_SHOWNORMAL, WM_CLOSE,
};
use windows::core::{BSTR, HRESULT, HSTRING, Interface, PCWSTR, PWSTR};

use super::sandbox::{is_same_place, resolved};
use crate::platform::shortcut::with_com;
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

/// Every process of this desktop that has a window of `class`. One that is at a
/// place in `known`, however that is written, gets its path from there: Windows
/// only knows where a program really is, not the way it was started.
pub fn find(class: &HSTRING, known: &[PathBuf]) -> Vec<RunningCopy> {
    let mut copies: Vec<RunningCopy> = Vec::new();
    let mut last = None;
    // SAFETY: the class is a terminated string. A window that is gone
    // meanwhile only ends the search.
    while let Ok(window) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } {
        last = Some(window);
        let id = process_of(window);
        if id == 0 || copies.iter().any(|copy| copy.id == id) {
            continue;
        }
        if let Some(mut copy) = RunningCopy::open(window, id) {
            if let Some(exe) = &mut copy.exe
                && let Some(known) = known.iter().find(|known| is_same_place(known, exe))
            {
                exe.clone_from(known);
            }
            copies.push(copy);
        }
    }
    copies
}

/// 0 if the window is gone.
fn process_of(window: HWND) -> u32 {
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
            // Nobody can tell, so it is taken for running.
            thread::sleep(time);
            return Ok(false);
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

/// Starts a program in its own folder, with the rights that programs of the
/// user have. This process can have more than that.
pub fn start(exe: &Path, arguments: &[OsString]) -> io::Result<()> {
    if !exe.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    if is_elevated()? {
        return start_from_desktop(exe, arguments);
    }
    Command::new(exe)
        .args(arguments)
        .current_dir(exe.parent().unwrap_or(exe))
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

fn is_elevated() -> io::Result<bool> {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let size = size_of_val(&elevation) as u32;
    // SAFETY: the token is closed once it was used, and the result has the size
    // that is passed with it.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = OwnedHandle::from_raw_handle(token.0);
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
    let folder = exe.parent().unwrap_or(exe);
    let arguments: Vec<_> = arguments
        .iter()
        .map(|argument| quoted(Path::new(argument)))
        .collect();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let (exe, folder, arguments) = (text(exe), text(folder), arguments.join(" "));
    with_com(move || {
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
fn desktop() -> windows::core::Result<IShellDispatch2> {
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

    /// As far as this can go without starting something: programs that the
    /// desktop starts are noted in the registry of the user.
    #[test]
    fn the_desktop_can_be_asked_to_start_something() {
        // SAFETY: only asks for a window.
        if unsafe { GetShellWindow() }.is_invalid() {
            eprintln!("skipped, there is no desktop here");
            return;
        }
        with_com(|| desktop().map(drop)).expect("the desktop");
    }

    #[test]
    fn what_is_not_there_is_not_started() {
        let missing = std::env::temp_dir().join("earrust-that-does-not-exist.exe");
        let error = start(&missing, &[]).expect_err("missing");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
