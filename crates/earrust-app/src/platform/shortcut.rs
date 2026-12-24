//! Shortcuts, the `.lnk` files of the start menu.

use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, Result};

/// Creates a shortcut to a program. `arguments` are its command line, usually
/// empty. Replaces one that is there; its folder has to exist.
pub fn create(file: &Path, program: &Path, arguments: &str) -> io::Result<()> {
    with_com(|| {
        let link = new_link()?;
        // SAFETY: calls with terminated strings on objects of this thread.
        unsafe {
            link.SetPath(&HSTRING::from(program))?;
            let folder = program.parent().unwrap_or(program);
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
            if !arguments.is_empty() {
                link.SetArguments(&HSTRING::from(arguments))?;
            }
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(file), true)
        }
    })
}

/// The path that a shortcut leads to, as it is written in it: neither the
/// target nor its folder has to exist. Empty if it is none to a file.
pub fn target(file: &Path) -> io::Result<PathBuf> {
    with_com(|| {
        let link = new_link()?;
        let mut path = [0; 1024];
        // SAFETY: as above; the buffer is passed with its length, and the
        // details of the target are optional.
        unsafe {
            link.cast::<IPersistFile>()?
                .Load(&HSTRING::from(file), STGM_READ)?;
            link.GetPath(&mut path, std::ptr::null_mut(), 0)?;
        }
        let length = path.iter().position(|unit| *unit == 0);
        let path = &path[..length.unwrap_or(path.len())];
        Ok(std::ffi::OsString::from_wide(path).into())
    })
}

fn new_link() -> Result<IShellLinkW> {
    // SAFETY: COM is ready on this thread, see `with_com`.
    unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
}

/// Does something with COM on a thread that is made for it.
fn with_com_here<T>(task: impl FnOnce() -> Result<T>) -> Result<T> {
    // SAFETY: undone below, on the same thread, after everything that was
    // created by the task is gone.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()? };
    let result = task();
    // SAFETY: belongs to the call above.
    unsafe { CoUninitialize() };
    result
}

/// Like [`with_com`], but for calls to another process, which may not answer:
/// gives up after `patience`. What was begun can still happen then.
pub fn with_com_within<T: Send + 'static>(
    patience: Duration,
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> io::Result<T> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new().spawn(move || {
        let _ = sender.send(with_com_here(task));
    })?;
    match receiver.recv_timeout(patience) {
        Ok(result) => Ok(result?),
        Err(RecvTimeoutError::Timeout) => Err(io::Error::from_raw_os_error(ERROR_TIMEOUT.0 as i32)),
        Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("the task has panicked")),
    }
}

/// Does something with COM on a thread of its own. What mode that of the caller
/// is in, if in any, is not ours to decide.
pub fn with_com<T: Send>(task: impl FnOnce() -> Result<T> + Send) -> io::Result<T> {
    let result = thread::scope(|scope| {
        // Without the builder it is a panic if there can be no more threads.
        let thread = thread::Builder::new().spawn_scoped(scope, || with_com_here(task))?;
        io::Result::Ok(thread.join())
    })?;
    match result {
        Ok(result) => Ok(result?),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_does_not_answer_is_not_waited_for() {
        let soon = Duration::from_millis(20);
        let never = with_com_within(soon, || {
            thread::sleep(Duration::from_secs(1));
            Ok(())
        });
        let code = never.expect_err("too late").raw_os_error();
        assert_eq!(code, Some(ERROR_TIMEOUT.0 as i32));
        let answer = with_com_within(Duration::from_secs(20), || Ok(7));
        assert_eq!(answer.expect("in time"), 7);
    }
}
