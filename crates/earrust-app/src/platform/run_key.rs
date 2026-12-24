//! Start with Windows through the current user's `Run` registry key.

use std::io;

use anyhow::Result;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::registry::Registry;
use super::wide;
use crate::autostart::Autostart;
use crate::setup::{SavedStartup, StartupEntry};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Where Task Manager and the Settings app note that an entry is switched off.
const APPROVED: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const VALUE: PCWSTR = w!("EarRust");

pub struct RunKey {
    root: HKEY,
    /// The command line to register.
    command: String,
}

impl RunKey {
    /// Registers the running executable for the current user.
    pub fn for_current_exe() -> Result<Self> {
        let exe = std::env::current_exe()?;
        Ok(Self {
            root: HKEY_CURRENT_USER,
            command: format!("\"{}\"", exe.display()),
        })
    }

    fn registered(&self) -> Option<String> {
        let mut buffer = [0u16; 1024];
        let mut size = size_of_val(&buffer) as u32;
        let status = unsafe {
            RegGetValueW(
                self.root,
                RUN,
                VALUE,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        status.is_ok().then(|| {
            let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(0);
            String::from_utf16_lossy(&buffer[..length])
        })
    }

    fn is_switched_off(&self) -> bool {
        let mut state = [0u8; 12];
        let mut size = state.len() as u32;
        let status = unsafe {
            RegGetValueW(
                self.root,
                APPROVED,
                VALUE,
                RRF_RT_REG_BINARY,
                None,
                Some(state.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        // Odd first byte: disabled. No entry: never touched, thus enabled.
        status.is_ok() && state[0] & 1 == 1
    }

    fn delete(&self, key: PCWSTR) -> Result<()> {
        let status = unsafe { RegDeleteKeyValueW(self.root, key, VALUE) };
        if status != ERROR_FILE_NOT_FOUND {
            status.ok()?;
        }
        Ok(())
    }
}

impl Autostart for RunKey {
    fn is_enabled(&self) -> bool {
        let ours = |command: String| command.eq_ignore_ascii_case(&self.command);
        self.registered().is_some_and(ours) && !self.is_switched_off()
    }

    fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        if !enabled {
            return self.delete(RUN);
        }
        let command = wide(&self.command);
        unsafe {
            RegSetKeyValueW(
                self.root,
                RUN,
                VALUE,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size_of_val(&command[..]) as u32,
            )
            .ok()?;
        }
        // The user just asked for it here, which overrules an older "off".
        self.delete(APPROVED)
    }
}

/// The entry as it is, whichever program it starts. A setup uses this instead of
/// [`RunKey`], which knows only the program that is running.
pub fn entry(registry: &Registry) -> io::Result<StartupEntry> {
    Ok(StartupEntry {
        command: registry.text(RUN, VALUE)?,
        approval: registry.bytes(APPROVED, VALUE)?,
    })
}

/// The same as [`entry`], to be put back with [`restore`].
pub fn save(registry: &Registry) -> io::Result<SavedStartup> {
    let name = value_name();
    Ok(SavedStartup {
        command: registry.raw_value(RUN, &name)?,
        approval: registry.raw_value(APPROVED, &name)?,
    })
}

fn value_name() -> HSTRING {
    // SAFETY: a literal, which is terminated.
    HSTRING::from_wide(unsafe { VALUE.as_wide() })
}

/// Tries both parts and returns the first error.
pub fn restore(registry: &Registry, saved: &SavedStartup) -> io::Result<()> {
    let name = value_name();
    let command = registry.restore_value(RUN, &name, saved.command.as_ref());
    command.and(registry.restore_value(APPROVED, &name, saved.approval.as_ref()))
}

/// Makes the entry exactly this.
pub fn set_entry(registry: &Registry, entry: &StartupEntry) -> io::Result<()> {
    match &entry.command {
        Some(command) => registry.set_text(RUN, VALUE, command)?,
        None => registry.delete_value(RUN, VALUE)?,
    }
    match &entry.approval {
        Some(approval) => registry.set_bytes(APPROVED, VALUE, approval),
        None => registry.delete_value(APPROVED, VALUE),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use windows::Win32::System::Registry::{
        KEY_ALL_ACCESS, REG_BINARY, REG_PROCESS_APPKEY, RegCloseKey, RegLoadAppKeyW,
    };

    use super::*;

    /// A private registry hive in a temporary file; the user's registry is
    /// never involved.
    struct Hive {
        root: HKEY,
        folder: PathBuf,
    }

    impl Hive {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!("earrust-hive-{}", std::process::id()));
            std::fs::create_dir_all(&folder).expect("temp folder");
            let file = wide(&folder.join("hive.dat").display().to_string());
            let mut root = HKEY::default();
            unsafe {
                RegLoadAppKeyW(
                    PCWSTR(file.as_ptr()),
                    &mut root,
                    KEY_ALL_ACCESS.0,
                    REG_PROCESS_APPKEY,
                    None,
                )
            }
            .ok()
            .expect("private hive");
            assert!(root != HKEY_CURRENT_USER);
            Self { root, folder }
        }
    }

    impl Drop for Hive {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.root);
            }
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn registers_and_unregisters_the_command() {
        let hive = Hive::new();
        let mut run = RunKey {
            root: hive.root,
            command: "\"C:\\Program Files\\EarRust\\earrust.exe\"".to_owned(),
        };
        assert!(!run.is_enabled());
        run.set_enabled(false).expect("nothing to remove is fine");

        run.set_enabled(true).expect("writable");
        assert!(run.is_enabled());
        assert_eq!(run.registered().as_ref(), Some(&run.command));

        // Task Manager switches the entry off, then the user turns it on here.
        let off = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        unsafe {
            RegSetKeyValueW(
                hive.root,
                APPROVED,
                VALUE,
                REG_BINARY.0,
                Some(off.as_ptr().cast()),
                12,
            )
        }
        .ok()
        .expect("writable");
        assert!(!run.is_enabled());
        run.set_enabled(true).expect("writable");
        assert!(run.is_enabled());

        run.set_enabled(false).expect("writable");
        assert!(!run.is_enabled());
        assert_eq!(run.registered(), None);

        // An entry left behind by a copy in another folder is not ours.
        run.set_enabled(true).expect("writable");
        run.command = "\"D:\\earrust.exe\"".to_owned();
        assert!(!run.is_enabled());
    }
}
