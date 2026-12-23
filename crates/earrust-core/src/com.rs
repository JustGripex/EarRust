//! COM lifetime and string helpers.

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::core::{PCWSTR, PWSTR};

/// Initializes the current thread as MTA and uninitializes it on drop.
/// Every COM object created after this guard must be dropped before it.
pub(crate) struct ComGuard;

impl ComGuard {
    pub(crate) fn new() -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

/// Copies a string COM allocated with `CoTaskMemAlloc` and frees the memory.
pub(crate) unsafe fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let s = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.as_ptr().cast()));
        s
    }
}

/// Copies a string lent to a callback; `None` when it is null.
pub(crate) unsafe fn copy_pcwstr(p: &PCWSTR) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(String::from_utf16_lossy(unsafe { p.as_wide() }))
    }
}

/// Converts a Rust string to null-terminated UTF-16.
pub(crate) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
