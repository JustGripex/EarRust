//! A folder in which everything happens that a setup does.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{self, Path, PathBuf};
use std::{env, fs};

use windows::core::HSTRING;

use super::{Windows, class_of, real_folders};
use crate::platform::instance::Identity;
use crate::platform::registry::Registry;
use crate::setup::layout::{Folders, is_inside, is_same_path};

/// Stands in for the registry.
const HIVE: &str = "registry.dat";

impl Windows {
    /// Everything that a setup does, but in `folder`, which is created if
    /// necessary. There it finds what an earlier process has done; processes
    /// can use the same folder at the same time.
    ///
    /// Copies of EarRust that run from anywhere else are not seen and never
    /// asked to quit, and what it starts is a demo with settings in `folder`.
    ///
    /// Refuses a folder that has something to do with a real installation.
    pub fn sandbox(folder: &Path) -> io::Result<Self> {
        let folder = path::absolute(folder)?;
        check(&folder, &real_folders()?)?;
        let folders = folders_in(&folder);
        for folder in [&folders.start_menu, &folders.temp] {
            // Windows has these already.
            fs::create_dir_all(folder)?;
        }
        let settings = folders.settings_files().next().unwrap_or_default();
        let arguments = ["--demo".into(), "--config".into(), settings.into()];
        Ok(Self {
            folders,
            registry: Registry::in_file(&folder.join(HIVE))?,
            mutex: HSTRING::from(format!("Local\\EarRust.Setup.{:016x}", hash(&folder))),
            window_class: class_of(Identity::of(true)),
            source: env::current_exe()?,
            arguments: arguments.into(),
            sandbox: Some(folder),
        })
    }
}

fn folders_in(folder: &Path) -> Folders {
    Folders {
        programs: folder.join("Programs"),
        start_menu: folder.join("StartMenu"),
        settings: folder.join("AppData").join("EarRust"),
        temp: folder.join("Temp"),
        local_temp: folder.join("Temp"),
    }
}

/// The same in every process of the same program.
fn hash(folder: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    let folder = resolved(folder).to_string_lossy().to_lowercase();
    folder.hash(&mut hasher);
    hasher.finish()
}

/// Nothing of a sandbox may be in a place that a real setup uses, nor the other
/// way round. Only the folder for temporary files is a good place for one, but
/// not as the sandbox itself.
fn check(folder: &Path, real: &Folders) -> io::Result<()> {
    let folder = resolved(folder);
    let is_taken = [&real.programs, &real.start_menu, &real.settings]
        .into_iter()
        .map(|real| resolved(real))
        .any(|real| is_inside(&folder, &real) || is_inside(&real, &folder));
    let is_temp = [&real.temp, &real.local_temp]
        .into_iter()
        .any(|temp| is_inside(&resolved(temp), &folder));
    if is_taken || is_temp || folder.parent().is_none() {
        let why = "a sandbox needs a folder that has nothing to do with a real installation";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    }
    Ok(())
}

/// Where a path really leads, as far as it exists: without links and short
/// names.
pub(super) fn resolved(path: &Path) -> PathBuf {
    for there in path.ancestors() {
        if let Ok(real) = fs::canonicalize(there) {
            let rest = path.strip_prefix(there).unwrap_or(Path::new(""));
            // Joining nothing would add a backslash.
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    path.to_path_buf()
}

/// Whether two paths lead to the same place, however they are written.
pub(super) fn is_same_place(a: &Path, b: &Path) -> bool {
    is_same_path(a, b) || is_same_path(&resolved(a), &resolved(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sandbox_keeps_away_from_the_real_places() {
        let real = folders_in(Path::new(r"C:\Users\Test"));
        let is_fine = |folder: &str| check(Path::new(folder), &real).is_ok();
        for folder in [
            r"C:\Users\Test\Programs",
            r"C:\Users\Test\Programs\EarRust",
            r"c:\users\test\PROGRAMS\Other",
            r"C:\Users\Test\StartMenu\Try",
            r"C:\Users\Test\AppData\EarRust",
            // The real places would be in it.
            r"C:\Users\Test\AppData",
            r"C:\Users\Test",
            r"C:\",
            r"C:\Users\Test\Temp",
        ] {
            assert!(!is_fine(folder), "{folder}");
        }
        for folder in [
            r"C:\Users\Test\Temp\Try",
            r"C:\Users\Test\Desktop\Try",
            r"D:\Try",
        ] {
            assert!(is_fine(folder), "{folder}");
        }
    }

    #[test]
    fn the_real_places_of_this_computer_are_refused() {
        // Only asks where they are. Nothing is created before the refusal.
        let real = real_folders().expect("known");
        for folder in [&real.programs, &real.start_menu, &real.settings] {
            let missing = folder.join("earrust-test-that-does-not-exist");
            for folder in [folder, &missing] {
                assert!(Windows::sandbox(folder).is_err(), "{}", folder.display());
            }
            assert!(!missing.exists());
        }
    }
}
