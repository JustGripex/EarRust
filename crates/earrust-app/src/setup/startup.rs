//! The entry that starts a copy with Windows, whichever copy that is.
//!
//! The settings page has [`Autostart`](crate::autostart::Autostart), which only
//! knows "this copy, yes or no". A setup has to know whose entry it is and must
//! be able to put it back exactly as it was.

use std::path::{Path, PathBuf};

use super::layout::is_same_path;
use crate::platform::registry::RawValue;

/// The value `EarRust` in the two registry keys that decide what starts with
/// Windows. The default is that it is in neither.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartupEntry {
    /// The command line, in `Run`.
    pub command: Option<String>,
    /// What Task Manager has noted about it, in `StartupApproved\Run`.
    pub approval: Option<Vec<u8>>,
}

/// The same two values exactly as they are, whatever that means.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedStartup {
    pub command: Option<RawValue>,
    pub approval: Option<RawValue>,
}

impl StartupEntry {
    /// Starts the program at `exe`. In this form it is known to every version.
    pub fn starting(exe: &Path) -> Self {
        Self {
            command: Some(format!("\"{}\"", exe.display())),
            approval: None,
        }
    }

    /// Whether the user has switched it off in Task Manager or the Windows
    /// settings.
    pub fn is_switched_off(&self) -> bool {
        // Odd first byte: disabled. Nothing noted: never touched, thus enabled.
        let first = self.approval.as_ref().and_then(|bytes| bytes.first());
        first.is_some_and(|byte| byte & 1 == 1)
    }

    /// The copy of EarRust it starts. `None` if there is no entry, and also if
    /// it does not look like one of ours: a path in quotes and nothing else,
    /// with the name of the program somewhere in that of the file.
    pub fn program(&self) -> Option<PathBuf> {
        let path = self.command.as_deref()?.strip_prefix('"')?;
        let path = path.strip_suffix('"').filter(|path| !path.contains('"'))?;
        let name = Path::new(path).file_name()?.to_str()?.to_lowercase();
        let is_ours = name.contains("earrust") && name.ends_with(".exe");
        is_ours.then(|| path.into())
    }

    pub fn is_for(&self, exe: &Path) -> bool {
        self.program().is_some_and(|it| is_same_path(&it, exe))
    }

    /// Whether there is an entry that belongs to another program.
    pub fn is_foreign(&self) -> bool {
        self.command.is_some() && self.program().is_none()
    }

    /// What an installation of `exe` makes of it. `turn_on` is what the user
    /// has just asked for, which overrules an older "off". Without that, an
    /// entry that works goes on doing so with the installed copy, and any other
    /// stays as it is. One of another program does so in any case.
    pub fn after_install(&self, exe: &Path, turn_on: bool) -> Self {
        let works = self.program().is_some() && !self.is_switched_off();
        if self.is_foreign() || !(turn_on || works) {
            return self.clone();
        }
        Self {
            approval: self.approval.clone().filter(|_| works),
            ..Self::starting(exe)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Programs\EarRust\earrust.exe";

    fn entry(command: &str) -> StartupEntry {
        StartupEntry {
            command: Some(command.to_owned()),
            approval: None,
        }
    }

    #[test]
    fn a_copy_of_ours_is_recognized() {
        let exe = Path::new(EXE);
        assert!(StartupEntry::starting(exe).is_for(exe));
        assert!(entry(r#""c:\programs\earrust\EARRUST.EXE""#).is_for(exe));
        let portable = entry(r#""D:\Tools\EarRust (1).exe""#);
        assert!(!portable.is_for(exe));
        assert!(!portable.is_foreign());
    }

    #[test]
    fn anything_else_is_foreign() {
        for command in [
            "",
            "\"",
            "\"\"",
            r"C:\Programs\EarRust\earrust.exe",
            r#""C:\Programs\EarRust\earrust.exe" --hidden"#,
            r#""C:\a.exe" "C:\earrust.exe""#,
            r#""C:\Programs\EarRust\other.exe""#,
            r#""C:\Programs\earrust.bat""#,
        ] {
            assert!(entry(command).is_foreign(), "{command}");
            assert_eq!(
                entry(command).after_install(Path::new(EXE), true),
                entry(command)
            );
        }
        assert!(!StartupEntry::default().is_foreign());
    }

    #[test]
    fn switched_off_is_an_odd_first_byte() {
        let with = |approval: Option<Vec<u8>>| StartupEntry {
            approval,
            ..entry("")
        };
        assert!(with(Some(vec![3, 0, 0])).is_switched_off());
        for enabled in [None, Some(vec![]), Some(vec![2, 1, 1])] {
            assert!(!with(enabled).is_switched_off());
        }
    }
}
