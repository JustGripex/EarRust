//! What an update is up to: the user's wishes and the answers of the worker
//! go in, a [`Status`] comes out. Nothing here has a side effect.
//!
//! Every job of the worker has a number. Only the answer to the job that is
//! being waited for counts; whatever else arrives was cancelled or overtaken.

use earrust_update::{Error, Release};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing has been checked yet in this run.
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading {
        percent: u8,
    },
    /// Verified, and waiting for the user's click.
    Ready,
    Restarting,
    /// After [`Problem::Broken`]: the old version is being put back.
    Restoring,
    Failed(Problem),
}

/// What the user can make sense of; the technical text goes to stderr.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Offline,
    TryLater,
    /// The answer or the download is not what a release has to be.
    BadRelease,
    NotWritable,
    /// Another process is updating the same program.
    InProgress,
    Disk,
    /// The old version is back in place.
    NotStarted,
    /// The old version could not be put back. Stays until it is.
    Broken,
    /// Another copy of the program has already installed a newer version. It
    /// only has to be started.
    Superseded,
}

impl Problem {
    /// `None` for a cancelled download, which is not a problem.
    pub fn of(error: &Error) -> Option<Self> {
        Some(match error {
            Error::Network(_) => Self::Offline,
            Error::RateLimited { .. } => Self::TryLater,
            Error::BadResponse(_)
            | Error::UntrustedUrl(_)
            | Error::TooLarge
            | Error::NoDigest
            | Error::DigestMismatch
            | Error::WrongVersion => Self::BadRelease,
            Error::NotWritable => Self::NotWritable,
            Error::Busy => Self::InProgress,
            Error::Io(_) => Self::Disk,
            Error::StartFailed(_) => Self::NotStarted,
            Error::RollbackFailed { .. } => Self::Broken,
            Error::Superseded => Self::Superseded,
            Error::Cancelled => return None,
        })
    }
}

/// A release that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub release: Release,
    /// Whether this copy of the program can replace itself with it.
    pub can_install: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobId(u64);

/// What becomes of a new version that has come up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// It stays, and this process ends.
    TakeOver,
    /// The user has asked to quit in the meantime, so it ends as well.
    End,
}

/// Why a job did not work out; `None` if it was cancelled.
type Failure = Option<Problem>;

/// All methods that report an event return whether anything visible changed.
#[derive(Debug)]
pub struct State {
    status: Status,
    offer: Option<Offer>,
    /// The job whose answer is being waited for.
    awaited: Option<JobId>,
    jobs: u64,
    is_quitting: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            status: Status::Idle,
            offer: None,
            awaited: None,
            jobs: 0,
            is_quitting: false,
        }
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn offer(&self) -> Option<&Offer> {
        self.offer.as_ref()
    }

    /// The user wants to know. The job is `None` if there is nothing to start.
    ///
    /// An automatic check that is under way becomes the user's: from now on it
    /// is visible, and so is its failure.
    pub fn check(&mut self) -> Option<JobId> {
        let fits = match self.status {
            Status::Idle | Status::UpToDate => true,
            Status::Failed(problem) => problem != Problem::Broken,
            _ => false,
        };
        if !fits {
            return None;
        }
        self.status = Status::Checking;
        // If this fails, the check is what has to be tried again.
        self.offer = None;
        if self.awaited.is_some() {
            return None;
        }
        Some(self.next_job())
    }

    /// Whether [`State::check_quietly`] would start a job.
    pub fn may_check_quietly(&self) -> bool {
        let fits = match self.status {
            Status::Idle | Status::UpToDate | Status::Available | Status::Ready => true,
            // These need the user, and so must stay visible.
            Status::Failed(problem) => !matches!(problem, Problem::Broken | Problem::Superseded),
            Status::Checking
            | Status::Downloading { .. }
            | Status::Restarting
            | Status::Restoring => false,
        };
        fits && self.awaited.is_none()
    }

    /// An automatic check. It shows only if it finds something out. While a
    /// download waits for its restart, that is a version that is even newer.
    pub fn check_quietly(&mut self) -> Option<JobId> {
        self.may_check_quietly().then(|| self.next_job())
    }

    pub fn checked(&mut self, job: JobId, result: Result<Option<Offer>, Failure>) -> bool {
        if !self.answers(job) {
            return false;
        }
        let before = self.status;
        match result {
            // What has been downloaded stays, unless there is something better.
            Ok(offer) if before == Status::Ready && !self.is_newer(offer.as_ref()) => {}
            Ok(offer) => {
                let status = match offer {
                    Some(_) => Status::Available,
                    None => Status::UpToDate,
                };
                let changed = before != status || self.offer != offer;
                (self.status, self.offer) = (status, offer);
                return changed;
            }
            Err(failure) if before == Status::Checking => {
                self.status = failure.map_or(Status::Idle, Status::Failed);
            }
            // Nobody asked for it, so nobody has to know.
            Err(_) => {}
        }
        self.status != before
    }

    /// The user wants the release that was found.
    pub fn download(&mut self) -> Option<(JobId, Release)> {
        let fits = match self.status {
            Status::Available => true,
            // After these, the same download would lead to the same end.
            Status::Failed(problem) => !matches!(
                problem,
                Problem::NotStarted | Problem::Broken | Problem::Superseded
            ),
            _ => false,
        };
        let offer = self.offer.as_ref().filter(|offer| offer.can_install)?;
        if !fits {
            return None;
        }
        let release = offer.release.clone();
        self.status = Status::Downloading { percent: 0 };
        // Overtakes an automatic check, if there is one.
        Some((self.next_job(), release))
    }

    pub fn progress(&mut self, job: JobId, percent: u8) -> bool {
        let status = Status::Downloading { percent };
        let changed = self.awaited == Some(job)
            && matches!(self.status, Status::Downloading { .. })
            && self.status != status;
        if changed {
            self.status = status;
        }
        changed
    }

    /// Calls a download off; the release stays on offer.
    pub fn cancel(&mut self) -> bool {
        let fits = matches!(self.status, Status::Downloading { .. });
        if fits {
            self.awaited = None;
            self.status = Status::Available;
        }
        fits
    }

    pub fn downloaded(&mut self, job: JobId, result: Result<(), Failure>) -> bool {
        let fits = self.answers(job);
        if fits {
            self.status = match result {
                Ok(()) => Status::Ready,
                Err(Some(problem)) => Status::Failed(problem),
                Err(None) => Status::Available,
            };
        }
        fits
    }

    /// The user wants the new version to take over now.
    pub fn restart(&mut self) -> Option<JobId> {
        (self.status == Status::Ready).then(|| {
            self.status = Status::Restarting;
            self.next_job()
        })
    }

    /// Success is not a new status: this process is about to end.
    pub fn restarted(&mut self, job: JobId, result: Result<(), Failure>) -> bool {
        match result {
            Err(failure) if self.answers(job) => {
                // The verified file has been used up; it takes a new download.
                self.status = failure.map_or(Status::Available, Status::Failed);
                true
            }
            _ => false,
        }
    }

    /// The user wants the app to end. Returns whether a job has to come to its
    /// end first, because the program is not in its place meanwhile.
    pub fn quit(&mut self) -> bool {
        self.is_quitting = true;
        matches!(self.status, Status::Restarting | Status::Restoring)
    }

    /// For the new version, now that it has come up.
    pub fn fate_of_successor(&self) -> Fate {
        if self.is_quitting {
            Fate::End
        } else {
            Fate::TakeOver
        }
    }

    /// The user wants the old version back in its place.
    pub fn put_back(&mut self) -> Option<JobId> {
        (self.status == Status::Failed(Problem::Broken)).then(|| {
            self.status = Status::Restoring;
            self.next_job()
        })
    }

    /// Success leaves what led to it: the new version did not start.
    pub fn was_put_back(&mut self, job: JobId, success: bool) -> bool {
        let fits = self.answers(job);
        if fits {
            self.status = Status::Failed(if success {
                Problem::NotStarted
            } else {
                Problem::Broken
            });
        }
        fits
    }

    /// Whether `found` is a higher version than the one on offer.
    fn is_newer(&self, found: Option<&Offer>) -> bool {
        let version = |offer: &Offer| offer.release.version().clone();
        match (found.map(version), self.offer().map(version)) {
            (Some(found), Some(known)) => found.cmp_precedence(&known).is_gt(),
            (found, _) => found.is_some(),
        }
    }

    fn next_job(&mut self) -> JobId {
        self.jobs += 1;
        let job = JobId(self.jobs);
        self.awaited = Some(job);
        job
    }

    /// Whether this is the answer that is being waited for; if so, it no
    /// longer is.
    fn answers(&mut self, job: JobId) -> bool {
        let fits = self.awaited == Some(job);
        if fits {
            self.awaited = None;
        }
        fits
    }
}

#[cfg(test)]
mod tests;
