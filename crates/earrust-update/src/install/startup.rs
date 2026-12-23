//! What a new version does when it starts.

use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::files::{Disk, Files};
use super::launch;
use super::lock::Lock;
use super::names::{Names, is_file};

const PATIENCE: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(250);

/// Tells the old version, whose process id came with [`HANDOVER_FLAG`], that
/// this one is running, and waits until it has ended or `timeout` is over. Call
/// this before the single-instance check. Returns at once when `pid` is not a
/// process that is waiting for its successor.
///
/// [`HANDOVER_FLAG`]: super::HANDOVER_FLAG
pub fn await_predecessor(pid: u32, timeout: Duration) {
    // Opened before reporting in: the old process may end right after that, and
    // Windows may give its id to another one.
    // SAFETY: plain values; the returned handle is not owned by anybody else.
    let parent = unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE, false, pid)
            .map(|process| OwnedHandle::from_raw_handle(process.0))
    };
    if !launch::report_in(pid) {
        return;
    }
    if let Ok(parent) = parent {
        // SAFETY: the handle is open and may be waited for.
        unsafe { WaitForSingleObject(launch::handle(&parent), launch::millis(timeout)) };
    }
}

/// Deletes what earlier updates left next to `exe`. Call this at every start,
/// on a background thread: a previous version that is still exiting is waited
/// for, up to a few seconds.
pub fn clean_up(exe: &Path) {
    if let Ok(names) = Names::of(exe) {
        clean_up_within(&Disk, &names, PATIENCE);
    }
}

pub(super) fn clean_up_within(files: &dyn Files, names: &Names, patience: Duration) {
    let deadline = Instant::now() + patience;
    // A lock file without an owner is a leftover too; taking it deletes it.
    while names.leftovers().next().is_some() || is_file(&names.lock) {
        // Released during the pauses, so that an update need not wait for them.
        let Ok(lock) = Lock::acquire(names) else {
            return;
        };
        // Without the program, the leftovers may be all there is of it.
        if !is_file(&names.exe) {
            return;
        }
        for path in names.leftovers() {
            let _ = files.remove(&path);
        }
        drop(lock);
        if names.leftovers().next().is_none() || Instant::now() >= deadline {
            return;
        }
        thread::sleep(PAUSE);
    }
}
