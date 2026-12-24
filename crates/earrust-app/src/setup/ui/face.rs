//! What a setup window says: a pure function from the state to texts, switches
//! and buttons.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::SharedString;

use super::super::{Failure, Left, Plan, Reason, Recovery, Step};
use super::state::{Action, Kept, Machine, Mode, Screen};
use crate::strings::{Strings, fill};

/// From top to bottom. The parts change independently: one that stays the same
/// on the next screen stays where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub head: Head,
    pub body: Body,
    pub foot: Foot,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub title: SharedString,
    /// The title is the name of the program and not a sentence.
    pub is_name: bool,
    pub lines: Vec<Line>,
    pub versions: Versions,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Versions {
    #[default]
    None,
    One(SharedString),
    /// The old one becomes the new one.
    Change(SharedString, SharedString),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Nothing,
    Switch(SwitchFace),
    /// How much is done, from 0 to 1.
    Progress(f32),
    List(Vec<Line>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SwitchFace {
    pub setting: Setting,
    pub on: bool,
    pub title: &'static str,
    pub hint: Option<&'static str>,
}

/// What the switch is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Autostart,
    DeleteSettings,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Foot {
    /// What Enter does.
    pub primary: Option<Button>,
    pub secondary: Option<Button>,
    /// Small print below the button.
    pub line: Option<Line>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub action: Action,
    pub label: &'static str,
    /// It keeps its place while it is not.
    pub is_visible: bool,
    pub is_enabled: bool,
}

/// A text, in which `{}` stands for a path that may have to be shortened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    text: SharedString,
    pub path: Option<PathBuf>,
}

impl Line {
    fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            path: None,
        }
    }

    fn with_path(text: &'static str, path: impl Into<PathBuf>) -> Self {
        Self {
            text: text.into(),
            path: Some(path.into()),
        }
    }

    /// The whole text, with nothing left out.
    pub fn full(&self) -> SharedString {
        match &self.path {
            Some(path) => fill(&self.text, &path.display().to_string()).into(),
            None => self.text.clone(),
        }
    }

    /// As much of the path as `fits`. Its end says the most.
    pub fn shortened(&self, fits: impl Fn(&SharedString) -> bool) -> SharedString {
        let Some(path) = &self.path else {
            return self.text.clone();
        };
        let full = self.full();
        if fits(&full) {
            return full;
        }
        let mut shortest = full;
        for end in ends(path) {
            shortest = fill(&self.text, &end).into();
            if fits(&shortest) {
                break;
            }
        }
        shortest
    }
}

/// `…\b\c`, then `…\c`.
fn ends(path: &Path) -> impl Iterator<Item = String> {
    let parts: Vec<_> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        // `C:` and `\` are parts of their own.
        .filter(|part| part != "\\")
        .collect();
    (1..parts.len()).map(move |start| format!("…\\{}", parts[start..].join("\\")))
}

impl Button {
    fn new(action: Action, label: &'static str) -> Self {
        Self {
            action,
            label,
            is_visible: true,
            is_enabled: true,
        }
    }
}

/// Of the window, for its title bar and the taskbar. An uninstallation is no
/// "Installation of EarRust", as the title says in some languages.
pub fn window_title(mode: Mode, strings: &'static Strings) -> &'static str {
    match mode {
        Mode::Install => strings.setup_title,
        Mode::Uninstall => "EarRust",
    }
}

/// What Windows says about this window if the session is about to end. `None` if
/// nothing speaks against that.
pub fn block_reason(machine: &Machine, strings: &'static Strings) -> Option<&'static str> {
    machine.is_changing().then_some(match machine.mode() {
        Mode::Install => strings.setup_working,
        Mode::Uninstall => strings.uninstall_working,
    })
}

impl Face {
    pub fn of(machine: &Machine, strings: &'static Strings, now: Instant) -> Self {
        let button = |action, label| Some(Button::new(action, label));
        let close = button(Action::Close, strings.close);
        let retry = button(Action::Retry, strings.try_again);
        let buttons = |primary, secondary| Foot {
            primary,
            secondary,
            line: None,
        };
        let retry_or_close = if machine.can_retry() {
            buttons(retry, close)
        } else {
            buttons(close, None)
        };
        let open_or_close = buttons(button(Action::Open, strings.setup_open), close);
        let sentence = |title: &'static str| Head {
            title: title.into(),
            ..Head::default()
        };
        let own_version = || machine.version().to_string().into();
        let welcome = Head {
            title: "EarRust".into(),
            is_name: true,
            lines: vec![Line::new(strings.about)],
            versions: Versions::One(own_version()),
        };
        // Whatever the last attempt at starting the program has met.
        let problem = machine
            .problem()
            .map(|reason| not_started(reason, strings))
            .unwrap_or_default();

        let (head, body, foot) = match machine.screen() {
            // Over in a moment.
            Screen::Loading => (Head::default(), Body::Nothing, Foot::default()),
            Screen::Ready => ready(machine, strings, welcome),
            Screen::Refused(installed) => (
                Head {
                    lines: problem,
                    versions: Versions::One(installed.to_string().into()),
                    ..sentence(strings.setup_newer)
                },
                Body::Nothing,
                open_or_close,
            ),
            Screen::Rejected(reason) => (
                Head {
                    lines: describe(reason, strings)
                        .map(Line::new)
                        .into_iter()
                        .collect(),
                    ..sentence(match machine.mode() {
                        Mode::Install => strings.setup_failed,
                        Mode::Uninstall => strings.uninstall_refused,
                    })
                },
                Body::Nothing,
                retry_or_close,
            ),
            Screen::Installing(progress) => {
                let title = match progress.step {
                    Step::CloseApp => strings.setup_closing,
                    Step::Undo => strings.setup_undoing,
                    _ => strings.setup_working,
                };
                let cancel = Button {
                    is_visible: machine.shows_cancel(now),
                    is_enabled: machine.can_cancel(),
                    ..Button::new(Action::Cancel, strings.cancel)
                };
                (
                    sentence(title),
                    Body::Progress(machine.done(now)),
                    buttons(None, Some(cancel)),
                )
            }
            Screen::Installed { is_running, .. } => {
                let (title, lines) = match (problem, is_running) {
                    (problem, _) if !problem.is_empty() => (strings.setup_installed, problem),
                    (_, true) => (strings.setup_done, vec![Line::new(strings.setup_done_hint)]),
                    (_, false) => (strings.setup_done, vec![Line::new(strings.setup_open_hint)]),
                };
                (
                    Head {
                        lines,
                        ..sentence(title)
                    },
                    Body::Nothing,
                    if *is_running {
                        buttons(close, None)
                    } else {
                        open_or_close
                    },
                )
            }
            Screen::InstallFailed(failure) => (
                Head {
                    lines: explain(failure, strings),
                    ..sentence(strings.setup_failed)
                },
                Body::Nothing,
                retry_or_close,
            ),
            Screen::Confirm(installation) => {
                let version = installation.version.as_ref();
                (
                    Head {
                        versions: version.map_or(Versions::None, |version| {
                            Versions::One(version.to_string().into())
                        }),
                        ..sentence(strings.uninstall_question)
                    },
                    Body::Switch(SwitchFace {
                        setting: Setting::DeleteSettings,
                        on: machine.delete_settings(),
                        title: strings.uninstall_settings,
                        hint: None,
                    }),
                    buttons(
                        button(Action::Uninstall, strings.uninstall),
                        button(Action::Close, strings.cancel),
                    ),
                )
            }
            Screen::Uninstalling(_) => (
                sentence(strings.uninstall_working),
                Body::Progress(machine.done(now)),
                Foot::default(),
            ),
            Screen::Removed(foreign) => {
                let kept = (!machine.delete_settings()).then(|| Line::new(strings.uninstall_kept));
                let foreign = foreign
                    .as_ref()
                    .map(|folder| Line::with_path(strings.uninstall_foreign, folder));
                (
                    Head {
                        lines: kept.into_iter().chain(foreign).collect(),
                        ..sentence(strings.uninstall_done)
                    },
                    Body::Nothing,
                    buttons(close, None),
                )
            }
            Screen::NotRemoved(kept) => (
                Head {
                    lines: still_there(kept, strings),
                    ..sentence(strings.uninstall_refused)
                },
                Body::Nothing,
                retry_or_close,
            ),
            Screen::Incomplete(left) => {
                let items = left.iter().filter_map(|left| leftover(left, strings));
                (
                    sentence(strings.uninstall_failed),
                    Body::List(items.collect()),
                    buttons(close, None),
                )
            }
            Screen::NotInstalled => (
                sentence(strings.not_installed),
                Body::Nothing,
                buttons(close, None),
            ),
            Screen::Busy => (sentence(strings.setup_busy), Body::Nothing, retry_or_close),
        };
        Self { head, body, foot }
    }

    /// Everything that is to be read, for somebody who only hears the button
    /// that has the focus.
    pub fn spoken(&self, strings: &Strings) -> SharedString {
        let mut texts = vec![self.head.title.clone()];
        texts.extend(self.head.lines.iter().map(Line::full));
        if let Body::List(items) = &self.body {
            texts.push(strings.uninstall_left.into());
            texts.extend(items.iter().map(Line::full));
        }
        texts.extend(self.foot.line.iter().map(Line::full));
        texts.retain(|text| !text.is_empty());
        let is_end = |c: char| ".?!…:。？！：".contains(c);
        let mut spoken = String::new();
        for text in texts {
            if !spoken.is_empty() && !spoken.ends_with(is_end) {
                spoken.push('.');
            }
            if !spoken.is_empty() {
                spoken.push(' ');
            }
            spoken.push_str(&text);
        }
        spoken.into()
    }
}

fn ready(machine: &Machine, strings: &'static Strings, welcome: Head) -> (Head, Body, Foot) {
    let version = |version: &earrust_update::Version| SharedString::from(version.to_string());
    let plan = machine.situation().map(|situation| &situation.plan);
    let installed = |version: &str| Line::new(fill(strings.setup_found, version));
    let (label, versions, line) = match plan {
        Some(Plan::Update { from }) => (
            strings.setup_update,
            Versions::Change(version(from), version(machine.version())),
            Some(installed(&from.to_string())),
        ),
        Some(Plan::Reinstall) => (
            strings.setup_reinstall,
            welcome.versions.clone(),
            Some(installed(&machine.version().to_string())),
        ),
        Some(Plan::Repair) => (
            strings.setup_repair,
            welcome.versions.clone(),
            Some(Line::new(strings.setup_damaged)),
        ),
        _ => (
            strings.setup_install,
            welcome.versions.clone(),
            machine
                .situation()
                .and_then(|situation| situation.exe.parent())
                .map(|folder| Line::with_path(strings.setup_location, folder)),
        ),
    };
    let body = machine.autostart().map_or(Body::Nothing, |on| {
        Body::Switch(SwitchFace {
            setting: Setting::Autostart,
            on,
            title: strings.autostart,
            hint: Some(strings.autostart_hint),
        })
    });
    let foot = Foot {
        primary: Some(Button::new(Action::Install, label)),
        secondary: None,
        line,
    };
    (
        Head {
            versions,
            ..welcome
        },
        body,
        foot,
    )
}

/// Why something did not work, as a sentence. `None` if the user knows, because
/// they have cancelled it.
pub fn describe(reason: &Reason, strings: &'static Strings) -> Option<SharedString> {
    Some(match reason {
        Reason::Cancelled => return None,
        Reason::NewerInstalled(_) => strings.setup_newer.into(),
        Reason::Busy => strings.setup_busy.into(),
        Reason::StillRunning => strings.setup_still_running.into(),
        Reason::NotWritable => strings.not_writable.into(),
        Reason::DiskFull => strings.setup_no_space.into(),
        Reason::OtherUser => strings.setup_other_user.into(),
        Reason::Linked => strings.setup_linked.into(),
        Reason::Other {
            code: Some(code), ..
        } => {
            // The way people search for them.
            let code = if *code < 0 {
                format!("0x{code:08X}")
            } else {
                code.to_string()
            };
            fill(strings.setup_error, &code).into()
        }
        Reason::Other { code: None, .. } => strings.setup_unexpected.into(),
    })
}

/// Why the program could not be started, in as many sentences as it takes.
fn not_started(reason: &Reason, strings: &'static Strings) -> Vec<Line> {
    let why = match reason {
        // The sentence for this is about a folder that is written to.
        Reason::NotWritable => None,
        _ => describe(reason, strings),
    };
    let what = Line::new(strings.setup_not_started);
    [what].into_iter().chain(why.map(Line::new)).collect()
}

/// About a program that could not be removed.
fn still_there(kept: &Kept, strings: &'static Strings) -> Vec<Line> {
    let reason = kept.reason.as_ref();
    let mut lines: Vec<_> = reason
        .and_then(|reason| describe(reason, strings))
        .map(Line::new)
        .into_iter()
        .collect();
    match &kept.not_restarted {
        None => lines.push(Line::new(strings.uninstall_unchanged)),
        Some(reason) => lines.extend(not_started(reason, strings)),
    }
    lines
}

fn explain(failure: &Failure, strings: &'static Strings) -> Vec<Line> {
    let mut lines: Vec<_> = describe(&failure.reason, strings)
        .map(Line::new)
        .into_iter()
        .collect();
    if let Recovery::Incomplete { backup } = &failure.recovery {
        lines.push(Line::new(strings.setup_not_undone));
        lines.extend(
            backup
                .as_ref()
                .map(|backup| Line::with_path(strings.setup_backup, backup)),
        );
    }
    lines
}

/// What could not be removed, in plain words. `None` for the program itself,
/// which has a screen of its own.
pub fn leftover(left: &Left, strings: &'static Strings) -> Option<Line> {
    Some(match left {
        Left::Program(_) | Left::NotRestarted(_) => return None,
        Left::Running => Line::new(strings.left_running),
        Left::Startup(_) => Line::new(strings.left_startup),
        Left::Shortcut(_) => Line::new(strings.left_shortcut),
        Left::Settings(_) => Line::new(strings.left_settings),
        Left::FilesInUse(files) => {
            // They are all next to the program.
            let folder = files.first().and_then(|file| file.parent());
            Line::with_path(strings.left_in_use, folder.unwrap_or(Path::new("")))
        }
        Left::FolderWithFiles(folder) => Line::with_path(strings.left_own_files, folder),
        Left::EmptyFolder(folder) => Line::with_path(strings.left_folder, folder),
        Left::Registration(_) => Line::new(strings.left_entry),
        Left::ForeignFolder(folder) => Line::with_path(strings.uninstall_foreign, folder),
    })
}

#[cfg(test)]
mod tests;
