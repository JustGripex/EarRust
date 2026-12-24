//! Updates as the rest of the app sees them: one entity that knows the
//! [`Status`] and carries out what the user picks.
//!
//! [`state`] decides what follows what, [`worker`] does the work on other
//! threads, and [`automatic`] knows when to check without being asked.

mod automatic;
mod ending;
mod last_check;
mod source;
mod startup;
mod state;
#[cfg(test)]
mod testing;
mod worker;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use async_channel::{Receiver, Sender};
use earrust_update::{Cancel, Error, Schedule};
use gpui::{App, Context, Entity, EventEmitter, FutureExt, Global, SharedString};

use crate::preferences::Preferences;
use automatic::{Circumstances, Step};
pub use ending::Ending;
pub use last_check::LastCheck;
pub use source::Source;
pub use startup::{may_refresh, settle_in};
use state::{Fate, State};
pub use state::{Problem, Status};
use worker::{Report, Worker};

/// The new version is running and waits for this process to end.
pub struct Relaunched;

pub struct Updates {
    state: State,
    worker: Worker,
    /// Stops the latest download or restart.
    cancel: Cancel,
    /// Dropped when what quitting has to wait for is over.
    finishing: Option<Sender<()>>,
    exe: Option<PathBuf>,
    /// Where the old version is while the program is broken.
    backup: Option<PathBuf>,
    current: SharedString,
    /// Where to get the program by hand.
    release_page: String,
    relaunch_args: Vec<OsString>,

    preferences: Entity<Preferences>,
    schedule: Schedule,
    checks_itself: bool,
    /// Makes the automatic check look again at what has changed.
    wake: Sender<()>,
    woken: Receiver<()>,
}

/// Makes the entity reachable from views.
pub struct UpdatesHandle(pub Entity<Updates>);

impl Global for UpdatesHandle {}

impl EventEmitter<Relaunched> for Updates {}

impl Updates {
    /// `exe` is this program, and `relaunch_args` is what its successor is
    /// started with.
    pub fn new(
        source: Source,
        exe: Option<PathBuf>,
        relaunch_args: Vec<OsString>,
        last_check: Option<LastCheck>,
        preferences: Entity<Preferences>,
        cx: &mut Context<Self>,
    ) -> Self {
        let checked = last_check.as_ref().and_then(LastCheck::read);
        let current = source.current.to_string().into();
        let release_page = source.endpoint.release_page();
        let checks_itself = source.complete;
        let (worker, reports) = Worker::new(source, exe.clone(), last_check);
        let (wake, woken) = async_channel::bounded(1);

        cx.spawn(async move |this, cx| {
            while let Ok(report) = reports.recv().await {
                if this
                    .update(cx, |this, cx| this.on_report(report, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        cx.observe(&preferences, |this, _, _| this.wake()).detach();
        // Of no consequence for a new version that has already taken over.
        cx.on_app_quit(|this, _| {
            this.cancel.cancel();
            this.worker.discard_all();
            async {}
        })
        .detach();

        Self {
            state: State::new(),
            worker,
            cancel: Cancel::default(),
            finishing: None,
            exe,
            backup: None,
            current,
            release_page,
            relaunch_args,
            preferences,
            schedule: Schedule::new(Instant::now(), checked),
            checks_itself,
            wake,
            woken,
        }
    }

    pub fn status(&self) -> Status {
        self.state.status()
    }

    /// The version that is running, or the one it pretends to be.
    pub fn current(&self) -> &SharedString {
        &self.current
    }

    /// Of the release that was found.
    pub fn version(&self) -> Option<SharedString> {
        let offer = self.state.offer()?;
        Some(offer.release.version().to_string().into())
    }

    /// Of the download, in bytes.
    pub fn size(&self) -> Option<u64> {
        self.state.offer().map(|offer| offer.release.size())
    }

    /// If not, the release's page is all there is to offer.
    pub fn can_install(&self) -> bool {
        self.state.offer().is_some_and(|offer| offer.can_install)
    }

    /// Looks for a new version. Like every wish, it is ignored when it does not
    /// fit the current status.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        let before = self.state.status();
        if let Some(job) = self.state.check() {
            self.worker.check(job);
        }
        if self.state.status() != before {
            cx.notify();
        }
    }

    /// Downloads the release that was found, or tries again to.
    pub fn download(&mut self, cx: &mut Context<Self>) {
        if let Some((job, release)) = self.state.download() {
            self.cancel = Cancel::default();
            self.worker.download(job, release, self.cancel.clone());
            cx.notify();
        }
    }

    /// Calls the download off.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.state.cancel() {
            self.cancel.cancel();
            self.wake();
            cx.notify();
        }
    }

    /// Installs the download and lets it take over from this process.
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.state.restart() {
            self.cancel = Cancel::default();
            self.worker
                .restart(job, self.relaunch_args.clone(), self.cancel.clone());
            cx.notify();
        }
    }

    /// The user wants to quit, and calls a restart off with that. `None` if
    /// nothing is in the way; otherwise the channel closes as soon as the
    /// program is in its place and nothing of a new version runs any more.
    pub fn quit(&mut self) -> Option<Receiver<()>> {
        self.state.quit().then(|| {
            self.cancel.cancel();
            let (sender, receiver) = async_channel::bounded(1);
            self.finishing = Some(sender);
            receiver
        })
    }

    /// After `Broken`: tries again to put the old version back in place.
    pub fn put_back(&mut self, cx: &mut Context<Self>) {
        if let (Some(exe), Some(backup)) = (&self.exe, &self.backup)
            && let Some(job) = self.state.put_back()
        {
            self.worker.put_back(job, exe.clone(), backup.clone());
            cx.notify();
        }
    }

    /// The file names of the old version and of the program, for renaming the
    /// one to the other by hand. Only while the program is broken.
    pub fn backup_names(&self) -> Option<(SharedString, SharedString)> {
        let name = |path: &Path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            Some(SharedString::from(name))
        };
        Some((name(self.broken()?)?, name(self.exe.as_deref()?)?))
    }

    /// Shows the old version in Explorer.
    pub fn show_backup(&self, cx: &App) {
        if let Some(backup) = self.broken() {
            cx.reveal_path(backup);
        }
    }

    fn broken(&self) -> Option<&Path> {
        let is_broken = matches!(
            self.status(),
            Status::Failed(Problem::Broken) | Status::Restoring
        );
        self.backup.as_deref().filter(|_| is_broken)
    }

    /// Opens the page of the release that was found, or of the latest one.
    pub fn open_page(&self, cx: &App) {
        let offer = self.state.offer();
        cx.open_url(offer.map_or(&self.release_page, |offer| offer.release.notes_url()));
    }

    /// Checks once a day from now on, as long as the setting says so. Not while
    /// the flyout is open, so that nothing changes under the user's hands.
    pub fn check_automatically(
        &self,
        flyout_closed: impl Fn(&App) -> bool + 'static,
        cx: &Context<Self>,
    ) {
        if !self.checks_itself {
            return;
        }
        let woken = self.woken.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let step = this.update(cx, |this, cx| {
                    let step = this.next_step(flyout_closed(cx), cx);
                    if step == Step::Check
                        && let Some(job) = this.state.check_quietly()
                    {
                        this.worker.check(job);
                    }
                    step
                });
                match step {
                    Ok(Step::Wait(pause)) => {
                        let timer = cx.background_executor().clone();
                        // Woken or not: time to look again.
                        let _ = woken.recv().with_timeout(pause, &timer).await;
                    }
                    // The end of the check wakes this up again.
                    Ok(Step::Check | Step::Rest) if woken.recv().await.is_ok() => {}
                    _ => return,
                }
            }
        })
        .detach();
    }

    fn next_step(&self, flyout_closed: bool, cx: &App) -> Step {
        Circumstances {
            wanted: self.preferences.read(cx).allow_automatic_checks(),
            possible: self.state.may_check_quietly(),
            flyout_closed,
            due_in: self.schedule.wait(Instant::now(), SystemTime::now()),
        }
        .next_step()
    }

    fn wake(&self) {
        // Full means that it is about to wake up anyway.
        let _ = self.wake.try_send(());
    }

    fn on_report(&mut self, report: Report, cx: &mut Context<Self>) {
        let is_progress = matches!(report, Report::Progress(..));
        let before = self.state.status();
        let changed = match report {
            Report::Progress(job, percent) => self.state.progress(job, percent),
            Report::Checked(job, result) => {
                // Even if nobody waits for the answer, the server was asked.
                self.note_check(&result);
                let changed = self
                    .state
                    .checked(job, result.map_err(failure("could not check for updates")));
                if before == Status::Ready && changed {
                    // There is something newer than what has been downloaded.
                    self.worker.discard_all();
                }
                changed
            }
            Report::Downloaded(job, result) => {
                let accepted = self.state.downloaded(
                    job,
                    result.map_err(failure("could not download the update")),
                );
                if !accepted {
                    self.worker.discard(job);
                }
                accepted
            }
            Report::Restarted(job, result) => {
                if let Err(Error::RollbackFailed { backup }) = &result {
                    self.backup = Some(backup.clone());
                }
                let result = result.map(|successor| match self.state.fate_of_successor() {
                    Fate::TakeOver => cx.emit(Relaunched),
                    // Its file stays: it has proved that it works.
                    Fate::End => {
                        if !successor.end() {
                            eprintln!("earrust: the new version could not be ended");
                        }
                    }
                });
                self.finishing = None;
                self.state
                    .restarted(job, result.map_err(failure("could not install the update")))
            }
            Report::PutBack(job, result) => {
                let success = result
                    .inspect_err(|error| eprintln!("earrust: {error}"))
                    .is_ok();
                self.finishing = None;
                self.state.was_put_back(job, success)
            }
        };
        if changed {
            cx.notify();
        }
        if !is_progress {
            self.wake();
        }
    }

    /// The worker keeps the time for the next start, this is for the current run.
    fn note_check<T>(&mut self, result: &earrust_update::Result<T>) {
        let now = Instant::now();
        let retry_after = match result {
            Err(Error::Network(_)) => return self.schedule.unreachable(now),
            Err(Error::RateLimited { retry_after }) => Some(*retry_after),
            _ => None,
        };
        self.schedule.checked(now, SystemTime::now(), retry_after);
    }
}

/// Reports the technical side of an error and keeps what the user can use.
fn failure(what: &str) -> impl Fn(Error) -> Option<Problem> {
    move |error| {
        let problem = Problem::of(&error);
        if problem.is_some() {
            eprintln!("earrust: {what}: {error}");
        }
        problem
    }
}
