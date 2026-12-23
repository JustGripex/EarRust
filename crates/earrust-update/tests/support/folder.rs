use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io, thread};

/// A folder of its own below the user's temp folder, removed afterwards.
pub struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new(name: &str) -> io::Result<Self> {
        let folder = format!("earrust-update-{name}-{}", std::process::id());
        let path = temp_dir()?.join(folder);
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

/// The temp folder without links and short names in its path, so that paths can
/// be compared. On GitHub's runners it is given as `C:\Users\RUNNER~1\...`.
fn temp_dir() -> io::Result<PathBuf> {
    let real = fs::canonicalize(std::env::temp_dir())?;
    let plain = real.to_str().and_then(|path| path.strip_prefix(r"\\?\"));
    Ok(plain.map_or_else(|| real.clone(), PathBuf::from))
}

/// The names of the files in a folder, sorted.
pub fn list(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = fs::read_dir(folder)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}
