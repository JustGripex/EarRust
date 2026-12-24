//! What a setup window is showing and what happens next, without anything about
//! how it looks. The window passes on what the user does and what the engine
//! reports, and carries out the [`Command`]s that come back.

use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::super::outcome::exit_code;
use super::super::{
    Cancel, Failure, InstallOptions, Installation, Installed, Left, Plan, Progress, Reason,
    Recovery, Situation, StartsWithWindows, Step, UninstallOptions, UninstallOutcome,
};
use earrust_update::Version;

/// What the window is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Install,
    Uninstall,
}

/// What the buttons do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Uninstall,
    /// Starts the installed program.
    Open,
    /// The same once more, after a failure.
    Retry,
    /// Stops an installation that is going on.
    Cancel,
    Close,
}

/// What the owner of a [`Machine`] has to do. All but the last block, so they
/// belong on another thread; each is answered with one call.
#[derive(Clone, Debug)]
pub enum Command {
    /// Look at what is there: [`Machine::found`].
    Look,
    /// [`Machine::progress`] and [`Machine::finished`].
    Install(InstallOptions, Cancel),
    Uninstall(UninstallOptions),
    /// Start this program: [`Machine::opened`].
    Open(PathBuf),
    /// The window can go. Never while anything is being changed.
    Close,
}

/// The answer to [`Command::Look`].
#[derive(Debug)]
pub enum Found {
    /// Nothing can be done for this reason, whatever there is.
    Nothing(Reason),
    Situation(Situation),
    Installation(io::Result<Option<Installation>>),
}

/// How an installation or uninstallation ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Install(Result<Success, Failure>),
    Uninstall(UninstallOutcome),
}

/// The program is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Success {
    pub installed: Installed,
    /// Whether it runs now, if a copy was running before and had to quit for
    /// this. `None` if there was none: then nobody has asked for it yet.
    pub restart: Option<Result<(), Reason>>,
}

/// An uninstallation that has not even removed the program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub reason: Option<Reason>,
    /// Why EarRust, which had to quit for this, could not be started again.
    /// Then it is not true that nothing was changed.
    pub not_restarted: Option<Reason>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Loading,
    /// Ready to install.
    Ready,
    /// A newer version is installed.
    Refused(Version),
    /// Neither of the two can even begin.
    Rejected(Reason),
    Installing(Progress),
    /// Whether it runs already: then there is nothing left to do here.
    Installed {
        installed: Installed,
        is_running: bool,
    },
    InstallFailed(Failure),
    /// Asks whether to uninstall.
    Confirm(Installation),
    Uninstalling(Progress),
    /// Except perhaps for a folder that never was ours.
    Removed(Option<PathBuf>),
    /// The program is still installed, and so is everything around it.
    NotRemoved(Kept),
    /// The program is gone, but not all of this. Never empty.
    Incomplete(Vec<Left>),
    NotInstalled,
    /// Something else keeps an uninstallation from starting.
    Busy,
}

pub struct Machine {
    mode: Mode,
    /// Of this program.
    version: Version,
    screen: Screen,
    /// Counts the screens, so that one can be told from the next of the same
    /// kind.
    turn: u32,
    since: Instant,
    /// Until then, clicks may have been meant for what was there before.
    settled: Instant,
    /// The least time that work is shown, so that it does not flash.
    hold: Duration,

    situation: Option<Situation>,
    /// The switches, as the user has set them.
    autostart: bool,
    delete_settings: bool,

    /// Of the installation that is going on.
    cancel: Option<Cancel>,
    /// Finished, but not shown for long enough yet.
    outcome: Option<Outcome>,
    /// The user wants the window to go as soon as that is possible.
    is_leaving: bool,
    is_opening: bool,
    /// Why the program could not be opened.
    problem: Option<Reason>,
    /// The last installation that could not be undone. Installing is what
    /// repairs that, so it is shown until one has worked.
    broken: Option<Failure>,
    exit_code: i32,
}

/// How long a new screen ignores the buttons: the second half of a double click
/// on "Install" must not press what appears in its place. The same as on the
/// settings page of the flyout.
const SETTLE: Duration = Duration::from_millis(500);
/// See [`Machine::hold_work`].
pub const HOLD: Duration = Duration::from_millis(700);

impl Machine {
    /// Begins with [`Command::Look`]. `version` is that of this program.
    pub fn new(mode: Mode, version: Version, now: Instant) -> Self {
        Self {
            mode,
            version,
            screen: Screen::Loading,
            turn: 0,
            since: now,
            settled: now,
            hold: Duration::ZERO,
            situation: None,
            autostart: false,
            delete_settings: false,
            cancel: None,
            outcome: None,
            is_leaving: false,
            is_opening: false,
            problem: None,
            broken: None,
            exit_code: exit_code::CANCELLED,
        }
    }

    /// Shows work for at least this long, usually [`HOLD`]. Without animations
    /// there is no reason for that.
    pub fn hold_work(&mut self, hold: Duration) {
        self.hold = hold;
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The version that would be installed.
    pub fn version(&self) -> &Version {
        (self.situation.as_ref()).map_or(&self.version, |situation| &situation.version)
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn turn(&self) -> u32 {
        self.turn
    }

    pub fn situation(&self) -> Option<&Situation> {
        self.situation.as_ref()
    }

    /// Whether to start with Windows, if that is up to the user: only a first
    /// installation asks, and only if nothing starts already. Everything else
    /// leaves it as it is.
    pub fn autostart(&self) -> Option<bool> {
        let situation = self.situation.as_ref()?;
        let is_asked = situation.plan == Plan::Fresh
            && situation.starts_with_windows != StartsWithWindows::Yes;
        is_asked.then_some(self.autostart)
    }

    pub fn delete_settings(&self) -> bool {
        self.delete_settings
    }

    pub fn problem(&self) -> Option<&Reason> {
        self.problem.as_ref()
    }

    /// What the process ends with once the window has closed.
    pub fn exit_code(&self) -> i32 {
        self.exit_code
    }

    pub fn found(&mut self, found: Found, now: Instant) {
        if self.screen != Screen::Loading {
            return;
        }
        let screen = match found {
            Found::Situation(situation) => {
                self.autostart = situation.starts_with_windows == StartsWithWindows::No;
                let screen = match &situation.plan {
                    Plan::Refuse { installed } => Screen::Refused(installed.clone()),
                    _ => Screen::Ready,
                };
                self.situation = Some(situation);
                screen
            }
            Found::Installation(Ok(Some(installation))) => Screen::Confirm(installation),
            Found::Installation(Ok(None)) => Screen::NotInstalled,
            Found::Installation(Err(error)) => Screen::Rejected(error.into()),
            Found::Nothing(reason) => Screen::Rejected(reason),
        };
        self.exit_code = match &screen {
            Screen::Refused(_) => exit_code::NEWER_INSTALLED,
            Screen::NotInstalled => UninstallOutcome::NotInstalled.exit_code(),
            Screen::Rejected(_) => exit_code::FAILED,
            _ => exit_code::CANCELLED,
        };
        let is_first = self.turn == 0;
        self.show(screen, now);
        if is_first {
            // There was no button yet that anybody could have meant. After
            // "Try again", there was one in this very place.
            self.settled = now;
        }
    }

    pub fn toggle_autostart(&mut self) {
        if self.screen == Screen::Ready {
            self.autostart = !self.autostart;
        }
    }

    pub fn toggle_delete_settings(&mut self) {
        if matches!(self.screen, Screen::Confirm(_)) {
            self.delete_settings = !self.delete_settings;
        }
    }

    /// A button was pressed.
    pub fn press(&mut self, action: Action, now: Instant) -> Option<Command> {
        if now < self.settled {
            return None;
        }
        if action == Action::Retry && !self.can_retry() {
            return None;
        }
        match (action, &self.screen) {
            (Action::Retry, Screen::Rejected(_)) => {
                self.show(Screen::Loading, now);
                Some(Command::Look)
            }
            (Action::Install, Screen::Ready) | (Action::Retry, Screen::InstallFailed(_)) => {
                Some(self.install(now))
            }
            (Action::Uninstall, Screen::Confirm(_))
            | (Action::Retry, Screen::NotRemoved(_) | Screen::Busy) => {
                self.work(Screen::Uninstalling, now);
                Some(Command::Uninstall(UninstallOptions {
                    delete_settings: self.delete_settings,
                }))
            }
            (
                Action::Open,
                Screen::Installed {
                    installed,
                    is_running: false,
                },
            ) => {
                let exe = installed.exe.clone();
                self.open(exe)
            }
            (Action::Open, Screen::Refused(_)) => {
                let exe = self.situation.as_ref()?.exe.clone();
                self.open(exe)
            }
            (Action::Cancel, _) if self.can_cancel() => {
                self.cancel();
                None
            }
            (Action::Close, _) => self.leave(),
            _ => None,
        }
    }

    /// The Escape key: cancels if there is something to cancel. Like a button,
    /// it does nothing until the screen could have been seen.
    pub fn escape(&mut self, now: Instant) -> Option<Command> {
        if now < self.settled {
            return None;
        }
        if self.can_cancel() {
            self.cancel();
            return None;
        }
        self.leave()
    }

    /// The window is to be closed, by whatever means.
    pub fn leave(&mut self) -> Option<Command> {
        if self.is_cancellable() {
            self.cancel();
            self.is_leaving = true;
        }
        (!self.is_working() && !self.is_opening).then_some(Command::Close)
    }

    pub fn progress(&mut self, progress: Progress) {
        if let Screen::Installing(shown) | Screen::Uninstalling(shown) = &mut self.screen {
            *shown = progress;
        }
    }

    pub fn finished(&mut self, outcome: Outcome, now: Instant) -> Option<Command> {
        if !self.is_working() {
            return None;
        }
        self.outcome = Some(outcome);
        self.tick(now)
    }

    /// The answer to [`Command::Open`].
    pub fn opened(&mut self, result: Result<(), Reason>) -> Option<Command> {
        self.is_opening = false;
        self.problem = result.err();
        self.problem.is_none().then_some(Command::Close)
    }

    /// When [`Self::tick`] should be called next.
    pub fn wake(&self, now: Instant) -> Option<Instant> {
        if self.outcome.is_some() {
            return Some(self.since + self.hold);
        }
        (self.can_cancel() && now < self.settled).then_some(self.settled)
    }

    /// Goes on to what has been waiting for its time.
    pub fn tick(&mut self, now: Instant) -> Option<Command> {
        if now < self.since + self.hold {
            return None;
        }
        match self.outcome.take()? {
            Outcome::Install(result) => self.end_install(result, now),
            Outcome::Uninstall(outcome) => {
                self.exit_code = outcome.exit_code();
                let screen = match outcome {
                    UninstallOutcome::Done => Screen::Removed(None),
                    UninstallOutcome::Incomplete(left) => what_is_left(left),
                    UninstallOutcome::NotInstalled => Screen::NotInstalled,
                    UninstallOutcome::Busy => Screen::Busy,
                };
                self.show(screen, now);
                None
            }
        }
    }

    /// Windows is about to end this process, so whatever goes on has to come to
    /// its end now. Whether anybody still sees that does not matter.
    pub fn hurry(&mut self) {
        self.hold = Duration::ZERO;
        if self.is_cancellable() {
            self.cancel();
        }
    }

    /// Whether the engine is changing something, so that the process must not
    /// end. Shorter than [`Self::is_working`], which is about the screen.
    pub fn is_changing(&self) -> bool {
        self.is_working() && self.outcome.is_none()
    }

    pub fn is_working(&self) -> bool {
        matches!(self.screen, Screen::Installing(_) | Screen::Uninstalling(_))
    }

    /// The part of the work to show, from 0 to 1. Takes at least as long as the
    /// work is shown for, or a bar would jump to its end and wait there.
    pub fn done(&self, now: Instant) -> f32 {
        let (Screen::Installing(progress) | Screen::Uninstalling(progress)) = &self.screen else {
            return 0.0;
        };
        let elapsed = now.saturating_duration_since(self.since);
        if elapsed >= self.hold {
            progress.fraction
        } else {
            progress.fraction.min(elapsed.div_duration_f32(self.hold))
        }
    }

    /// Whether the same can end differently next time. Not for the wrong user,
    /// who has to start this program in another way.
    pub fn can_retry(&self) -> bool {
        match &self.screen {
            Screen::Rejected(reason) | Screen::InstallFailed(Failure { reason, .. }) => {
                *reason != Reason::OtherUser
            }
            Screen::NotRemoved(kept) => kept.reason != Some(Reason::OtherUser),
            Screen::Busy => true,
            _ => false,
        }
    }

    /// Whether the installation can still be stopped, and has not been.
    pub fn can_cancel(&self) -> bool {
        self.is_cancellable() && self.cancel.as_ref().is_some_and(|it| !it.is_cancelled())
    }

    /// Whether there is a button for that. Not before it can be pressed: most
    /// of the time it would only light up for a moment.
    pub fn shows_cancel(&self, now: Instant) -> bool {
        self.is_cancellable() && now >= self.settled
    }

    fn is_cancellable(&self) -> bool {
        let is_going_on = self.outcome.is_none();
        matches!(&self.screen, Screen::Installing(it) if it.step.can_cancel() && is_going_on)
    }

    fn cancel(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.cancel();
        }
    }

    fn install(&mut self, now: Instant) -> Command {
        let options = InstallOptions {
            autostart: self.autostart() == Some(true),
        };
        // A new one each time: the last one may have been used.
        let cancel = Cancel::default();
        self.cancel = Some(cancel.clone());
        self.is_leaving = false;
        self.work(Screen::Installing, now);
        Command::Install(options, cancel)
    }

    fn work(&mut self, screen: impl FnOnce(Progress) -> Screen, now: Instant) {
        self.outcome = None;
        let start = Progress {
            step: Step::Prepare,
            fraction: 0.0,
        };
        self.show(screen(start), now);
    }

    fn open(&mut self, exe: PathBuf) -> Option<Command> {
        if std::mem::replace(&mut self.is_opening, true) {
            return None;
        }
        self.problem = None;
        Some(Command::Open(exe))
    }

    fn end_install(&mut self, result: Result<Success, Failure>, now: Instant) -> Option<Command> {
        self.cancel = None;
        let is_leaving = std::mem::take(&mut self.is_leaving);
        self.exit_code = match &result {
            Ok(_) => exit_code::DONE,
            Err(failure) => failure.exit_code(),
        };
        let mut problem = None;
        let screen = match result {
            // Also if it was cancelled too late: then this is worth knowing.
            Ok(Success { installed, restart }) => {
                self.broken = None;
                let is_running = restart == Some(Ok(()));
                problem = restart.and_then(Result::err);
                Screen::Installed {
                    installed,
                    is_running,
                }
            }
            Err(failure) if failure.is_undone() => match (failure.reason, &self.broken) {
                (Reason::Cancelled, _) if is_leaving => return Some(Command::Close),
                // It is as broken as it was before this attempt.
                (Reason::Cancelled, Some(broken)) => Screen::InstallFailed(broken.clone()),
                (reason, Some(broken)) => Screen::InstallFailed(Failure {
                    reason,
                    ..broken.clone()
                }),
                (Reason::Cancelled, None) => Screen::Ready,
                (Reason::NewerInstalled(version), None) => Screen::Refused(version),
                (reason, None) => Screen::InstallFailed(Failure { reason, ..failure }),
            },
            Err(mut failure) => {
                if let Recovery::Incomplete { backup } = &mut failure.recovery
                    && backup.is_none()
                {
                    *backup = self.broken.take().and_then(|broken| match broken.recovery {
                        Recovery::Incomplete { backup } => backup,
                        Recovery::Complete => None,
                    });
                }
                self.broken = Some(failure.clone());
                Screen::InstallFailed(failure)
            }
        };
        self.show(screen, now);
        self.problem = problem;
        None
    }

    fn show(&mut self, screen: Screen, now: Instant) {
        self.screen = screen;
        self.turn += 1;
        self.since = now;
        self.settled = now + SETTLE;
        self.problem = None;
    }
}

fn what_is_left(left: Vec<Left>) -> Screen {
    let mut kept = Kept::default();
    for left in &left {
        match left {
            Left::Program(reason) => kept.reason = Some(reason.clone()),
            Left::NotRestarted(reason) => kept.not_restarted = Some(reason.clone()),
            _ => {}
        }
    }
    match &left[..] {
        _ if kept.reason.is_some() => Screen::NotRemoved(kept),
        // That was never part of the program.
        [Left::ForeignFolder(folder)] => Screen::Removed(Some(folder.clone())),
        _ => Screen::Incomplete(left),
    }
}

#[cfg(test)]
mod tests;
