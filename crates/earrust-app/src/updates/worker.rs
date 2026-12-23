//! Runs the calls that block, each on a thread of its own, and reports back
//! through a channel.
//!
//! Plain threads rather than gpui's executor: a call can block for as long as
//! the network makes it, and nothing waits for these threads at the end. The
//! process takes them along when it quits, and with it Windows releases the
//! lock on the update files. Half a download is removed at the next start.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime};
use std::{io, thread};

use async_channel::{Receiver, Sender};
use earrust_update::{
    Cancel, Check, Config, Error, Progress, Release, Result, Staged, Successor, Updater,
};

use super::last_check::LastCheck;
use super::source::Source;
use super::state::{JobId, Offer};

/// Pause between two reports about a download.
const REPORT_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub enum Report {
    Checked(JobId, Result<Option<Offer>>),
    /// In percent.
    Progress(JobId, u8),
    Downloaded(JobId, Result<()>),
    /// After success one of the two versions has to end.
    Restarted(JobId, Result<Successor>),
    /// The old version after a failed restart.
    PutBack(JobId, Result<()>),
}

pub struct Worker {
    shared: Arc<Shared>,
    reports: Sender<Report>,
}

struct Shared {
    /// Made for every job, so that no connection stays open in between.
    updater: Box<dyn Fn() -> Updater + Send + Sync>,
    can_install: Box<dyn Fn() -> bool + Send + Sync>,
    /// Where the time of a check is kept for the next start.
    last_check: Option<LastCheck>,
    /// A verified download, together with the job it came from. Whoever holds
    /// this may use the update files: a download that was cancelled can take a
    /// while to end, and the next one has to wait for that.
    staged: Mutex<Option<(JobId, Staged)>>,
}

impl Worker {
    /// `exe` is the program to replace, if that is known.
    pub fn new(
        source: Source,
        exe: Option<PathBuf>,
        last_check: Option<LastCheck>,
    ) -> (Self, Receiver<Report>) {
        let target = exe.clone().filter(|_| source.complete);
        let config = Config {
            endpoint: source.endpoint,
            current: source.current,
            prereleases: false,
            // Only ever used if `can_install` said yes.
            exe: exe.unwrap_or_default(),
        };
        Self::with(
            move || Updater::new(config.clone()),
            move || target.as_deref().is_some_and(earrust_update::can_install),
            last_check,
        )
    }

    fn with(
        updater: impl Fn() -> Updater + Send + Sync + 'static,
        can_install: impl Fn() -> bool + Send + Sync + 'static,
        last_check: Option<LastCheck>,
    ) -> (Self, Receiver<Report>) {
        let (reports, receiver) = async_channel::unbounded();
        let shared = Arc::new(Shared {
            updater: Box::new(updater),
            can_install: Box::new(can_install),
            last_check,
            staged: Mutex::new(None),
        });
        (Self { shared, reports }, receiver)
    }

    pub fn check(&self, job: JobId) {
        self.start(job, Report::Checked, |shared, _| {
            let result = (shared.updater)().check();
            // Whatever the answer was: the server has been asked.
            if !matches!(result, Err(Error::Network(_))) {
                shared.note_check();
            }
            Ok(match result? {
                Check::UpToDate => None,
                Check::Available(release) => Some(Offer {
                    release,
                    can_install: (shared.can_install)(),
                }),
            })
        });
    }

    pub fn download(&self, job: JobId, release: Release, cancel: Cancel) {
        self.start(job, Report::Downloaded, move |shared, reports| {
            let mut staged = shared.lock();
            // Nobody wants it any more, and it keeps the update files locked.
            *staged = None;
            let mut meter = Meter::new();
            let new = (shared.updater)().download(&release, &cancel, &mut |progress| {
                if let Some(percent) = meter.read(progress, Instant::now()) {
                    // Only fails at shutdown.
                    let _ = reports.try_send(Report::Progress(job, percent));
                }
            })?;
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            *staged = Some((job, new));
            Ok(())
        });
    }

    /// Installs the download and starts it with `args`. When cancelled, the
    /// old version is back in place and nothing else runs.
    pub fn restart(&self, job: JobId, args: Vec<OsString>, cancel: Cancel) {
        self.start(job, Report::Restarted, move |shared, _| {
            let staged = shared.lock().take();
            let Some((_, staged)) = staged else {
                return Err(io::Error::other("the download is gone").into());
            };
            // Then the program need not be touched at all.
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            staged.install()?.relaunch(&args, &cancel)
        });
    }

    /// Tries again to get the old version from `backup` to `exe`.
    pub fn put_back(&self, job: JobId, exe: PathBuf, backup: PathBuf) {
        self.start(job, Report::PutBack, move |shared, _| {
            let _files = shared.lock();
            earrust_update::put_back(&exe, &backup)
        });
    }

    /// Removes the result of a download that was cancelled too late to stop it.
    pub fn discard(&self, job: JobId) {
        self.discard_if(|staged| staged == job);
    }

    /// Removes whatever has been downloaded.
    pub fn discard_all(&self) {
        self.discard_if(|_| true);
    }

    /// Never waits: if the files are in use, then by a job that began with
    /// removing what was there.
    fn discard_if(&self, unwanted: impl Fn(JobId) -> bool) {
        let mut staged = match self.shared.staged.try_lock() {
            Ok(staged) => staged,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        if staged.as_ref().is_some_and(|(job, _)| unwanted(*job)) {
            *staged = None;
        }
    }

    fn start<T: Send + 'static>(
        &self,
        job: JobId,
        report: fn(JobId, Result<T>) -> Report,
        work: impl FnOnce(&Shared, &Sender<Report>) -> Result<T> + Send + 'static,
    ) {
        let (shared, reports) = (self.shared.clone(), self.reports.clone());
        let thread = thread::Builder::new()
            .name("updates".to_owned())
            .spawn(move || {
                let result = work(&shared, &reports);
                // Only fails at shutdown.
                let _ = reports.try_send(report(job, result));
            });
        if let Err(error) = thread {
            let _ = self.reports.try_send(report(job, Err(error.into())));
        }
    }
}

impl Shared {
    fn note_check(&self) {
        if let Some(file) = &self.last_check
            && let Err(error) = file.write(SystemTime::now())
        {
            eprintln!("earrust: could not note the time of the check: {error}");
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<(JobId, Staged)>> {
        self.staged.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Turns the progress of a download into as few reports as will do.
struct Meter {
    percent: u8,
    reported: Option<Instant>,
}

impl Meter {
    /// The reader knows that every download starts with zero.
    fn new() -> Self {
        Self {
            percent: 0,
            reported: None,
        }
    }

    fn read(&mut self, progress: Progress, now: Instant) -> Option<u8> {
        let percent = percent(progress);
        let too_soon = self
            .reported
            .is_some_and(|last| now.saturating_duration_since(last) < REPORT_INTERVAL);
        // The last one always counts: nothing would come after it.
        if percent == self.percent || (too_soon && percent < 100) {
            return None;
        }
        self.percent = percent;
        self.reported = Some(now);
        Some(percent)
    }
}

/// Rounded down, so that 100 means all of it.
fn percent(Progress { received, total }: Progress) -> u8 {
    let percent = u128::from(received) * 100 / u128::from(total.max(1));
    percent.min(100) as u8
}

#[cfg(test)]
mod tests;
