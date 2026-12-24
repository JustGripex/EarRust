//! Temporary folders, other paths to them, and a file system that fails on
//! command.

use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use semver::Version;
use windows::Win32::Storage::FileSystem::GetShortPathNameW;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::HSTRING;

use super::files::{Disk, Files};
use crate::digest::{self, Digest};

#[allow(dead_code, reason = "shared with the examples")]
#[path = "../../tests/support/program.rs"]
pub mod program;

/// Has no version, and that must not be in the way.
pub const OLD: &[u8] = b"the old version";

/// The version of [`newer`] and of every program these tests stamp.
pub const NEW_VERSION: Version = Version::new(2, 0, 0);

/// A new version that Windows refuses to run.
pub fn newer() -> &'static [u8] {
    static NEWER: OnceLock<Vec<u8>> = OnceLock::new();
    NEWER.get_or_init(|| program::unusable(&NEW_VERSION.to_string()))
}

/// An open file that nobody else knows of.
pub fn source(contents: &[u8]) -> File {
    let folder = Folder::new("source");
    let file = File::open(folder.file("source.exe", contents)).expect("open");
    // Its name goes with the folder, and the contents stay until it is closed.
    drop(folder);
    file
}

/// The temp folder without links and short names in its path, so that paths can
/// be compared. On GitHub's runners it is given as `C:\Users\RUNNER~1\...`.
pub fn temp_dir() -> PathBuf {
    let real = fs::canonicalize(std::env::temp_dir()).expect("temp folder");
    let plain = real.to_str().and_then(|path| path.strip_prefix(r"\\?\"));
    plain.map_or_else(|| real.clone(), PathBuf::from)
}

/// A folder of its own for each test, deleted at the end.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let root = temp_dir().join(format!(
            "earrust güncelleme {name} {} {}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("a new folder");
        Self(root)
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, contents).expect("writable");
        path
    }

    /// The names of everything in the folder, sorted.
    pub fn list(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .expect("folder")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .into_string()
                    .expect("text")
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // The file of a process that just ended stays locked for a moment.
        for _ in 0..100 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        eprintln!("could not delete {}", self.0.display());
    }
}

/// Another path to an existing folder; needs no special rights.
pub struct Junction {
    link: PathBuf,
    _parent: Folder,
}

impl Junction {
    pub fn to(target: &Path) -> Self {
        let parent = Folder::new("junction");
        let link = parent.path("başka yol");
        let command = format!(
            r#"/d /c mklink /J "{}" "{}""#,
            link.display(),
            target.display()
        );
        let status = Command::new("cmd.exe")
            .raw_arg(command)
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdout(Stdio::null())
            .status()
            .expect("cmd");
        assert!(status.success());
        Self {
            link,
            _parent: parent,
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.link.join(name)
    }
}

impl Drop for Junction {
    fn drop(&mut self) {
        // Removes the link and not what it leads to.
        let _ = fs::remove_dir(&self.link);
    }
}

/// The same path in capitals. Windows does not tell the difference, except for
/// a few letters such as the dotless i, which it does not take for an I.
pub fn in_capitals(path: &Path) -> PathBuf {
    path.to_str().expect("text").to_uppercase().into()
}

/// The path with short (8.3) names where the drive has any. GitHub's runners
/// have them, many computers do not.
pub fn shortened(path: &Path) -> PathBuf {
    let mut buffer = [0; 1024];
    // SAFETY: the path is terminated and the buffer comes with its length.
    let length = unsafe { GetShortPathNameW(&HSTRING::from(path), Some(&mut buffer)) } as usize;
    assert!((1..buffer.len()).contains(&length));
    String::from_utf16(&buffer[..length]).expect("text").into()
}

/// Says that a test did not run. Around the test harness, which would keep it
/// to itself because the test passes.
pub fn skipped(why: &str) {
    let name = std::thread::current().name().map(str::to_owned);
    let name = name.unwrap_or_default();
    let _ = writeln!(io::stderr(), "\n*** SKIPPED {name}: {why} ***");
}

pub fn digest_of(contents: &[u8]) -> Digest {
    digest::of_reader(&mut &contents[..]).expect("hash")
}

/// Which steps go wrong, counted from 0 over all calls.
#[derive(Clone, Debug, Default)]
pub struct Faults {
    /// These fail.
    pub at: Vec<usize>,
    /// From this one on nothing happens any more, as after a power loss.
    pub crash: Option<usize>,
    /// Hard links do not exist here, as on FAT.
    pub no_links: bool,
    /// The first replacement of the program is refused.
    pub refuse_replacing: Option<PathBuf>,
    /// So many replacements of this program are denied, as while it runs.
    pub deny_replacing: Option<(PathBuf, usize)>,
}

#[derive(Debug)]
pub struct Faulty {
    faults: Faults,
    steps: Arc<AtomicUsize>,
    refused: AtomicUsize,
}

impl Faulty {
    /// `steps` counts the calls.
    pub fn new(faults: Faults, steps: &Arc<AtomicUsize>) -> Self {
        Self {
            faults,
            steps: steps.clone(),
            refused: AtomicUsize::new(0),
        }
    }

    fn step(&self) -> io::Result<()> {
        let step = self.steps.fetch_add(1, Ordering::Relaxed);
        let crashed = self.faults.crash.is_some_and(|crash| step >= crash);
        if crashed || self.faults.at.contains(&step) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(())
    }

    fn replacing(&self, to: &Path) -> io::Result<()> {
        let refuses = self.faults.refuse_replacing.as_deref() == Some(to);
        if refuses && self.refused.fetch_add(1, Ordering::Relaxed) == 0 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        if let Some((exe, times)) = &self.faults.deny_replacing
            && exe == to
            && self.refused.fetch_add(1, Ordering::Relaxed) < *times
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

impl Files for Faulty {
    fn create(&self, path: &Path) -> io::Result<File> {
        self.step()?;
        Disk.create(path)
    }

    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        self.step()?;
        Disk.write(file, bytes)
    }

    fn sync(&self, file: &File) -> io::Result<()> {
        self.step()?;
        Disk.sync(file)
    }

    fn open_guarded(&self, path: &Path) -> io::Result<File> {
        self.step()?;
        Disk.open_guarded(path)
    }

    fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step()?;
        if self.faults.no_links {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Disk.hard_link(from, to)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step()?;
        self.replacing(to)?;
        Disk.rename(from, to)
    }

    fn rename_open(&self, file: &File, to: &Path) -> io::Result<()> {
        self.step()?;
        self.replacing(to)?;
        Disk.rename_open(file, to)
    }

    fn move_open(&self, file: &File, to: &Path) -> io::Result<()> {
        self.step()?;
        Disk.move_open(file, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        self.step()?;
        Disk.remove(path)
    }

    fn create_folder(&self, path: &Path) -> io::Result<()> {
        self.step()?;
        Disk.create_folder(path)
    }

    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        self.step()?;
        Disk.remove_folder(path)
    }
}
