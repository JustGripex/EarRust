//! `--setup-page`: the windows with a [`Fake`] behind them, for looking at them
//! while they are being designed. Nothing here touches the computer.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::px;

use super::super::fake::{Call, Trouble, When};
use super::super::{
    Failure, Fake, Left, Progress, Reason, Recovery, Step, System, UninstallOutcome, uninstall,
};
use super::state::{Action, Command, Found, Machine, Mode, Outcome, Screen};
use super::{Look, own_version, window};

/// How long each step takes, slow enough to be seen.
const PACE: Duration = Duration::from_millis(300);

/// `install:<preset>` or `uninstall:<preset>`, with one of the presets of
/// [`Fake::named`] or of [`EXTRAS`], and `:<state>` for a start at a later
/// screen. `@<height>` at the end is only for looking at the layout: the window
/// gets no higher than that, as on a screen that is too low for it. In logical
/// pixels, for instance `install:fresh@465`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    mode: Mode,
    preset: &'static str,
    state: Option<State>,
    max_height: Option<u16>,
}

/// Situations that no preset leads to. The first three are the engine's own, the
/// others are [made up](Page::is_made_up).
const EXTRAS: [&str; 7] = [
    // Windows names a folder that no setup has created.
    "foreign-folder",
    // Windows lists it, but somebody has deleted the program.
    "program-gone",
    // EarRust was running and cannot be started again, neither after it was
    // installed nor after it could not be removed.
    "not-startable",
    // An installation that could not be undone.
    "not-undone",
    // The same, after another try that was cancelled.
    "still-not-undone",
    // An uninstallation that leaves everything it can.
    "leftovers",
    // A folder with a very long name.
    "long-path",
];

/// The screens to jump to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Half way, and stays there.
    Working,
    Done,
    Failed,
    Removed,
    Left,
}

impl State {
    const ALL: [(&'static str, Self); 5] = [
        ("working", Self::Working),
        ("done", Self::Done),
        ("failed", Self::Failed),
        ("removed", Self::Removed),
        ("left", Self::Left),
    ];

    fn is(self, screen: &Screen) -> bool {
        match self {
            Self::Working => matches!(screen, Screen::Installing(_) | Screen::Uninstalling(_)),
            Self::Done => matches!(screen, Screen::Installed { .. }),
            Self::Failed => matches!(screen, Screen::InstallFailed(_)),
            Self::Removed => matches!(screen, Screen::Removed(_)),
            Self::Left => matches!(screen, Screen::Incomplete(_) | Screen::NotRemoved(_)),
        }
    }
}

impl Page {
    /// Also makes sure that the preset really leads to the state.
    pub fn parse(text: &str) -> Result<Self, String> {
        let (parts, height) = match text.split_once('@') {
            Some((parts, height)) => (parts, Some(height)),
            None => (text, None),
        };
        let max_height = height
            .map(|height| match height.parse() {
                Ok(height @ 300..=2000) => Ok(height),
                _ => Err(format!("not a height from 300 to 2000: {height:?}")),
            })
            .transpose()?;
        let mut parts = parts.split(':');
        let mode = match parts.next() {
            Some("install") => Mode::Install,
            Some("uninstall") => Mode::Uninstall,
            _ => return Err(format!("neither install:… nor uninstall:…: {text}")),
        };
        let name = parts.next().unwrap_or_default();
        let preset = (Fake::NAMES.into_iter().chain(EXTRAS))
            .find(|known| *known == name)
            .ok_or_else(|| {
                let known = [&Fake::NAMES[..], &EXTRAS].concat().join(", ");
                format!("unknown preset: {name:?}, there are {known}")
            })?;
        let state = parts
            .next()
            .map(|name| {
                let known = State::ALL.iter().find(|(known, _)| *known == name);
                known.map(|(_, state)| *state).ok_or_else(|| {
                    let known = State::ALL.map(|(name, _)| name).join(", ");
                    format!("unknown state: {name:?}, there are {known}")
                })
            })
            .transpose()?;
        if parts.next().is_some() {
            return Err(format!("too many parts: {text}"));
        }
        let page = Self {
            mode,
            preset,
            state,
            max_height,
        };
        let shown = page.machine(&page.system());
        if state.is_some_and(|state| !state.is(shown.screen())) {
            return Err(format!("{text} does not end like that"));
        }
        Ok(page)
    }

    /// Shows it. Returns the exit code that the real window would have.
    pub fn run(self, look: Look) -> i32 {
        let system = self.system();
        let machine = self.machine(&system);
        let system: Arc<dyn System> = Arc::new(system.with_pace(PACE));
        window::run(
            system,
            machine,
            look,
            self.max_height.map(|height| px(height.into())),
        )
    }

    fn system(self) -> Fake {
        if let Some(preset) = Fake::named(self.preset) {
            return preset;
        }
        let installed = || Fake::new().installed("0.1.0");
        match (self.preset, self.mode) {
            ("foreign-folder", _) => installed().with(|machine, _| {
                if let Some(registration) = &mut machine.registration {
                    registration.location = PathBuf::from(r"D:\Portable tools");
                }
            }),
            ("not-startable", _) => installed()
                .running_from(Fake::new().exe())
                // Blocked by an administrator.
                .failing(Call::Start, When::Always, Trouble::Os(1260))
                .failing(Call::RemoveProgram, When::Always, Trouble::NotWritable),
            ("program-gone", _) => installed().with(|machine, _| machine.programs.clear()),
            (_, Mode::Install) => Fake::new(),
            (_, Mode::Uninstall) => installed(),
        }
    }

    /// Whether the screen is shown without the engine leading there.
    fn is_made_up(self) -> bool {
        ["not-undone", "still-not-undone", "leftovers", "long-path"].contains(&self.preset)
    }

    /// At the beginning, or wherever the window should start.
    fn machine(self, system: &Fake) -> Machine {
        let mut now = Instant::now();
        let mut machine = Machine::new(self.mode, own_version(), now);
        if self.state.is_none() && !self.is_made_up() {
            return machine;
        }
        let mut found = window::look(system, self.mode);
        if self.preset == "long-path"
            && let Found::Situation(situation) = &mut found
        {
            situation.exe = PathBuf::from(LONG_PATH);
        }
        machine.found(found, now);
        if self.preset == "long-path" {
            return machine;
        }
        let action = match self.mode {
            Mode::Install => Action::Install,
            Mode::Uninstall => Action::Uninstall,
        };
        let command = machine.press(action, now);
        if self.state == Some(State::Working) {
            machine.progress(Progress {
                step: Step::Replace,
                fraction: 0.45,
            });
            return machine;
        }
        let outcome = match (self.preset, command) {
            ("not-undone", _) => Outcome::Install(Err(not_undone(system))),
            ("still-not-undone", _) => {
                machine.finished(Outcome::Install(Err(not_undone(system))), now);
                // The buttons wait for a moment before they work.
                now += Duration::from_secs(1);
                machine.press(Action::Retry, now);
                Outcome::Install(Err(Failure {
                    reason: Reason::Cancelled,
                    recovery: Recovery::Complete,
                    ..not_undone(system)
                }))
            }
            ("leftovers", _) => Outcome::Uninstall(UninstallOutcome::Incomplete(leftovers(system))),
            (_, Some(Command::Install(options, cancel))) => {
                let nobody = &mut |_| ();
                Outcome::Install(window::install_and_restart(
                    system, options, nobody, &cancel,
                ))
            }
            (_, Some(Command::Uninstall(options))) => {
                Outcome::Uninstall(uninstall(system, options, &mut |_| ()))
            }
            _ => return machine,
        };
        machine.finished(outcome, now);
        machine
    }
}

const LONG_PATH: &str =
    r"D:\Profiles\Somebody with a long name\AppData\Local\Programs\EarRust\earrust.exe";

fn not_undone(system: &Fake) -> Failure {
    Failure {
        reason: Reason::NotWritable,
        step: Step::Replace,
        recovery: Recovery::Incomplete {
            backup: Some(system.exe().with_file_name(".earrust-old.exe")),
        },
    }
}

/// One of each, except the program itself.
fn leftovers(system: &Fake) -> Vec<Left> {
    let folder = system.exe().parent().map(Into::into).unwrap_or_default();
    let reason = Reason::NotWritable;
    vec![
        Left::Running,
        Left::Startup(reason.clone()),
        Left::Shortcut(reason.clone()),
        Left::Settings(reason.clone()),
        Left::FilesInUse(vec![system.exe()]),
        Left::FolderWithFiles(folder),
        Left::Registration(reason),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_understood() {
        for text in [
            "install:fresh",
            "install:older",
            "install:long-path",
            "install:not-undone",
            "install:still-not-undone",
            "install:fresh:working",
            "install:fresh:done",
            "install:running:done",
            "install:not-startable:done",
            "uninstall:not-startable:left",
            "uninstall:leftovers@465",
            "install:no-space:failed",
            "uninstall:same",
            "uninstall:leftovers",
            "uninstall:same:working",
            "uninstall:same:removed",
            "uninstall:not-removable:left",
            "uninstall:foreign-folder:removed",
            "uninstall:program-gone:removed",
        ] {
            assert!(Page::parse(text).is_ok(), "{text}: {:?}", Page::parse(text));
        }
        for name in Fake::NAMES {
            assert!(Page::parse(&format!("install:{name}")).is_ok());
            assert!(Page::parse(&format!("uninstall:{name}")).is_ok());
        }
    }

    #[test]
    fn mistakes_and_impossible_ends_are_reported() {
        for text in [
            "",
            "install",
            "install:",
            "remove:fresh",
            "install:nope",
            "install:fresh:nope",
            "install:fresh:done:done",
            "install:fresh@",
            "install:fresh@0",
            "install@465:fresh",
            "install:fresh:failed",
            "install:no-space:done",
            "install:newer:done",
            "install:fresh:removed",
            "uninstall:fresh:removed",
            "uninstall:not-removable:removed",
            "install:other-user:done",
            "uninstall:other-user:removed",
        ] {
            assert!(Page::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn jumping_leads_to_the_screen() {
        let screen = |text: &str| {
            let page = Page::parse(text).expect("valid");
            page.machine(&page.system()).screen().clone()
        };
        assert_eq!(screen("install:fresh"), Screen::Loading);
        assert!(matches!(screen("install:long-path"), Screen::Ready));
        assert!(
            matches!(screen("install:not-undone"), Screen::InstallFailed(it) if !it.is_undone())
        );
        assert!(
            matches!(screen("uninstall:leftovers"), Screen::Incomplete(left) if left.len() == 7)
        );
        assert_eq!(
            screen("install:still-not-undone"),
            screen("install:not-undone")
        );
        for (text, runs) in [
            ("install:fresh:done", false),
            ("install:running:done", true),
            ("install:not-startable:done", false),
        ] {
            let screen = screen(text);
            assert!(
                matches!(screen, Screen::Installed { is_running, .. } if is_running == runs),
                "{text}"
            );
        }
    }
}
