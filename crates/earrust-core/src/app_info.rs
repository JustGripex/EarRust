//! Resolves an app's path and display name from a process id.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{PCWSTR, PWSTR};

use crate::com::to_wide;

/// Path of the process executable. May be `None` for protected processes.
pub(crate) fn process_image_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        result.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// The `FileDescription` field of the file's version resource (e.g. "Google Chrome").
pub(crate) fn file_description(path: &Path) -> Option<String> {
    let wide_path = to_wide(path.to_str()?);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide_path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(wide_path.as_ptr()), None, size, block.as_mut_ptr().cast()).ok()?;

        // Find the resource's language/codepage pair; fall back to US English + Unicode.
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let translation = to_wide("\\VarFileInfo\\Translation");
        let (lang, codepage) = if VerQueryValueW(block.as_ptr().cast(), PCWSTR(translation.as_ptr()), &mut ptr, &mut len)
            .as_bool()
            && len >= 4
            && !ptr.is_null()
        {
            let pair = std::slice::from_raw_parts(ptr.cast::<u16>(), 2);
            (pair[0], pair[1])
        } else {
            (0x0409, 0x04B0)
        };

        let key = to_wide(&format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription"));
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(block.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool()
            || ptr.is_null()
            || len == 0
        {
            return None;
        }
        let chars = std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize);
        let text = String::from_utf16_lossy(chars);
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_owned())
    }
}

/// Resolves indirect resource strings of the form `@dll,-id`; returns plain strings unchanged.
pub(crate) fn resolve_indirect_string(text: &str) -> String {
    if !text.starts_with('@') {
        return text.to_owned();
    }
    let source = to_wide(text);
    let mut out = [0u16; 512];
    unsafe {
        if SHLoadIndirectString(PCWSTR(source.as_ptr()), &mut out, None).is_err() {
            return String::new();
        }
    }
    let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
    String::from_utf16_lossy(&out[..end])
}

/// Picks the name to show for a session: the session's own name, else the file
/// description, else the executable's file name.
pub(crate) fn choose_display_name(session_name: &str, exe_path: Option<&Path>, pid: u32) -> String {
    let session_name = resolve_indirect_string(session_name);
    if !session_name.trim().is_empty() {
        return session_name;
    }
    if let Some(path) = exe_path {
        if let Some(description) = file_description(path) {
            return description;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            return stem.to_owned();
        }
    }
    format!("PID {pid}")
}
