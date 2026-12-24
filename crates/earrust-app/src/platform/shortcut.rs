//! Shortcuts, the `.lnk` files of the start menu.

use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::thread;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, Result};

/// Creates a shortcut to a program, without arguments. Replaces one that is
/// there; its folder has to exist.
pub fn create(file: &Path, program: &Path) -> io::Result<()> {
    with_com(|| {
        let link = new_link()?;
        // SAFETY: calls with terminated strings on objects of this thread.
        unsafe {
            link.SetPath(&HSTRING::from(program))?;
            let folder = program.parent().unwrap_or(program);
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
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

/// Does something with COM on a thread of its own. What mode that of the caller
/// is in, if in any, is not ours to decide.
pub fn with_com<T: Send>(task: impl FnOnce() -> Result<T> + Send) -> io::Result<T> {
    let on_thread = || {
        // SAFETY: undone below, on the same thread, after everything that was
        // created by the task is gone.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()? };
        let result = task();
        // SAFETY: belongs to the call above.
        unsafe { CoUninitialize() };
        result
    };
    let result = thread::scope(|scope| {
        // Without the builder it is a panic if there can be no more threads.
        let thread = thread::Builder::new().spawn_scoped(scope, on_thread)?;
        io::Result::Ok(thread.join())
    })?;
    match result {
        Ok(result) => Ok(result?),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
