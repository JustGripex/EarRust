//! Name and logo of packaged (MSIX/UWP/Store) apps.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::Storage::Packaging::Appx::{
    GetApplicationUserModelId, GetPackageFullName, GetPackagePathByFullName,
};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{PCWSTR, PWSTR};

use crate::com::{from_wide_buffer, to_wide};
use crate::logo::{is_qualifier_folder, rank_logo_variants};
use crate::manifest::{Manifest, ManifestApp};
use crate::pixels::{AppIcon, composite_on, fit_to_square, invert_colors, is_visible_on, trim_margin};
use crate::process::{is_engine_helper, open_process};
use crate::shell::StartMenuApp;
use crate::wic::decode_image;

const MAX_LOGO_LEN: u64 = 16 << 20;

/// Which package, and which app in it, a process belongs to.
pub(crate) struct PackageIdentity {
    /// `Name_Version_Architecture_ResourceId_PublisherId`.
    full_name: String,
    /// `FamilyName!AppId`; helpers may run without one.
    app_user_model_id: Option<String>,
}

pub(crate) struct PackagedApp {
    pub display_name: Option<String>,
    pub icon: Option<AppIcon>,
}

/// Package identity of a process, or of the package folder its path lies in
/// when the process cannot be asked.
pub(crate) fn identify(pid: Option<u32>, exe_path: Option<&Path>) -> Option<PackageIdentity> {
    match pid.and_then(open_process) {
        Some(process) => {
            let full_name = read_string(|len, buffer| unsafe { GetPackageFullName(process.raw(), len, buffer) })?;
            let app_user_model_id =
                read_string(|len, buffer| unsafe { GetApplicationUserModelId(process.raw(), len, buffer) });
            Some(PackageIdentity { full_name, app_user_model_id })
        }
        None => Some(PackageIdentity { full_name: full_name_from_path(exe_path?)?, app_user_model_id: None }),
    }
}

/// The folder below `WindowsApps` is named after the package.
fn full_name_from_path(path: &Path) -> Option<String> {
    let mut parts = path.iter();
    parts.find(|part| part.eq_ignore_ascii_case("WindowsApps"))?;
    let name = parts.next()?.to_str()?;
    // Aliases of apps live in a folder of the same name and lack these parts.
    (parts.next().is_some() && name.split('_').count() == 5).then(|| name.to_owned())
}

/// Calls a function that fills a caller-sized, null-terminated buffer.
fn read_string(call: impl Fn(&mut u32, Option<PWSTR>) -> WIN32_ERROR) -> Option<String> {
    // More than enough for package names, ids and nearly every path.
    let mut buffer = vec![0u16; 1024];
    let mut len = buffer.len() as u32;
    let result = call(&mut len, Some(PWSTR(buffer.as_mut_ptr())));
    let text = from_wide_buffer(&buffer);
    (result == ERROR_SUCCESS && !text.is_empty()).then_some(text)
}

/// Looks up the name and logo. `size` is `None` when no icon is wanted.
/// Expects COM to be initialized.
///
/// The result is empty if the executable is foreign to the package: programs
/// started by a packaged app can inherit its identity.
pub(crate) fn describe(
    identity: &PackageIdentity,
    exe_path: Option<&Path>,
    size: Option<u32>,
    prefer_light: bool,
) -> PackagedApp {
    let mut described = PackagedApp { display_name: None, icon: None };

    let full_name = to_wide(&identity.full_name);
    let dir = read_string(|len, buffer| unsafe {
        GetPackagePathByFullName(PCWSTR(full_name.as_ptr()), len, buffer)
    })
    .map(PathBuf::from);
    let manifest = dir.as_deref().and_then(Manifest::open);

    if let (Some(dir), Some(manifest)) = (&dir, &manifest) {
        let apps = manifest.apps();
        if exe_path.is_some_and(|exe| is_foreign(exe, dir, &apps)) {
            return described;
        }
        let app = select_app(&apps, identity.app_user_model_id.as_deref(), exe_path);

        let package_name = manifest.package_name().unwrap_or_default();
        described.display_name = [app.and_then(ManifestApp::display_name), manifest.package_display_name()]
            .into_iter()
            .flatten()
            .find_map(|name| resolve_text(&name, &identity.full_name, &package_name));
        described.icon = app.zip(size).and_then(|(app, size)| load_logo(dir, app, size, prefer_light));
    }

    // The shell knows about packages whose manifest or assets are out of reach.
    if (described.display_name.is_none() || (described.icon.is_none() && size.is_some()))
        && let Some(app) = identity.app_user_model_id.as_deref().and_then(StartMenuApp::find) {
            described.display_name = described.display_name.or_else(|| app.display_name());
            described.icon = described
                .icon
                .or_else(|| size.and_then(|size| Some(fit_to_square(&trim_margin(&app.icon(size)?), size))));
        }
    described
}

/// Whether an executable neither belongs to the package nor acts for it.
/// Windows' own hosts and browser engine helpers do act for packages.
fn is_foreign(exe: &Path, package_dir: &Path, apps: &[ManifestApp]) -> bool {
    let windows_dir = std::env::var_os("SystemRoot").map(PathBuf::from);
    !(starts_with(exe, package_dir)
        || windows_dir.is_some_and(|dir| starts_with(exe, &dir))
        || is_engine_helper(exe)
        // Packages with an external location keep their files elsewhere.
        || apps.iter().any(|app| runs(app, exe)))
}

/// Case-insensitive `Path::starts_with`.
fn starts_with(path: &Path, prefix: &Path) -> bool {
    let mut parts = path.iter();
    prefix.iter().all(|expected| parts.next().is_some_and(|part| part.eq_ignore_ascii_case(expected)))
}

/// Whether the manifest entry's executable has the same file name as `exe`.
fn runs(app: &ManifestApp, exe: &Path) -> bool {
    app.executable()
        .and_then(|path| Some(Path::new(&path.replace('/', "\\")).file_name()?.eq_ignore_ascii_case(exe.file_name()?)))
        .unwrap_or(false)
}

/// The app with the process's app id, else one with its executable, else the
/// first of the package.
fn select_app<'a>(
    apps: &'a [ManifestApp],
    app_user_model_id: Option<&str>,
    exe_path: Option<&Path>,
) -> Option<&'a ManifestApp> {
    let app_id = app_user_model_id.and_then(|id| Some(id.split_once('!')?.1));
    let by_id = app_id.and_then(|id| apps.iter().find(|app| app.id().is_some_and(|i| i.eq_ignore_ascii_case(id))));
    let by_exe = || apps.iter().find(|app| exe_path.is_some_and(|exe| runs(app, exe)));
    by_id.or_else(by_exe).or_else(|| apps.first())
}

/// Resolves an `ms-resource:` reference; other text is returned unchanged.
fn resolve_text(text: &str, full_name: &str, package_name: &str) -> Option<String> {
    resource_uris(text, package_name).map_or_else(
        || Some(text.trim().to_owned()),
        |uris| uris.iter().find_map(|uri| load_indirect_string(&format!("@{{{full_name}?{uri}}}"))),
    )
}

/// Full resource addresses that a manifest reference can mean, most likely
/// first. `None` when the text is not a reference.
fn resource_uris(text: &str, package_name: &str) -> Option<Vec<String>> {
    let text = text.trim();
    let (scheme, key) = text.split_at_checked("ms-resource:".len())?;
    if !scheme.eq_ignore_ascii_case("ms-resource:") {
        return None;
    }
    if key.starts_with("//") && !key.starts_with("///") {
        return Some(vec![text.to_owned()]);
    }
    let is_absolute = key.starts_with('/');
    let key = key.trim_start_matches('/');
    let below_resources = format!("ms-resource://{package_name}/Resources/{key}");
    let from_root = format!("ms-resource://{package_name}/{key}");
    Some(if is_absolute { vec![from_root, below_resources] } else { vec![below_resources, from_root] })
}

fn load_indirect_string(source: &str) -> Option<String> {
    let source = to_wide(source);
    let mut buffer = [0u16; 1024];
    unsafe { SHLoadIndirectString(PCWSTR(source.as_ptr()), &mut buffer, None) }.ok()?;
    let text = from_wide_buffer(&buffer);
    let text = text.trim();
    (!text.is_empty() && !text.starts_with("ms-resource:")).then(|| text.to_owned())
}

/// Loads the best logo file and scales it to `size`.
fn load_logo(package_dir: &Path, app: &ManifestApp, size: u32, prefer_light: bool) -> Option<AppIcon> {
    app.logos().find_map(|(logo, base_size)| {
        let path = package_dir.join(logo.replace('/', "\\"));
        let dir = path.parent()?;
        let candidates = list_candidates(dir);
        let ranked = rank_logo_variants(&candidates, path.file_name()?.to_str()?, base_size, size, prefer_light);

        // Packages that lack a variant for this background often have a glyph
        // that would vanish on it, so each form is tried until one shows.
        let mut hidden = Vec::new();
        for variant in ranked {
            if hidden.iter().any(|(form, _)| *form == variant.form) {
                continue;
            }
            let Some(mut icon) = read_logo(&dir.join(&candidates[variant.index])) else { continue };
            if variant.is_tile {
                icon = trim_margin(&icon);
            }
            let icon = fit_to_square(&icon, size);
            if is_visible_on(&icon, prefer_light) {
                return Some(icon);
            }
            hidden.push((variant.form, icon));
        }

        // Nothing stands out by itself: use the plate Windows would draw, or
        // turn the glyph dark on light and light on dark if there is none.
        let (_, mut icon) = hidden.into_iter().next()?;
        match app.plate_color() {
            Some(color) => composite_on(&mut icon, color),
            None => invert_colors(&mut icon),
        }
        Some(icon)
    })
}

/// Files in the logo's folder and in its qualifier folders, relative to it.
fn list_candidates(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => folders.extend(is_qualifier_folder(&name).then_some(name)),
            Ok(_) => files.push(name),
            Err(_) => {}
        }
    }
    for folder in folders {
        let entries = std::fs::read_dir(dir.join(&folder)).into_iter().flatten().flatten();
        files.extend(entries.filter_map(|entry| Some(format!("{folder}\\{}", entry.file_name().to_str()?))));
    }
    files
}

fn read_logo(path: &Path) -> Option<AppIcon> {
    if std::fs::metadata(path).ok()?.len() > MAX_LOGO_LEN {
        return None;
    }
    decode_image(&std::fs::read(path).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_name_from_path() {
        let name = |path: &str| full_name_from_path(Path::new(path));
        assert_eq!(
            name(r"C:\Program Files\WindowsApps\Claude_1.2.3.0_x64__pzs8sxrjxfjjc\app\claude.exe").as_deref(),
            Some("Claude_1.2.3.0_x64__pzs8sxrjxfjjc")
        );
        assert_eq!(name(r"C:\Users\x\AppData\Local\Microsoft\WindowsApps\winget.exe"), None);
        assert_eq!(name(r"C:\Program Files\WindowsApps\Claude_1.2.3.0_x64__pzs8sxrjxfjjc"), None);
        assert_eq!(name(r"C:\Windows\notepad.exe"), None);
    }

    #[test]
    fn resource_references() {
        let uris = |text: &str| resource_uris(text, "Pkg");
        assert_eq!(uris("Plain name"), None);
        assert_eq!(uris(""), None);
        assert_eq!(uris("ms-resource:Name").unwrap()[0], "ms-resource://Pkg/Resources/Name");
        assert_eq!(uris("ms-resource:Lib/Resources/Name").unwrap()[1], "ms-resource://Pkg/Lib/Resources/Name");
        assert_eq!(uris("ms-resource:///Files/Name").unwrap()[0], "ms-resource://Pkg/Files/Name");
        assert_eq!(uris("ms-resource://Other/Resources/Name").unwrap(), ["ms-resource://Other/Resources/Name"]);
    }

    #[test]
    fn path_prefix_ignores_case() {
        assert!(starts_with(Path::new(r"c:\windows\System32\a.exe"), Path::new(r"C:\WINDOWS")));
        assert!(!starts_with(Path::new(r"C:\Windows2\a.exe"), Path::new(r"C:\Windows")));
    }
}
