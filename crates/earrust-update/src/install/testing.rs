//! Temporary folders, and a file system that fails on command.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::files::{Disk, Files};
use crate::digest::{self, Digest};

pub const OLD: &[u8] = b"the old version";
pub const NEW: &[u8] = b"the new version, which is a little longer";

/// A folder of its own for each test, deleted at the end.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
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

    fn remove(&self, path: &Path) -> io::Result<()> {
        self.step()?;
        Disk.remove(path)
    }
}
