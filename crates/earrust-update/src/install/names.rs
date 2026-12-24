//! The files an update works with. All of them are next to the program and
//! named after it, so that programs sharing a folder do not meet.

use std::ffi::OsString;
use std::path::{self, Component, Path, PathBuf, Prefix};
use std::{fs, io};

const BACKUPS: [&str; 9] = [
    ".update-old",
    ".update-old2",
    ".update-old3",
    ".update-old4",
    ".update-old5",
    ".update-old6",
    ".update-old7",
    ".update-old8",
    ".update-old9",
];

/// Paths up to this length stay below `MAX_PATH` with every suffix we use.
const SHORT: usize = 240;

#[derive(Debug)]
pub(super) struct Names {
    /// The program the way the caller knows it, possibly through a link. It is
    /// started from here, so that it sees the same path as before the update.
    pub started_as: PathBuf,
    /// The file itself.
    pub exe: PathBuf,
    /// A download in progress.
    pub part: PathBuf,
    /// Verified and ready to take the place of `exe`.
    pub new: PathBuf,
    /// Held by whoever is updating or cleaning up.
    pub lock: PathBuf,
}

impl Names {
    /// Fails when `exe` is not an existing file.
    pub fn of(exe: &Path) -> io::Result<Self> {
        let started_as = path::absolute(exe)?;
        let exe = real_path(&started_as)?;
        if !is_file(&exe) {
            return Err(invalid("the program is not a regular file"));
        }
        Ok(Self::new(started_as, exe))
    }

    /// Like [`of`](Self::of), but the program may be missing. Its folder may
    /// not: a real path is needed for everybody to find the same lock.
    ///
    /// Fails when the program or its folder is a link. What a setup creates is
    /// none, and removing what a link leads to would leave the link behind.
    /// Links further up are followed: people move `AppData` to other drives.
    pub fn at(exe: &Path) -> io::Result<Self> {
        let started_as = path::absolute(exe)?;
        if is_linked(&started_as) {
            return Err(invalid("the program or its folder is a link"));
        }
        if !is_free(&started_as) {
            return Self::of(&started_as);
        }
        let exe = real_place(&started_as)?;
        Ok(Self::new(started_as, exe))
    }

    /// The names for a program that may be missing, found by one of its
    /// backups. Fails when the backup is not one of `exe`.
    pub fn by_backup(exe: &Path, backup: &Path) -> io::Result<Self> {
        let started_as = path::absolute(exe)?;
        let backup = real_path(&path::absolute(backup)?)?;
        let program = BACKUPS
            .iter()
            .find_map(|suffix| without_suffix(&backup, suffix))
            .ok_or_else(|| invalid("this is not the name of a backup"))?;
        // Either both are there and the same, or both are missing. More cannot
        // be asked of a missing one: `exe` may be a link or a short name.
        if real_path(&started_as).ok() != real_path(&program).ok() {
            return Err(invalid("this is the backup of another program"));
        }
        Ok(Self::new(started_as, program))
    }

    fn new(started_as: PathBuf, exe: PathBuf) -> Self {
        Self {
            part: suffixed(&exe, ".update-part"),
            new: suffixed(&exe, ".update-new"),
            lock: suffixed(&exe, ".update-lock"),
            started_as,
            exe,
        }
    }

    /// Where previous versions are kept, in the order they are tried.
    pub fn backups(&self) -> impl Iterator<Item = PathBuf> {
        BACKUPS.iter().map(|suffix| suffixed(&self.exe, suffix))
    }

    /// The first backup name nothing has. More than one can be taken by
    /// versions that still run in other Windows sessions.
    pub fn free_backup(&self) -> io::Result<PathBuf> {
        self.backups().find(|path| is_free(path)).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "every backup name is already taken",
            )
        })
    }

    /// What earlier updates left behind.
    pub fn leftovers(&self) -> impl Iterator<Item = PathBuf> {
        [self.part.clone(), self.new.clone()]
            .into_iter()
            .chain(self.backups())
            .filter(|path| is_file(path))
    }
}

/// Whether `path` is a regular file. We never create anything else, so links
/// and folders with one of our names are not ours.
pub(super) fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Whether `path` is a symbolic link, a junction or a mounted drive.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink())
}

/// Whether the program `exe` or its folder is a link, so that neither
/// [`place`](crate::place) nor [`remove`](crate::remove) touches it. For saying
/// so before anything else is done.
pub fn is_linked(exe: &Path) -> bool {
    path::absolute(exe).is_ok_and(|exe| is_link(&exe) || exe.parent().is_some_and(is_link))
}

/// Whether there is certainly nothing at `path`.
pub(super) fn is_free(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

pub(super) fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn without_suffix(path: &Path, suffix: &str) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?.strip_suffix(suffix)?;
    (!name.is_empty()).then(|| path.with_file_name(name))
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

/// Follows links and expands short (8.3) names: renaming a file onto its short
/// name would lose the long one.
fn real_path(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(real) => Ok(plain(real)),
        // Some RAM disks cannot tell the final path of a file.
        Err(_) if is_file(path) => Ok(path.to_path_buf()),
        Err(error) => Err(error),
    }
}

/// The real path of a file that need not exist, in a folder that does.
pub(super) fn real_place(path: &Path) -> io::Result<PathBuf> {
    let path = path::absolute(path)?;
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(invalid("this is not the path of a file"));
    };
    match fs::canonicalize(folder) {
        Ok(real) => Ok(plain(real.join(name))),
        // As in `real_path`.
        Err(_) if folder.is_dir() => Ok(path),
        Err(error) => Err(error),
    }
}

/// Removes the `\\?\` that `canonicalize` adds, except from long paths, which
/// need it.
fn plain(path: PathBuf) -> PathBuf {
    if path.as_os_str().len() > SHORT {
        return path;
    }
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path;
    };
    let mut plain = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => OsString::from(format!("{}:", char::from(letter))),
        Prefix::VerbatimUNC(server, share) => {
            let mut root = OsString::from(r"\\");
            root.push(server);
            root.push(r"\");
            root.push(share);
            root
        }
        _ => return path,
    };
    plain.push(parts.as_path());
    plain.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::testing::{Folder, Junction, in_capitals, shortened};

    #[test]
    fn verbatim_prefixes_are_removed_from_short_paths_only() {
        for (verbatim, expected) in [
            (r"\\?\C:\a b\ç.exe", r"C:\a b\ç.exe"),
            (r"\\?\UNC\server\share\a.exe", r"\\server\share\a.exe"),
            (r"C:\a.exe", r"C:\a.exe"),
            (r"\\?\Volume{1}\a.exe", r"\\?\Volume{1}\a.exe"),
        ] {
            assert_eq!(plain(verbatim.into()), PathBuf::from(expected));
        }
        let long = PathBuf::from(format!(r"\\?\C:\{}\a.exe", "x".repeat(SHORT)));
        assert_eq!(plain(long.clone()), long);
    }

    #[test]
    fn every_name_is_the_programs_name_and_a_suffix() {
        let folder = Folder::new("names");
        let exe = folder.file("sağ kulak.exe", b"old");
        let names = Names::of(&exe).expect("names");
        let name = |path: &Path| {
            assert_eq!(path.parent(), names.exe.parent());
            path.file_name().unwrap().to_str().unwrap().to_owned()
        };
        assert_eq!(name(&names.exe), "sağ kulak.exe");
        assert_eq!(name(&names.part), "sağ kulak.exe.update-part");
        assert_eq!(name(&names.new), "sağ kulak.exe.update-new");
        assert_eq!(name(&names.lock), "sağ kulak.exe.update-lock");
        let backups: Vec<_> = names.backups().map(|path| name(&path)).collect();
        assert_eq!(backups.len(), 9);
        assert_eq!(backups[0], "sağ kulak.exe.update-old");
        assert_eq!(backups[1], "sağ kulak.exe.update-old2");
        assert_eq!(backups[8], "sağ kulak.exe.update-old9");
    }

    #[test]
    fn a_missing_program_or_a_folder_has_no_names() {
        let folder = Folder::new("names-missing");
        assert!(Names::of(&folder.path("missing.exe")).is_err());
        assert!(Names::of(folder.root()).is_err());
    }

    #[test]
    fn a_missing_program_has_the_names_it_will_have() {
        let folder = Folder::new("names-at");
        let junction = Junction::to(folder.root());
        fs::create_dir(folder.path("home")).expect("folder");
        let exe = folder.path(r"home\sağ kulak.exe");
        let before: Vec<_> = [exe.clone(), junction.path(r"home\sağ kulak.exe")]
            .iter()
            .map(|path| Names::at(path).expect("names"))
            .collect();
        folder.file(r"home\sağ kulak.exe", b"new");
        let after = Names::of(&exe).expect("names");
        for names in &before {
            assert_eq!(names.exe, after.exe);
            assert_eq!(names.lock, after.lock);
        }
        assert!(Names::at(&folder.path("missing").join("a.exe")).is_err());
        assert!(Names::at(folder.root()).is_err());
        assert!(Names::at(Path::new(r"C:\")).is_err());
    }

    #[test]
    fn the_first_backup_name_that_nothing_has_is_free() {
        let folder = Folder::new("names-free");
        let exe = folder.file("a.exe", b"old");
        let names = Names::of(&exe).expect("names");
        assert_eq!(
            names.free_backup().unwrap(),
            folder.path("a.exe.update-old")
        );
        folder.file("a.exe.update-old", b"older");
        fs::create_dir(folder.path("a.exe.update-old2")).unwrap();
        assert_eq!(
            names.free_backup().unwrap(),
            folder.path("a.exe.update-old3")
        );
        for number in 3..=9 {
            folder.file(&format!("a.exe.update-old{number}"), b"older");
        }
        assert!(names.free_backup().is_err());
    }

    #[test]
    fn every_path_to_a_program_leads_to_the_same_names() {
        const EXE: &str = "a rather long nämé.exe";
        let folder = Folder::new("names-aliases");
        let exe = folder.file(EXE, b"old");
        let junction = Junction::to(folder.root());
        let short = shortened(&exe);
        if short == exe {
            eprintln!("short names are not tested, this drive has none");
        }
        let expected = Names::of(&exe).expect("names");
        assert_eq!(expected.exe, exe);
        for alias in [
            junction.path(EXE),
            in_capitals(&exe),
            in_capitals(&junction.path(EXE)),
            shortened(&junction.path(EXE)),
            short,
        ] {
            let names = Names::of(&alias).expect("names");
            assert_eq!(names.started_as, alias, "it is started as it was");
            assert_eq!(names.exe, exe);
            assert_eq!(names.part, expected.part);
            assert_eq!(names.new, expected.new);
            assert_eq!(names.lock, expected.lock);
            assert!(names.backups().eq(expected.backups()));
        }
    }
}
