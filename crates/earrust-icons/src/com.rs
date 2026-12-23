//! COM lifetime and string helpers.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::core::PWSTR;

/// Makes COM usable on the current thread for as long as it lives.
///
/// A thread that is already an STA stays one (`RPC_E_CHANGED_MODE`), which is
/// fine: everything this crate uses works in both apartment types. Every COM
/// object created after this guard must be dropped before it.
pub(crate) struct ComGuard {
    must_uninitialize: bool,
}

impl ComGuard {
    pub(crate) fn new() -> Self {
        // S_OK and S_FALSE both have to be balanced; a failure must not be.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self { must_uninitialize: result.is_ok() }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.must_uninitialize {
            unsafe { CoUninitialize() };
        }
    }
}

/// Copies a string COM allocated with `CoTaskMemAlloc` and frees the memory.
/// `None` when it is null or blank.
///
/// # Safety
/// `p` must be null or an owned, null-terminated `CoTaskMemAlloc` string.
pub(crate) unsafe fn take_pwstr(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let text = unsafe {
        let text = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.as_ptr().cast()));
        text
    };
    (!text.trim().is_empty()).then_some(text)
}

/// Converts a Rust string to null-terminated UTF-16.
pub(crate) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Converts a path to null-terminated UTF-16 without any lossy step.
pub(crate) fn path_to_wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// Text of a fixed buffer up to its first null.
pub(crate) fn from_wide_buffer(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
