//! The folders, files and processes of the demonstration.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use earrust_update::Version;
use serde_json::Value;

use crate::dummy;
use crate::support::ReleaseServer;
use crate::support::folder::{TempFolder, list};
use crate::support::program::stamped;

pub const DUMMY: &str = "earrust-dummy.exe";
const PATIENCE: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(50);

pub struct Setup {
    temp: TempFolder,
    /// Where the dummy is installed. Its name has a space and is not ASCII on
    /// purpose.
    pub folder: PathBuf,
    pub exe: PathBuf,
    reports: PathBuf,
    /// The bytes of version 1.0.0: this program itself, with that version.
    pub original: Vec<u8>,
}

impl Setup {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let temp = TempFolder::new("demo")?;
        let folder = temp.path().join("klasör adı");
        let reports = temp.path().join("reports");
        fs::create_dir(&folder)?;
        fs::create_dir(&reports)?;
        let own = fs::read(std::env::current_exe()?)?;
        Ok(Self {
            exe: folder.join(DUMMY),
            folder,
            reports,
            original: stamped(&own, &Version::new(1, 0, 0), &temp.path().join(DUMMY))?,
            temp,
        })
    }

    /// The same program as another version.
    pub fn as_version(&self, version: &Version) -> io::Result<Vec<u8>> {
        stamped(&self.original, version, &self.temp.path().join(DUMMY))
    }

    /// Puts version 1.0.0 in place and forgets earlier reports.
    pub fn install_original(&self) -> io::Result<()> {
        self.forget_reports()?;
        fs::write(&self.exe, &self.original)
    }

    pub fn forget_reports(&self) -> io::Result<()> {
        for report in list(&self.reports)? {
            fs::remove_file(self.reports.join(report))?;
        }
        Ok(())
    }

    pub fn files(&self) -> io::Result<Vec<String>> {
        list(&self.folder)
    }

    /// Whether the folder contains the dummy with these bytes and nothing else.
    pub fn is_exactly(&self, program: &[u8]) -> io::Result<bool> {
        Ok(self.files()? == [DUMMY] && fs::read(&self.exe)? == program)
    }

    /// Runs the installed dummy until it ends.
    pub fn run_dummy(&self, server: &ReleaseServer) -> Result<(), Box<dyn Error>> {
        let mut child = Command::new(&self.exe)
            .arg(dummy::ROLE)
            .arg(server.url())
            .arg(&self.reports)
            .stdin(Stdio::null())
            .spawn()?;
        let ended = until(|| !matches!(child.try_wait(), Ok(None)));
        if !ended {
            child.kill()?;
            child.wait()?;
            return Err("the dummy did not end".into());
        }
        Ok(())
    }

    /// The report of one version, as soon as it is there.
    pub fn report(&self, version: &str) -> Result<Value, Box<dyn Error>> {
        let path = self.reports.join(version);
        if !until(|| path.exists()) {
            return Err(format!("version {version} did not report in").into());
        }
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    pub fn remove(&self) -> bool {
        self.temp.remove()
    }

    pub fn path(&self) -> &Path {
        self.temp.path()
    }
}

/// Waits for the last dummy to end.
pub fn no_dummy_runs() -> bool {
    until(|| {
        Command::new("tasklist")
            .args(["/NH", "/FO", "CSV", "/FI", &format!("IMAGENAME eq {DUMMY}")])
            .output()
            .is_ok_and(|output| {
                output.status.success() && !String::from_utf8_lossy(&output.stdout).contains(DUMMY)
            })
    })
}

fn until(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        if Instant::now() > deadline {
            return false;
        }
        thread::sleep(PAUSE);
    }
    true
}
