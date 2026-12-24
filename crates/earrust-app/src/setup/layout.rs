//! Where everything of an installed copy is, and what Windows is told about it.
//!
//! Later versions, and Windows itself, look for all of this under these names:
//! an installed copy that a new version does not find can neither be updated
//! nor uninstalled any more.

use std::path::{Path, PathBuf};

use earrust_update::{ASSET_NAME, REPOSITORY};

/// The program's own folder within the one for programs. Nothing but the
/// program is in it.
const FOLDER: &str = "EarRust";
const SHORTCUT: &str = "EarRust.lnk";
/// All that a copy ever writes to the settings folder: two files, and what each
/// of them is called while it is being written.
const SETTINGS_FILES: [&str; 4] = [
    "settings.ini",
    "settings.ini.tmp",
    "settings.ini.last-check",
    "settings.ini.last-check.tmp",
];

/// The command line switches that Windows starts the installed program with. They
/// are in the registry of every computer that EarRust was installed on.
pub const UNINSTALL: &str = "--uninstall";
pub const QUIET: &str = "--quiet";
/// Followed by a folder: everything is done in there instead, see
/// [`Windows::sandbox`](super::Windows::sandbox).
pub const SANDBOX: &str = "--sandbox";

/// The folders of the current user, as Windows names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    /// `FOLDERID_UserProgramFiles`, or `Programs` in the local app data.
    pub programs: PathBuf,
    /// `FOLDERID_Programs`, the start menu.
    pub start_menu: PathBuf,
    /// The folder with `settings.ini`, which a portable copy uses as well.
    pub settings: PathBuf,
    /// For temporary files.
    pub temp: PathBuf,
    /// `Temp` in the local app data. Usually the same.
    pub local_temp: PathBuf,
}

impl Folders {
    /// Where the program is installed.
    pub fn exe(&self) -> PathBuf {
        self.programs.join(FOLDER).join(ASSET_NAME)
    }

    pub fn shortcut(&self) -> PathBuf {
        self.start_menu.join(SHORTCUT)
    }

    /// Of what is in [`Self::settings`], the file that the user's choices are in.
    pub fn settings_file(&self) -> PathBuf {
        self.settings.join(SETTINGS_FILES[0])
    }

    pub fn settings_files(&self) -> impl Iterator<Item = PathBuf> {
        SETTINGS_FILES.iter().map(|name| self.settings.join(name))
    }

    /// Where a program that is uninstalling itself moves to, in order of
    /// preference. It cannot delete itself while it runs. All of this can be on
    /// another volume than the program, see [`aside_next_to`].
    pub fn asides(&self) -> [PathBuf; 2] {
        let name = aside_name(std::process::id());
        [self.temp.join(&name), self.local_temp.join(&name)]
    }

    /// The folders in which such programs can be left.
    pub fn with_asides(&self) -> [&Path; 3] {
        [&self.temp, &self.local_temp, &self.programs]
    }
}

/// The last resort for a program that is uninstalling itself: next to its
/// folder, which is always on the same volume. `None` if that is a drive.
pub fn aside_next_to(exe: &Path) -> Option<PathBuf> {
    let around = exe.parent()?.parent()?;
    Some(around.join(aside_name(std::process::id())))
}

fn aside_name(process: u32) -> String {
    format!("EarRust-uninstall-{process}.exe")
}

/// Whether a file in one of [these folders](Folders::with_asides) is a program
/// that has uninstalled itself. By its exact name, since they belong to
/// everybody.
pub fn is_aside(name: &str) -> bool {
    let process = name
        .strip_prefix("EarRust-uninstall-")
        .and_then(|rest| rest.strip_suffix(".exe"));
    process.is_some_and(|it| it.parse().is_ok_and(|id| aside_name(id) == name))
}

/// The entry in the Windows list of installed programs, the registry key
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\EarRust`: those of
/// its values that are not always the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registration {
    /// `DisplayVersion`.
    pub version: String,
    /// `InstallLocation`, the folder of the program. Empty if it is missing.
    pub location: PathBuf,
    /// `InstallDate`, as in `20261224`.
    pub date: String,
    /// `EstimatedSize`.
    pub size_kb: u32,
}

/// The data of a registry value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `REG_SZ`
    Text(String),
    /// `REG_DWORD`
    Number(u32),
}

impl Registration {
    /// Everything that is in the registry key. For a copy that was installed in a
    /// sandbox that includes the folder, which its uninstallation has to find
    /// again.
    pub fn values(&self, sandbox: Option<&Path>) -> Vec<(&'static str, Value)> {
        let sandbox = sandbox.map(|folder| format!(" {SANDBOX} {}", quoted(folder)));
        let sandbox = sandbox.unwrap_or_default();
        let text = |text: &str| Value::Text(text.to_owned());
        let exe = self.location.join(ASSET_NAME);
        let exe = exe.display();
        let project = format!("https://github.com/{REPOSITORY}");
        vec![
            // Without the version, which has a column of its own.
            ("DisplayName", text("EarRust")),
            ("DisplayVersion", text(&self.version)),
            ("Publisher", text("JustGripex")),
            ("DisplayIcon", Value::Text(format!("{exe},0"))),
            (
                "InstallLocation",
                Value::Text(self.location.display().to_string()),
            ),
            (
                "UninstallString",
                Value::Text(format!("\"{exe}\" {UNINSTALL}{sandbox}")),
            ),
            (
                "QuietUninstallString",
                Value::Text(format!("\"{exe}\" {UNINSTALL} {QUIET}{sandbox}")),
            ),
            ("InstallDate", text(&self.date)),
            ("URLInfoAbout", text(&project)),
            ("HelpLink", Value::Text(format!("{project}/issues"))),
            ("URLUpdateInfo", Value::Text(format!("{project}/releases"))),
            ("EstimatedSize", Value::Number(self.size_kb)),
            ("NoModify", Value::Number(1)),
            ("NoRepair", Value::Number(1)),
        ]
    }
}

/// The program that an entry belongs to, whether it is there or not. `None` if
/// the entry does not say, or names a [folder that is not
/// ours](foreign_location).
pub fn installed_exe(registration: &Registration) -> Option<PathBuf> {
    // A relative path would depend on where this process happens to be.
    let location = &registration.location;
    (location.is_absolute() && has_our_name(location)).then(|| location.join(ASSET_NAME))
}

/// The folder in an entry, if it cannot be one that a setup has created. Anybody
/// can write anything there, and what an uninstallation takes away with a folder
/// like the desktop is not ours.
pub fn foreign_location(registration: &Registration) -> Option<&Path> {
    let location = &*registration.location;
    (location.is_absolute() && !has_our_name(location)).then_some(location)
}

fn has_our_name(folder: &Path) -> bool {
    let name = folder.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.eq_ignore_ascii_case(FOLDER))
}

/// Whether a program is directly in the folder of `exe`. That is how a running
/// copy is recognized as the installed one: in the middle of an update its file
/// has another name.
pub fn is_next_to(program: &Path, exe: &Path) -> bool {
    match (program.parent(), exe.parent()) {
        (Some(folder), Some(other)) => is_same_path(folder, other),
        _ => false,
    }
}

/// What to start for a program that ran from `path`. A copy that has replaced
/// itself goes on running from its backup, which is an old version by now, and
/// one that was taken back from where it came.
pub fn without_update_suffix(path: &Path) -> PathBuf {
    let is_backup = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|it| it.starts_with("update-old") || it == "update-new");
    if is_backup {
        path.with_extension("")
    } else {
        path.to_path_buf()
    }
}

/// A path as an argument on a command line. No path has quotes in it, but one
/// that ends in a backslash would hide the quote after it.
pub fn quoted(path: &Path) -> String {
    let text = path.display().to_string();
    let backslashes = text.len() - text.trim_end_matches('\\').len();
    format!("\"{text}{}\"", "\\".repeat(backslashes))
}

/// Rounded up, as Windows shows it.
pub fn kilobytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

/// Whether two paths are written the same, as far as Windows is concerned. The
/// disk is not asked: when in doubt, something belongs to somebody else.
pub fn is_same_path(a: &Path, b: &Path) -> bool {
    folded(a) == folded(b)
}

/// Whether `path` is somewhere in `folder`, compared in the same way.
pub fn is_inside(path: &Path, folder: &Path) -> bool {
    folded(path).starts_with(&folded(folder))
}

fn folded(path: &Path) -> Vec<String> {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_in_the_list_of_programs() {
        let registration = Registration {
            version: "0.2.0".into(),
            location: r"C:\Users\Zoë\AppData\Local\Programs\EarRust".into(),
            date: "20261224".into(),
            size_kb: 14_000,
        };
        let values: Vec<_> = registration
            .values(None)
            .into_iter()
            .map(|(name, value)| match value {
                Value::Text(text) => format!("{name}={text}"),
                Value::Number(number) => format!("{name}:{number}"),
            })
            .collect();
        assert_eq!(
            values,
            [
                r"DisplayName=EarRust",
                r"DisplayVersion=0.2.0",
                r"Publisher=JustGripex",
                r"DisplayIcon=C:\Users\Zoë\AppData\Local\Programs\EarRust\earrust.exe,0",
                r"InstallLocation=C:\Users\Zoë\AppData\Local\Programs\EarRust",
                r#"UninstallString="C:\Users\Zoë\AppData\Local\Programs\EarRust\earrust.exe" --uninstall"#,
                r#"QuietUninstallString="C:\Users\Zoë\AppData\Local\Programs\EarRust\earrust.exe" --uninstall --quiet"#,
                r"InstallDate=20261224",
                r"URLInfoAbout=https://github.com/JustGripex/EarRust",
                r"HelpLink=https://github.com/JustGripex/EarRust/issues",
                r"URLUpdateInfo=https://github.com/JustGripex/EarRust/releases",
                r"EstimatedSize:14000",
                r"NoModify:1",
                r"NoRepair:1",
            ]
        );
    }

    #[test]
    fn a_sandbox_is_found_again() {
        let registration = Registration {
            location: r"C:\Try it\Programs\EarRust".into(),
            ..Registration::default()
        };
        let sandbox = Path::new(r"C:\Try it");
        let changed: Vec<_> = registration
            .values(Some(sandbox))
            .into_iter()
            .filter(|value| !registration.values(None).contains(value))
            .collect();
        let command = |rest: &str| {
            let exe = r#""C:\Try it\Programs\EarRust\earrust.exe""#;
            Value::Text(format!(r#"{exe} {rest} --sandbox "C:\Try it""#))
        };
        assert_eq!(
            changed,
            [
                ("UninstallString", command("--uninstall")),
                ("QuietUninstallString", command("--uninstall --quiet")),
            ]
        );
        assert_eq!(quoted(Path::new("C:\\")), r#""C:\\""#);
    }

    #[test]
    fn only_a_complete_location_leads_to_a_program() {
        let exe = |location: &str| {
            installed_exe(&Registration {
                location: location.into(),
                ..Registration::default()
            })
        };
        for location in [r"C:\Apps\EarRust", r"C:\Apps\earrust\", r"D:\EarRust"] {
            let expected = Path::new(location).join("earrust.exe");
            assert_eq!(exe(location), Some(expected), "{location}");
        }
        for location in ["", ".", "EarRust", r"\EarRust", "C:EarRust"] {
            assert_eq!(exe(location), None, "{location}");
        }
    }

    #[test]
    fn only_a_folder_with_our_name_is_ours() {
        let is_foreign = |location: &str| {
            let registration = Registration {
                location: location.into(),
                ..Registration::default()
            };
            let is_foreign = foreign_location(&registration).is_some();
            assert!(!is_foreign || installed_exe(&registration).is_none());
            is_foreign
        };
        for location in [
            r"C:\",
            r"C:\Users\Test\Desktop",
            r"C:\EarRust\Other",
            r"C:\EarRust\..",
            r"C:\Apps\EarRust 2",
        ] {
            assert!(is_foreign(location), "{location}");
        }
        // The last ones name no folder at all.
        for location in [r"C:\Apps\EARRUST", "", "EarRust", "Desktop"] {
            assert!(!is_foreign(location), "{location}");
        }
    }

    #[test]
    fn a_backup_is_not_what_is_started() {
        for (ran, started) in [
            (r"C:\a\earrust.exe", r"C:\a\earrust.exe"),
            (r"C:\a\earrust.exe.update-old", r"C:\a\earrust.exe"),
            (r"C:\a\EarRust (1).exe.update-old9", r"C:\a\EarRust (1).exe"),
        ] {
            assert_eq!(without_update_suffix(Path::new(ran)), Path::new(started));
        }
    }

    #[test]
    fn paths_are_compared_like_windows_does() {
        let same = |a: &str, b: &str| is_same_path(Path::new(a), Path::new(b));
        assert!(same(r"C:\Über\EarRust.exe", r"c:/über\earrust.EXE"));
        assert!(same(r"C:\Apps\", r"C:\Apps"));

        let inside = |a: &str, b: &str| is_inside(Path::new(a), Path::new(b));
        assert!(inside(r"C:\apps\EarRust\Temp\a.exe", r"C:\Apps\EarRust"));
        assert!(!inside(r"C:\Apps\EarRust2\a.exe", r"C:\Apps\EarRust"));
        assert!(!same(r"C:\Apps\earrust.exe", r"D:\Apps\earrust.exe"));
        assert!(!same(
            r"C:\Apps\earrust.exe",
            r"C:\Apps\EarRust\earrust.exe"
        ));
    }

    #[test]
    fn only_our_own_leftovers_are_recognized() {
        assert!(is_aside(&aside_name(1)));
        assert!(is_aside(&aside_name(u32::MAX)));
        for name in [
            "EarRust-uninstall-.exe",
            "EarRust-uninstall-+1.exe",
            "EarRust-uninstall-01.exe",
            "EarRust-uninstall-1.exe.txt",
            "EarRust-uninstall-1a.exe",
            "EarRust-uninstall-99999999999.exe",
            "EarRust-uninstall-*.exe",
            "earrust-uninstall-1.exe",
            "EarRustSetup.exe",
        ] {
            assert!(!is_aside(name), "{name}");
        }
    }

    /// The files are written elsewhere, which must not go unnoticed here.
    #[test]
    fn the_settings_files_are_those_that_are_written() {
        use crate::settings::testing::Folder;
        use crate::updates::LastCheck;

        let folder = Folder::new("setup-settings");
        let file = folder.file();
        let settings = file.path();
        file.write(&file.read().expect("empty")).expect("writable");
        LastCheck::next_to(settings)
            .write(std::time::SystemTime::now())
            .expect("writable");
        let known: Vec<_> = SETTINGS_FILES.map(Into::into).into();
        let written = std::fs::read_dir(settings.parent().expect("folder")).expect("there");
        let written: Vec<_> = written.map(|it| it.expect("entry").file_name()).collect();
        assert_eq!(written.len(), 2);
        assert!(
            written.iter().all(|name| known.contains(name)),
            "{written:?}"
        );
    }

    #[test]
    fn sizes_are_rounded_up() {
        assert_eq!(kilobytes(0), 0);
        assert_eq!(kilobytes(1), 1);
        assert_eq!(kilobytes(2048), 2);
        assert_eq!(kilobytes(u64::MAX), u32::MAX);
    }
}
