use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io, thread};

/// A folder of its own below the user's temp folder, removed afterwards.
pub struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new(name: &str) -> io::Result<Self> {
        let folder = format!("earrust-update-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(folder);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Removes the folder now and says whether that worked. A program that has
    /// just ended keeps its file busy for a moment.
    pub fn remove(&self) -> bool {
        for _ in 0..50 {
            let _ = fs::remove_dir_all(&self.0);
            if !self.0.exists() {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        self.remove();
    }
}

/// The names of the files in a folder, sorted.
pub fn list(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = fs::read_dir(folder)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}
