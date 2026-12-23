//! What a new version does once it has come up.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use super::files::{Disk, Files};
use super::lock::Lock;
use super::names::{Names, is_file};

const PATIENCE: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(250);

/// Deletes what earlier updates left next to `exe`, previous versions included.
/// Call this at every start, but only once the program has come up: until then
/// a previous version may be the only one that works. Use a thread: files that
/// are still in use are tried again for a few seconds.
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
