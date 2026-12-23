//! Icons and display names for apps that play audio.
//!
//! Turns a process id, an executable or a Windows icon resource into plain
//! data: an [`AppIcon`] of straight-alpha RGBA pixels and a human-readable
//! name. Nothing here depends on a GUI toolkit.
//!
//! # Threading
//!
//! Every function is synchronous and touches the disk, so call them from a
//! worker thread. They are free of shared state and may run in parallel. The
//! calling thread may have initialized COM as an STA, as an MTA or not at all;
//! its COM state is the same after the call as before it. A worker that makes
//! many calls runs faster if it initializes COM once itself, because otherwise
//! each call sets COM up and tears it down again.
//!
//! Nothing is cached. No function panics or reports an error in detail: a
//! missing file, a protected process or a broken resource just yields `None`.

#![cfg(windows)]

mod com;
mod dib;
mod frames;
mod logo;
mod manifest;
mod package;
mod pixels;
mod process;
mod resource;
mod shell;
mod spec;
mod wic;

use std::path::Path;

pub use logo::{LogoForm, LogoVariant, rank_logo_variants};
pub use pixels::{AppIcon, bgra_to_rgba, looks_premultiplied, unpremultiply};
pub use spec::{IconSpec, expand_env_vars};

use com::ComGuard;

/// Largest icon size served; bigger requests are clamped to it.
pub const MAX_ICON_SIZE: u32 = 1024;

/// What to show for a process. The default value means "nothing is known".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessApp {
    /// Localized package display name, version-info `FileDescription`, or the
    /// executable's file stem, in that order of preference.
    pub display_name: Option<String>,
    /// Square icon of the requested size.
    pub icon: Option<AppIcon>,
    /// Whether the name and icon come from an MSIX/UWP package.
    pub is_packaged: bool,
}

/// Icon of a Win32 executable at the requested pixel size.
///
/// The result is always `size_px` × `size_px` (clamped to [`MAX_ICON_SIZE`]);
/// the caller multiplies by the DPI scale. The closest native frame is used
/// and scaled down; it is scaled up only when the file has nothing larger.
/// A file without icon resources gets the generic icon the shell shows for it.
/// `None` when the file does not exist, cannot be read, or `size_px` is 0.
pub fn icon_for_exe(path: &Path, size_px: u32) -> Option<AppIcon> {
    let size = clamp_size(size_px)?;
    if !path.is_file() {
        return None;
    }
    let _com = ComGuard::new();
    exe_icon(path, size)
}

/// Icon from a Windows resource spec such as
/// `%SystemRoot%\system32\mmres.dll,-3010` or `C:\x\y.dll,2`.
///
/// A negative number is a resource id, a non-negative one an index; environment
/// variables are expanded. See [`IconSpec::parse`] for the accepted forms.
/// `.ico` files work as well. `None` when the file or that exact icon does not
/// exist, so the caller can draw its own fallback.
pub fn icon_from_resource(spec: &str, size_px: u32) -> Option<AppIcon> {
    let size = clamp_size(size_px)?;
    let spec = IconSpec::parse(spec)?;
    let _com = ComGuard::new();
    let image = resource::load_icon(Path::new(&spec.path), spec.index, size)?;
    Some(pixels::fit_to_square(&image, size))
}

/// Best identity for a process.
///
/// For packaged (MSIX/UWP/Store) apps this is the package's display name and
/// logo asset; otherwise the exe icon and its version-info `FileDescription`.
/// `prefer_light_assets` selects logo variants meant for light backgrounds when
/// the package ships them. A logo that would vanish on that background is put
/// on the package's plate color or, if it has none, inverted.
///
/// `exe_path` is used when the process cannot be queried (protected or already
/// gone) and to notice that `pid` was recycled by another program. A browser
/// engine helper such as `msedgewebview2.exe` is reported as the app that
/// started it.
pub fn lookup_process(pid: u32, exe_path: Option<&Path>, size_px: u32, prefer_light_assets: bool) -> ProcessApp {
    let _com = ComGuard::new();
    let size = clamp_size(size_px);

    let target = process::resolve_target(pid, exe_path);
    let exe = target.exe_path.as_deref();

    let packaged = package::identify(target.pid, exe)
        .map(|identity| package::describe(&identity, exe, size, prefer_light_assets))
        .filter(|app| app.display_name.is_some() || app.icon.is_some());
    let is_packaged = packaged.is_some();
    let (name, icon) = packaged.map_or((None, None), |app| (app.display_name, app.icon));

    ProcessApp {
        display_name: name.or_else(|| exe.and_then(process::exe_display_name)),
        icon: icon.or_else(|| exe_icon(exe.filter(|path| path.is_file())?, size?)),
        is_packaged,
    }
}

/// Expects COM to be initialized and `path` to be an existing file.
fn exe_icon(path: &Path, size: u32) -> Option<AppIcon> {
    let image = resource::load_icon(path, 0, size).or_else(|| shell::file_icon(path, size))?;
    Some(pixels::fit_to_square(&image, size))
}

fn clamp_size(size_px: u32) -> Option<u32> {
    (size_px > 0).then(|| size_px.min(MAX_ICON_SIZE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_inputs_yield_nothing() {
        assert_eq!(icon_for_exe(Path::new(r"C:\no\such\file.exe"), 32), None);
        assert_eq!(icon_for_exe(Path::new(""), 32), None);
        assert_eq!(icon_for_exe(Path::new(r"C:\"), 32), None);
        for spec in ["", ",", ",-5", "\"\"", "%NO_SUCH_VAR%", r"C:\no\such.dll,-1", "@", "\0"] {
            assert_eq!(icon_from_resource(spec, 32), None, "{spec:?}");
        }
        assert_eq!(lookup_process(0, None, 32, false), ProcessApp::default());
        assert_eq!(lookup_process(u32::MAX, None, 32, true), ProcessApp::default());
        assert_eq!(lookup_process(u32::MAX, Some(Path::new("")), 32, true), ProcessApp::default());
    }

    #[test]
    fn zero_size_yields_no_icon_but_keeps_the_name() {
        let exe = std::env::current_exe().expect("test executable path");
        assert_eq!(icon_for_exe(&exe, 0), None);
        let app = lookup_process(std::process::id(), Some(&exe), 0, false);
        assert!(app.icon.is_none());
        assert!(app.display_name.is_some());
    }

    #[test]
    fn system_dll_icon_has_the_requested_size() {
        for size in [16, 20, 24, 32, 40, 48] {
            let icon = icon_from_resource(r"%SystemRoot%\system32\shell32.dll,-16", size).expect("shell32 icon");
            assert_eq!((icon.width, icon.height), (size, size));
            assert_eq!(icon.rgba.len() as u32, size * size * 4);
            assert!(icon.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        }
    }
}
