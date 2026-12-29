//! Lets the thread of a booster run as Windows runs threads that play audio.
//!
//! The thread hands the device 20 ms of sound at a time. At the priority of
//! any other thread it comes too late for that when the computer is busy, and
//! what is boosted crackles. The scheduler for multimedia of Windows, MMCSS,
//! knows a task named "Audio" for exactly such threads.

use std::marker::PhantomData;
use std::sync::OnceLock;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{PCWSTR, s, w};

/// `AvSetMmThreadCharacteristicsW` of `avrt.dll`. Returns null when it fails.
type Claim = unsafe extern "system" fn(task: PCWSTR, index: *mut u32) -> HANDLE;
/// `AvRevertMmThreadCharacteristics` of `avrt.dll`. Returns a `BOOL`.
type Revert = unsafe extern "system" fn(task: HANDLE) -> i32;

/// Looks both functions up when they are first needed, instead of linking to
/// them, for the reason given at `activate` in `capture.rs`: linked,
/// `avrt.dll` would be one more DLL that the program needs before it starts,
/// and the program keeps that list short on purpose. Here the DLL comes from
/// the system folder and nowhere else, and only once an app is boosted.
fn functions() -> Option<(Claim, Revert)> {
    static FOUND: OnceLock<Option<(Claim, Revert)>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        // SAFETY: the names are constant strings that end in a zero, and both
        // functions have had these signatures since Windows Vista. The module
        // is never freed, so the addresses stay valid.
        unsafe {
            let module = LoadLibraryExW(w!("avrt.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let claim = GetProcAddress(module, s!("AvSetMmThreadCharacteristicsW"))?;
            let revert = GetProcAddress(module, s!("AvRevertMmThreadCharacteristics"))?;
            Some((
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Claim>(claim),
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Revert>(revert),
            ))
        }
    })
}

/// The thread that made this value is scheduled as an audio thread for as long
/// as the value lives.
pub(crate) struct AudioPriority {
    task: HANDLE,
    revert: Revert,
    /// What was claimed belongs to one thread, which also has to give it back.
    _thread: PhantomData<*const ()>,
}

impl AudioPriority {
    /// Asks for the calling thread. `None` when Windows does not grant it,
    /// which is no failure: the thread then runs as every other thread does,
    /// and sounds the same as long as the computer has time for it.
    pub(crate) fn claim() -> Option<Self> {
        let (claim, revert) = functions()?;
        let mut index = 0;
        // SAFETY: the name is a constant string that ends in a zero, and the
        // index is valid for the write that the function makes.
        let task = unsafe { claim(w!("Audio"), &mut index) };
        (!task.0.is_null()).then_some(Self {
            task,
            revert,
            _thread: PhantomData,
        })
    }
}

impl Drop for AudioPriority {
    fn drop(&mut self) {
        // SAFETY: the handle came from the claim, on this very thread since
        // the value cannot leave it, and is given back once. Should that
        // fail, the thread is about to end anyway.
        unsafe { (self.revert)(self.task) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_functions_are_found_in_the_system_folder() {
        assert!(functions().is_some());
    }

    #[test]
    fn a_thread_can_claim_the_priority_and_give_it_back() {
        // On a thread of its own, so that no other test runs with it. Only
        // the scheduling of that thread changes: no sound, no device.
        let claimed = std::thread::spawn(|| {
            let priority = AudioPriority::claim();
            let granted = priority.is_some();
            drop(priority);
            // A second time after giving it back, as the next booster would.
            (granted, AudioPriority::claim().is_some())
        })
        .join()
        .expect("neither call brings the thread down");
        // Whether Windows grants it depends on its multimedia service; it
        // must only do the same both times.
        assert_eq!(claimed.0, claimed.1);
    }
}
