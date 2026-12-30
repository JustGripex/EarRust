//! Which engine may hold sessions at a marker and put right those that were
//! left at one.
//!
//! An engine that manages the boost holds the sessions of a boosted app at a
//! marker, a level nobody hears, while its booster plays them a million times
//! as loud. And it gives every session its level back that it finds at a
//! marker without playing it. A second such engine in another process would
//! take the sessions that the first one holds there for left behind and give
//! them their level, under a booster that still multiplies by a million; the
//! first would turn them down again, and so on without end. That is not
//! far-fetched: during an update the old and the new EarRust run side by side
//! for a moment.
//!
//! So only one engine per logon session does any of it, the one that holds a
//! mutex with a fixed name. The others wait and work like an engine that was
//! never told about the boost. When the owner ends, however it ends, Windows
//! hands the mutex to the next one that asks.

use std::marker::PhantomData;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::PCWSTR;

use crate::com::to_wide;

/// Must stay the same in every version: with another name an old and a new
/// EarRust would each believe to be alone. `Local\` keeps it to one logon
/// session, which is as far as audio sessions reach.
const NAME: &str = r"Local\EarRust.Boost";

/// The claim of one engine. It belongs to the thread that made it, because
/// Windows ties a mutex to the thread that got it.
pub(crate) struct Ownership {
    mutex: OwnedHandle,
    owned: bool,
    /// Keeps the claim on its thread.
    thread: PhantomData<*const ()>,
}

impl Ownership {
    pub(crate) fn new() -> windows::core::Result<Self> {
        Self::named(NAME)
    }

    fn named(name: &str) -> windows::core::Result<Self> {
        let name = to_wide(name);
        // SAFETY: the name is null-terminated and outlives the call. The
        // handle is new, also when the mutex exists already, and owned by
        // nobody else.
        let mutex = unsafe { OwnedHandle::from_raw_handle(CreateMutexW(None, false, PCWSTR(name.as_ptr()))?.0) };
        Ok(Self { mutex, owned: false, thread: PhantomData })
    }

    /// Whether this engine is the owner, which it tries to become without
    /// waiting. Once it is, it stays so until it is dropped.
    pub(crate) fn acquire(&mut self) -> bool {
        if !self.owned {
            // SAFETY: the handle is owned by `self` and valid.
            let waited = unsafe { WaitForSingleObject(HANDLE(self.mutex.as_raw_handle()), 0) };
            // Abandoned: the owner before us ended without letting go, as a
            // process does that is ended from outside. The mutex is ours then.
            self.owned = waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED;
        }
        self.owned
    }
}

impl Drop for Ownership {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: the handle is owned by `self` and valid, and this is the
            // thread that got the mutex. Should letting go fail, closing the
            // handle and the end of the thread still free it.
            let _ = unsafe { ReleaseMutex(HANDLE(self.mutex.as_raw_handle())) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name no other test and no running EarRust uses.
    fn name(test: &str) -> String {
        format!(r"Local\EarRust.Boost.test.{}.{test}", std::process::id())
    }

    /// What another engine, which is another thread at least, gets.
    fn elsewhere(name: &str) -> bool {
        let name = name.to_owned();
        std::thread::spawn(move || Ownership::named(&name).unwrap().acquire()).join().unwrap()
    }

    #[test]
    fn only_one_engine_owns_the_boost_at_a_time() {
        let name = name("one");
        let mut first = Ownership::named(&name).unwrap();
        assert!(first.acquire());
        assert!(first.acquire(), "it stays the owner");
        assert!(!elsewhere(&name));
        assert!(!elsewhere(&name), "asking does not change it");

        drop(first);
        assert!(elsewhere(&name), "free again");
        // The other engine let go when it was dropped.
        assert!(Ownership::named(&name).unwrap().acquire());
    }

    #[test]
    fn an_engine_that_never_asked_keeps_nobody_out() {
        let name = name("idle");
        let idle = Ownership::named(&name).unwrap();
        assert!(elsewhere(&name));
        drop(idle);
        assert!(elsewhere(&name));
    }

    #[test]
    fn the_boost_of_an_owner_that_died_goes_to_the_next() {
        let name = name("dead");
        // Kept open, as Windows does for a mutex while anybody still has it.
        let mut next = Ownership::named(&name).unwrap();
        let died = {
            let name = name.clone();
            std::thread::spawn(move || {
                let mut owner = Ownership::named(&name).unwrap();
                let owned = owner.acquire();
                // Ends without letting go.
                std::mem::forget(owner);
                owned
            })
        };
        assert!(died.join().unwrap());
        assert!(next.acquire());
        assert!(!elsewhere(&name));
    }
}
