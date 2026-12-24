//! Puts the program in its place and makes it known to Windows, all or nothing.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use earrust_update::{Cancel, Error, Version};

use super::check_user;
use super::layout::{
    Registration, installed_exe, is_next_to, is_same_path, kilobytes, without_update_suffix,
};
use super::outcome::{Failure, Reason, Recovery};
use super::progress::{Progress, Reporter, Step};
use super::startup::SavedStartup;
use super::system::{Placed, Program, Running, Swapped, System};
use crate::platform::registry::RawValue;

/// How long a running copy has for quitting.
const PATIENCE: Duration = Duration::from_secs(10);
/// How often it is looked whether the user has cancelled meanwhile.
const LOOK: Duration = Duration::from_millis(250);
/// How long a copy still has, on top of that, before it is taken for one that
/// goes on running.
const GRACE: Duration = Duration::from_secs(1);

/// What an installation would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// There is no installed copy.
    Fresh,
    /// Replaces an older version.
    Update { from: Version },
    /// Installs the version that is there already once more.
    Reinstall,
    /// Replaces a damaged copy, whose version nobody can tell.
    Repair,
    /// Nothing: a newer version is installed. It can be opened, or uninstalled
    /// first.
    Refuse { installed: Version },
}

/// Whether some copy of EarRust starts with Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartsWithWindows {
    No,
    /// After an installation the installed copy does, whatever
    /// [`InstallOptions::autostart`] says.
    Yes,
    /// It would, but the user has switched it off in Task Manager. It stays
    /// off unless they turn it on for this installation.
    SwitchedOff,
}

/// What there is before an installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Situation {
    pub plan: Plan,
    /// The version to be installed.
    pub version: Version,
    /// Where it goes, or already is.
    pub exe: PathBuf,
    pub starts_with_windows: StartsWithWindows,
    /// A copy is running, installed or not, and will be asked to quit.
    pub is_running: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstallOptions {
    /// Turns "start with Windows" on. `false` does not turn it off: it leaves
    /// that as it is, which is what a quiet installation wants.
    pub autostart: bool,
}

/// A successful installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// What to [`open`](super::open).
    pub exe: PathBuf,
    pub version: Version,
    /// A copy was running before. It has quit, and nothing was started instead.
    pub was_running: bool,
    /// Whether the installed copy starts with Windows from now on.
    pub starts_with_windows: bool,
}

/// Looks at what is there and changes nothing. What cannot be found out counts
/// as not being there. Reads the installed program: not for the UI thread.
pub fn inspect(system: &dyn System) -> Situation {
    let exe = place_for(system).unwrap_or_else(|_| system.folders().exe());
    let version = system.own_version();
    let startup = system.startup_entry().unwrap_or_default();
    Situation {
        plan: plan(system.program(&exe).unwrap_or(Program::Missing), &version),
        version,
        exe,
        starts_with_windows: match startup.program() {
            None => StartsWithWindows::No,
            Some(_) if startup.is_switched_off() => StartsWithWindows::SwitchedOff,
            Some(_) => StartsWithWindows::Yes,
        },
        is_running: system.running().is_ok_and(|copies| !copies.is_empty()),
    }
}

/// Where the program goes. That is the usual place, unless Windows lists a copy
/// that is somewhere else: the folder for programs can have been moved after it
/// was installed. It goes on being the installed one, or there would be two of
/// them, and nobody could uninstall the old one any more.
fn place_for(system: &dyn System) -> io::Result<PathBuf> {
    let usual = system.folders().exe();
    let registration = system.registration()?;
    let listed = registration.as_ref().and_then(installed_exe);
    let Some(listed) = listed.filter(|listed| !is_same_path(listed, &usual)) else {
        return Ok(usual);
    };
    match system.program(&listed) {
        Ok(Program::Missing) => Ok(usual),
        // Its drive is gone, perhaps for ever.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(usual),
        Ok(_) => Ok(listed),
        Err(error) => Err(error),
    }
}

fn plan(installed: Program, version: &Version) -> Plan {
    match installed {
        Program::Missing => Plan::Fresh,
        Program::Damaged => Plan::Repair,
        // Like the updater, which does not look at build metadata either.
        Program::Version(installed) => match installed.cmp_precedence(version) {
            std::cmp::Ordering::Less => Plan::Update { from: installed },
            std::cmp::Ordering::Equal => Plan::Reinstall,
            std::cmp::Ordering::Greater => Plan::Refuse { installed },
        },
    }
}

/// Installs this program for the current user, over whatever [`inspect`] would
/// find now. After a failure, or when cancelled, everything is put back.
///
/// Blocks for as long as it takes, up to about twenty seconds with a copy that
/// does not quit. `progress` is called on this thread. Cancelling has an effect
/// as long as [`Step::can_cancel`]; after that it is ignored, and the result
/// can be a success nevertheless.
///
/// The process must not end before this returns: nothing would be put back. In a
/// release that includes a panic in `progress`.
pub fn install(
    system: &dyn System,
    options: InstallOptions,
    progress: &mut dyn FnMut(Progress),
    cancel: &Cancel,
) -> Result<Installed, Failure> {
    let mut reporter = Reporter::new(progress);
    // Until everything is put back, if it comes to that.
    let lock = check_user(system).and_then(|()| system.lock()?.ok_or(Reason::Busy));
    let mut transaction = Transaction {
        system,
        cancel,
        exe: system.folders().exe(),
        reporter: &mut reporter,
        undo: Vec::new(),
        was_running: false,
        patience: PATIENCE,
        recovery: Recovery::Complete,
        backup: None,
    };
    let result = match &lock {
        Ok(_) => transaction.run(options),
        Err(reason) => Err(reason.clone()),
    };
    match result {
        Ok(installed) => {
            transaction.commit();
            Ok(installed)
        }
        Err(reason) => {
            let step = transaction.reporter.step();
            Err(Failure {
                recovery: transaction.undo(),
                reason,
                step,
            })
        }
    }
}

/// How to take back a step. It is noted before the step is taken, because one
/// that fails can have done half of its work.
enum Undo {
    /// Start a copy again that was asked to quit.
    Start(Box<dyn Running>),
    PutBack(Box<dyn Swapped>),
    Shortcut(Option<Vec<u8>>),
    Registration(Option<Vec<RawValue>>),
    Startup(SavedStartup),
}

struct Transaction<'a, 'b> {
    system: &'a dyn System,
    cancel: &'a Cancel,
    /// Where the program goes.
    exe: PathBuf,
    reporter: &'a mut Reporter<'b>,
    /// In the order of the steps.
    undo: Vec<Undo>,
    was_running: bool,
    /// How long running copies still have.
    patience: Duration,
    recovery: Recovery,
    /// Where the old program is, if exchanging it has failed and could not take
    /// itself back.
    backup: Option<PathBuf>,
}

impl Transaction<'_, '_> {
    fn run(&mut self, options: InstallOptions) -> Result<Installed, Reason> {
        let system = self.system;
        let version = system.own_version();
        let exe = place_for(system)?;
        self.exe.clone_from(&exe);
        if system.is_linked(&exe) {
            return Err(Reason::Linked);
        }
        self.refuse_newer(&exe, &version)?;

        // Before anything is stopped: a full disk is no reason to close
        // somebody's mixer.
        let placed = match self.copy(&exe) {
            // One that has downloaded an update keeps everybody else away until
            // it ends, and that can be hours.
            Err(Reason::Busy) if self.is_installed_running(&exe)? => {
                self.close_running()?;
                self.copy(&exe)?
            }
            placed => placed?,
        };
        // Once more: an update can have been faster. From now on none can.
        self.refuse_newer(&exe, &version)?;
        self.close_running()?;

        self.reporter.at(Step::Replace, 0.75);
        // Whoever listens knows now that it is too late for cancelling, but
        // could do so until just before.
        self.check_cancel()?;
        let swapped = placed.swap().map_err(|error| {
            let message = error.to_string();
            if let Error::RollbackFailed { backup } = error {
                self.backup = Some(backup);
                Reason::Other {
                    code: None,
                    message,
                }
            } else {
                error.into()
            }
        })?;
        self.undo.push(Undo::PutBack(swapped));
        self.check_placed(&exe, &version)?;

        self.reporter.at(Step::Shortcut, 0.8);
        self.undo.push(Undo::Shortcut(system.shortcut_file()?));
        system.create_shortcut(&exe)?;

        self.reporter.at(Step::Register, 0.85);
        self.register(&exe, &version)?;

        self.reporter.at(Step::Startup, 0.9);
        let starts_with_windows = self.adjust_startup(&exe, options.autostart)?;

        Ok(Installed {
            exe,
            version,
            was_running: self.was_running,
            starts_with_windows,
        })
    }

    fn refuse_newer(&self, exe: &Path, version: &Version) -> Result<(), Reason> {
        match plan(self.system.program(exe)?, version) {
            Plan::Refuse { installed } => Err(Reason::NewerInstalled(installed)),
            _ => Ok(()),
        }
    }

    /// The file that this program was started from is read only now. Meanwhile
    /// it can have been replaced, by a newer download for example.
    fn check_placed(&self, exe: &Path, version: &Version) -> Result<(), Reason> {
        match self.system.program(exe)? {
            Program::Version(placed) if placed == *version => Ok(()),
            _ => Err(Reason::Other {
                code: None,
                message: "the setup file has changed since it was started".to_owned(),
            }),
        }
    }

    /// Whether a copy runs from the folder of `exe`, or may do so.
    fn is_installed_running(&self, exe: &Path) -> Result<bool, Reason> {
        let copies = self.system.running()?;
        let is_there = |copy: &Path| is_next_to(copy, exe);
        Ok(copies.iter().any(|copy| copy.exe().is_none_or(is_there)))
    }

    fn check_cancel(&self) -> Result<(), Reason> {
        if self.cancel.is_cancelled() {
            return Err(Reason::Cancelled);
        }
        Ok(())
    }

    fn copy(&mut self, exe: &Path) -> Result<Box<dyn Placed>, Reason> {
        const START: f32 = 0.05;
        const LENGTH: f32 = 0.55;

        self.reporter.at(Step::Copy, START);
        self.check_cancel()?;
        let reporter = &mut *self.reporter;
        let placed = self.system.place(exe, &mut |copied| {
            reporter.at(Step::Copy, START + copied.clamp(0.0, 1.0) * LENGTH);
        })?;
        self.check_cancel()?;
        Ok(placed)
    }

    /// Wherever they were started from: next to a portable copy, the installed
    /// one would only wake that up and end.
    fn close_running(&mut self) -> Result<(), Reason> {
        const START: f32 = 0.6;
        const LENGTH: f32 = 0.15;

        self.reporter.at(Step::CloseApp, START);
        let copies = self.system.running()?;
        self.was_running |= !copies.is_empty();
        let first = self.undo.len();
        for copy in copies {
            self.check_cancel()?;
            // If this fails, it does not end either.
            let _ = copy.ask_to_quit();
            self.undo.push(Undo::Start(copy));
        }
        for index in first..self.undo.len() {
            let Undo::Start(copy) = &self.undo[index] else {
                continue;
            };
            while !copy.wait(LOOK)? {
                self.patience = self.patience.saturating_sub(LOOK);
                if self.patience.is_zero() {
                    return Err(Reason::StillRunning);
                }
                let waited = 1.0 - self.patience.div_duration_f32(PATIENCE);
                self.reporter.at(Step::CloseApp, START + waited * LENGTH);
                self.check_cancel()?;
            }
        }
        Ok(())
    }

    fn register(&mut self, exe: &Path, version: &Version) -> Result<(), Reason> {
        let system = self.system;
        let registration = Registration {
            version: version.to_string(),
            location: exe.parent().map(Path::to_path_buf).unwrap_or_default(),
            date: system.today(),
            size_kb: kilobytes(system.program_size(exe)?),
        };
        self.undo
            .push(Undo::Registration(system.save_registration()?));
        Ok(system.register(&registration)?)
    }

    /// Whether the program at `exe` starts with Windows afterwards.
    fn adjust_startup(&mut self, exe: &Path, turn_on: bool) -> Result<bool, Reason> {
        let before = self.system.startup_entry()?;
        let after = before.after_install(exe, turn_on);
        let starts = after.is_for(exe) && !after.is_switched_off();
        if after != before {
            self.undo.push(Undo::Startup(self.system.save_startup()?));
            self.system.set_startup_entry(&after)?;
        }
        Ok(starts)
    }

    /// From here on nothing can fail any more.
    fn commit(self) {
        self.reporter.at(Step::CleanUp, 0.95);
        for step in self.undo {
            if let Undo::PutBack(swapped) = step {
                swapped.commit();
            }
        }
        // They are in nobody's way, and there is always a next time.
        let _ = self.system.sweep_asides();
        self.reporter.finished();
    }

    /// Takes back everything that was done, the last first. Goes on if
    /// something cannot be taken back.
    fn undo(mut self) -> Recovery {
        let system = self.system;
        if !self.undo.is_empty() {
            self.reporter.undoing();
        }
        let mut stopped: Vec<Box<dyn Running>> = Vec::new();
        while let Some(step) = self.undo.pop() {
            let undone = match step {
                Undo::Start(copy) => {
                    stopped.push(copy);
                    Ok(())
                }
                Undo::PutBack(swapped) => swapped.undo(),
                Undo::Shortcut(file) => as_undone(system.restore_shortcut(file.as_deref())),
                Undo::Registration(saved) => {
                    as_undone(system.restore_registration(saved.as_deref()))
                }
                Undo::Startup(saved) => as_undone(system.restore_startup(&saved)),
            };
            match undone {
                Ok(()) => {}
                Err(Error::RollbackFailed { backup }) => self.backup = Some(backup),
                Err(error) => self.recovery.fail(error),
            }
        }
        if let Some(backup) = self.backup.take()
            && system.put_back(&self.exe, &backup).is_err()
        {
            // Whatever is in its place now is not started below: it would
            // delete the backup.
            self.recovery.fail(Error::RollbackFailed { backup });
            stopped.retain(|copy| copy.exe().is_some_and(|it| !is_next_to(it, &self.exe)));
        }
        // Not before the old program is back.
        if let Err(error) = self.start_again(&stopped) {
            self.recovery.fail(error.into());
        }
        self.recovery
    }

    /// There is only ever one in a session, apart from a moment during an
    /// update, so one that is running is enough.
    fn start_again(&self, copies: &[Box<dyn Running>]) -> io::Result<()> {
        // Those that go on running, contrary to what they were asked for, are
        // looked for first: starting another one would only wake them.
        if copies.is_empty() || copies.iter().any(|copy| !self.ends_after_all(&**copy)) {
            return Ok(());
        }
        let mut result = Err(io::ErrorKind::NotFound.into());
        for exe in copies.iter().filter_map(|copy| copy.exe()) {
            // Not always the file it ran from, which can be an old version.
            let exe = if is_next_to(exe, &self.exe) {
                self.exe.clone()
            } else {
                without_update_suffix(exe)
            };
            result = self.system.start(&exe);
            if result.is_ok() {
                break;
            }
        }
        result
    }

    /// Nobody waits for it any more, but it was asked to quit and may be about
    /// to.
    fn ends_after_all(&self, copy: &dyn Running) -> bool {
        let looks = (self.patience + GRACE).div_duration_f32(LOOK) as u32;
        (0..looks).any(|_| copy.wait(LOOK).unwrap_or(true))
    }
}

fn as_undone(result: io::Result<()>) -> earrust_update::Result<()> {
    Ok(result?)
}

#[cfg(test)]
mod tests;
