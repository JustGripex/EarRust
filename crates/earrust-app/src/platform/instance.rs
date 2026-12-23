//! Single instance: the first process owns a named mutex; later ones ask it
//! to show its flyout and exit.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{PCWSTR, w};

/// The names an instance goes by.
#[derive(Clone, Copy)]
pub struct Identity {
    mutex: PCWSTR,
    /// Class of the window that receives messages.
    pub window_class: PCWSTR,
}

impl Identity {
    /// Trying something out during development must neither wake nor block
    /// the instance the user is working with.
    pub fn of(development: bool) -> Self {
        if development {
            Self {
                mutex: w!("Local\\EarRust.Development"),
                window_class: w!("EarRust.Development.Tray"),
            }
        } else {
            Self {
                mutex: w!("Local\\EarRust.SingleInstance"),
                window_class: w!("EarRust.Tray"),
            }
        }
    }
}

/// Proof of being the only instance; released on drop.
pub struct InstanceGuard(HANDLE);

impl InstanceGuard {
    /// `None` when another instance is already running in this session.
    pub fn acquire(identity: Identity) -> Option<Self> {
        unsafe {
            let handle = CreateMutexW(None, false, identity.mutex).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Self(handle))
        }
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
