//! Finds the executable behind a process id and the name in its version info.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
use windows::core::{PCWSTR, PWSTR, w};

use crate::com::{from_wide_buffer, path_to_wide, to_wide};

/// Browser engine processes that play audio on behalf of the app that started
/// them and mean nothing to the user themselves.
const ENGINE_HELPERS: [&str; 3] = ["msedgewebview2.exe", "QtWebEngineProcess.exe", "CefSharp.BrowserSubprocess.exe"];

/// Parents that only launch processes for others; never the app itself.
const LAUNCHERS: [&str; 3] = ["svchost.exe", "services.exe", "wininit.exe"];

/// Owns the windows of UWP apps, which run in processes of their own.
const FRAME_HOST: &str = "ApplicationFrameHost.exe";

/// Owned kernel handle.
pub(crate) struct Handle(HANDLE);

impl Handle {
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Opens a process for basic queries. `None` for the idle process, for ended
/// processes and when access is denied.
pub(crate) fn open_process(pid: u32) -> Option<Handle> {
    if pid == 0 {
        return None;
    }
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok().map(Handle)
}

fn image_path(process: &Handle) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 32 * 1024];
    let mut len = buffer.len() as u32;
    unsafe { QueryFullProcessImageNameW(process.raw(), PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len) }
        .ok()?;
    let path = String::from_utf16(buffer.get(..len as usize)?).ok()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The program whose identity should be shown.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Target {
    /// `None` when the process is gone, protected or replaced by another one.
    pub pid: Option<u32>,
    pub exe_path: Option<PathBuf>,
}

/// Works out which program a process id and an optional known path stand for.
pub(crate) fn resolve_target(pid: u32, known_path: Option<&Path>) -> Target {
    let known_path = known_path.filter(|path| !path.as_os_str().is_empty());
    let actual = open_process(pid).and_then(|process| image_path(&process));
    let target = match (actual, known_path) {
        (Some(actual), Some(known)) if !same_file_name(&actual, known) => {
            // Windows reused the id for an unrelated program.
            return Target { pid: None, exe_path: Some(known.to_owned()) };
        }
        (Some(actual), _) => Target { pid: Some(pid), exe_path: Some(actual) },
        (None, known) => return Target { pid: None, exe_path: known.map(Path::to_owned) },
    };

    let real_pid = if has_name(target.exe_path.as_deref(), &ENGINE_HELPERS) {
        parent_app(pid)
    } else if has_name(target.exe_path.as_deref(), &[FRAME_HOST]) {
        framed_app(pid)
    } else {
        None
    };
    let real_app = real_pid.and_then(|pid| {
        let exe_path = image_path(&open_process(pid)?)?;
        Some(Target { pid: Some(pid), exe_path: Some(exe_path) })
    });
    real_app.unwrap_or(target)
}

fn same_file_name(a: &Path, b: &Path) -> bool {
    match (a.file_name(), b.file_name()) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

fn has_name(path: Option<&Path>, names: &[&str]) -> bool {
    path.and_then(Path::file_name).is_some_and(|name| names.iter().any(|n| name.eq_ignore_ascii_case(n)))
}

/// Whether a process is a browser engine helper of some other app.
pub(crate) fn is_engine_helper(path: &Path) -> bool {
    has_name(Some(path), &ENGINE_HELPERS)
}

/// Nearest ancestor of an engine helper that is not a helper itself.
fn parent_app(pid: u32) -> Option<u32> {
    const MAX_DEPTH: usize = 8;
    let processes = running_processes()?;
    let mut child = pid;
    for _ in 0..MAX_DEPTH {
        let parent = processes.get(&child)?.parent;
        // A "parent" younger than its child merely reuses the real one's id.
        if creation_time(parent)? > creation_time(child)? {
            return None;
        }
        let name = Path::new(&processes.get(&parent)?.name);
        if has_name(Some(name), &LAUNCHERS) {
            return None;
        }
        if !is_engine_helper(name) {
            return Some(parent);
        }
        child = parent;
    }
    None
}

fn creation_time(pid: u32) -> Option<u64> {
    let process = open_process(pid)?;
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    unsafe { GetProcessTimes(process.raw(), created, exited, kernel, user) }.ok()?;
    Some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

struct RunningProcess {
    parent: u32,
    name: String,
}

fn running_processes() -> Option<HashMap<u32, RunningProcess>> {
    let snapshot = Handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?);
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut processes = HashMap::new();
    let mut next = unsafe { Process32FirstW(snapshot.raw(), &mut entry) };
    while next.is_ok() {
        let process = RunningProcess { parent: entry.th32ParentProcessID, name: from_wide_buffer(&entry.szExeFile) };
        processes.insert(entry.th32ProcessID, process);
        next = unsafe { Process32NextW(snapshot.raw(), &mut entry) };
    }
    Some(processes)
}

/// The UWP app shown in the windows of a frame host. One host serves every UWP
/// app of the session, so there is only an answer while it frames a single one.
fn framed_app(host_pid: u32) -> Option<u32> {
    let window_pid = |window: HWND| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        pid
    };

    let mut app = None;
    let mut frame = None;
    while let Ok(window) = unsafe { FindWindowExW(None, frame, w!("ApplicationFrameWindow"), PCWSTR::null()) } {
        frame = Some(window);
        if window_pid(window) != host_pid {
            continue;
        }
        let content = unsafe { FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()) };
        let Ok(content) = content else { continue };
        let pid = window_pid(content);
        if pid == 0 || pid == host_pid {
            continue;
        }
        if app.is_some_and(|known| known != pid) {
            return None;
        }
        app = Some(pid);
    }
    app
}

/// Name to show for a Win32 executable: its description, else its file stem.
pub(crate) fn exe_display_name(path: &Path) -> Option<String> {
    file_description(path).or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))
}

/// The `FileDescription` field of the file's version resource.
fn file_description(path: &Path) -> Option<String> {
    let wide = path_to_wide(path);
    let path = PCWSTR(wide.as_ptr());
    let block = unsafe {
        let len = GetFileVersionInfoSizeW(path, None);
        if len == 0 {
            return None;
        }
        let mut block = vec![0u8; len as usize];
        GetFileVersionInfoW(path, None, len, block.as_mut_ptr().cast()).ok()?;
        block
    };

    // Language and code page pairs, then US English in Unicode as a guess for
    // files that do not declare any.
    let mut languages: Vec<(u16, u16)> = version_value(&block, r"\VarFileInfo\Translation")
        .map(|(value, len)| {
            // For this binary value the length is in bytes; each pair takes 4.
            let words = unsafe { std::slice::from_raw_parts(value.cast::<u16>(), len / 4 * 2) };
            words.as_chunks::<2>().0.iter().map(|pair| (pair[0], pair[1])).collect()
        })
        .unwrap_or_default();
    languages.push((0x0409, 0x04B0));

    languages.into_iter().find_map(|(language, code_page)| {
        let key = format!(r"\StringFileInfo\{language:04x}{code_page:04x}\FileDescription");
        let (value, len) = version_value(&block, &key)?;
        // For text the length is in characters.
        let text = from_wide_buffer(unsafe { std::slice::from_raw_parts(value.cast::<u16>(), len) });
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    })
}

/// Pointer into `block` to a version value, and its length in the unit that
/// kind of value uses.
fn version_value(block: &[u8], key: &str) -> Option<(*const c_void, usize)> {
    let key = to_wide(key);
    let mut value = std::ptr::null_mut();
    let mut len = 0u32;
    let found = unsafe { VerQueryValueW(block.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut value, &mut len) };
    (found.as_bool() && !value.is_null() && len > 0).then_some((value.cast_const(), len as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process_resolves_to_its_executable() {
        let exe = std::env::current_exe().expect("test executable path");
        let pid = std::process::id();
        let target = resolve_target(pid, None);
        assert_eq!(target.pid, Some(pid));
        assert!(target.exe_path.is_some_and(|path| same_file_name(&path, &exe)));
    }

    #[test]
    fn recycled_process_id_keeps_the_known_path() {
        let known = PathBuf::from(r"C:\Games\other.exe");
        let target = resolve_target(std::process::id(), Some(&known));
        assert_eq!(target, Target { pid: None, exe_path: Some(known) });
    }

    #[test]
    fn system_executable_has_a_description() {
        let root = std::env::var("SystemRoot").expect("SystemRoot is always set on Windows");
        let path = PathBuf::from(root).join(r"system32\notepad.exe");
        assert!(file_description(&path).is_some());
        assert_eq!(exe_display_name(Path::new(r"C:\no\such-app.exe")), Some("such-app".to_owned()));
    }
}
