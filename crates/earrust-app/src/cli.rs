//! Command-line flags. Most exist for development: verifying themes, layouts
//! and updates without touching any Windows setting or the instance the user
//! has running. None of them is needed for daily use.
//!
//! There are two exceptions. An old version starts the new one with
//! [`HANDOVER_FLAG`], and the real program passes on nothing else; development
//! runs add their own flags, so that the new version runs in the same mode.
//! And `--install`, `--uninstall` and `--quiet` make the program its own setup:
//! Windows and package managers start it with them, so they never change.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use earrust_update::{Endpoint, HANDOVER_FLAG, Version};

use crate::engine::Source;
use crate::setup::ui::{self, preview::Page};
use crate::setup::{Computer, QUIET, SANDBOX, Setup, UNINSTALL};
use crate::strings::{LANGUAGES, Translation};
use crate::theme::color::parse_hex;
use crate::theme::{Mode, ThemeOverrides};

const USAGE: &str = "\
EarRust - per-app volume mixer

    --show                Open the flyout at once and keep it open without focus
    --settings            The same, but on the settings page
    --demo                Use fake devices and apps; never touches real audio
    --demo-empty          The same without any playback device
    --read-only           Use the real devices, but drop every change
    --theme light|dark    Override the app and taskbar mode
    --cycle-theme         Flip between light and dark every two seconds
    --accent #RRGGBB      Override the accent color
    --high-contrast       Use a built-in contrast theme
    --no-transparency     Pretend transparency effects are off
    --reduce-motion       Turn animations off regardless of the settings
    --text-scale <n>      Override the text size, 1.0 to 2.25
    --lang <tag>          Override the display language:
                          {languages}
    --config <path>       Use this settings file instead of the user's
    --timings             Report how long opening the flyout takes
    --setup-page <page>   Show only a window of the setup, with a pretended
                          computer behind it: install:<preset> or
                          uninstall:<preset>, and :<state> to jump ahead, as in
                          install:fresh or uninstall:same:removed. @<height> at
                          the end pretends that the screen is no higher than
                          that, from 300 to 2000, as in install:fresh@465

    --install             Install EarRust for the current user, or update the
                          copy that is installed. A program whose file name
                          begins with EarRustSetup does this by itself
    --uninstall           Remove the installed copy. The settings stay, unless
                          the user decides otherwise

The flags for the language, the text size, animations and colors go with these
two as well. The following ones need one of them, or a program with that name:

    --quiet               Without a window. The exit code is 0 if it is done, 1
                          if it failed, 1618 if another setup or an update is
                          running, and 1638 if a newer version is installed
    --sandbox <folder>    Do everything in this folder instead of on the real
                          computer, to try it out

Only together with --demo, --demo-empty, --read-only or --config:

    --update-source <url> Get updates from a test server, http://127.0.0.1:<port>.
                          This replaces the program that is running
    --pretend-version <v> Compare releases with this version instead of the own";

pub fn usage() -> String {
    let tags: Vec<_> = LANGUAGES.iter().map(|language| language.tag).collect();
    USAGE.replace("{languages}", &tags.join(", "))
}

/// Not passed on to the version that takes over: it starts out of sight, as
/// itself, and with a hand-over of its own.
const NOT_INHERITED: [&str; 9] = [
    "--show",
    "--settings",
    "--setup-page",
    "--pretend-version",
    INSTALL,
    UNINSTALL,
    QUIET,
    SANDBOX,
    HANDOVER_FLAG,
];

const INSTALL: &str = "--install";

const SETUP_FLAGS: [&str; 4] = [INSTALL, UNINSTALL, QUIET, SANDBOX];

/// What a setup can look like, too. All other flags are about the app.
const LOOKS: [&str; 7] = [
    "--theme",
    "--accent",
    "--high-contrast",
    "--no-transparency",
    "--reduce-motion",
    "--text-scale",
    "--lang",
];

/// Whether this program is a setup, going by the name of its file: it is
/// published a second time as `EarRustSetup.exe`, and a browser makes
/// `EarRustSetup (1).exe` of that.
pub fn is_setup(exe: &Path) -> bool {
    const NAME: &str = "earrustsetup";
    let name = exe.file_stem().unwrap_or_default().to_string_lossy();
    // Not in the middle of a letter, or it is another name.
    let start = name.get(..NAME.len());
    start.is_some_and(|start| start.eq_ignore_ascii_case(NAME))
}

/// What this process is there for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// The mixer in the notification area.
    App,
    /// Development only: a window of the setup with a pretended computer.
    Preview(Page),
    /// Installs or uninstalls, and never becomes the app.
    Setup(Setup),
}

/// The flags for a setup, as they were given.
#[derive(Clone, Debug, Default)]
struct SetupFlags {
    install: bool,
    uninstall: bool,
    quiet: bool,
    sandbox: Option<PathBuf>,
}

impl SetupFlags {
    fn first(&self) -> Option<&'static str> {
        [
            (INSTALL, self.install),
            (UNINSTALL, self.uninstall),
            (QUIET, self.quiet),
            (SANDBOX, self.sandbox.is_some()),
        ]
        .into_iter()
        .find_map(|(flag, is_given)| is_given.then_some(flag))
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Flip between light and dark every two seconds.
    pub cycle_theme: bool,
    /// Open immediately, without taking the focus, and stay open.
    pub show: bool,
    /// Open on the settings page; comes with `show`.
    pub settings: bool,
    pub source: Source,
    pub theme: ThemeOverrides,
    pub language: Option<&'static Translation>,
    pub config: Option<PathBuf>,
    pub timings: bool,
    /// Process id of the version that started this one to take over from it.
    pub after_update: Option<u32>,
    pub update_source: Option<Endpoint>,
    pub pretend_version: Option<Version>,
    pub task: Task,
    /// What a new version is started with, so that it runs in the same mode.
    pub relaunch_args: Vec<OsString>,
    read_only: bool,
    /// `--config` was given, even if it could not be used.
    own_config: bool,
    setup_page: Option<Page>,
    setup: SetupFlags,
}

impl Options {
    /// Runs apart from the instance the user may have running.
    pub fn is_development(&self) -> bool {
        self.source != Source::System || self.own_config
    }

    /// Strict, so that a typing mistake does not go unnoticed. But a version
    /// that takes over must come up whatever the old one says, which may know
    /// flags that no longer exist: then mistakes are reported and left out.
    ///
    /// Every future version has to do the same. See [`HANDOVER_FLAG`].
    ///
    /// `is_setup` is what the [name of the program](is_setup) says.
    pub fn parse_as<A: Into<OsString>>(
        is_setup: bool,
        args: impl IntoIterator<Item = A>,
    ) -> Result<Self, String> {
        let mut args: VecDeque<OsString> = args.into_iter().map(Into::into).collect();
        // Wherever it is: the old version puts it last.
        let is_hand_over = args.iter().any(|arg| arg == HANDOVER_FLAG);
        let check = |result: Result<(), String>| match result {
            Err(mistake) if is_hand_over => {
                eprintln!("earrust: ignored: {mistake}");
                Ok(())
            }
            result => result,
        };

        let mut options = Self {
            cycle_theme: false,
            show: false,
            settings: false,
            source: Source::System,
            theme: ThemeOverrides::default(),
            language: None,
            config: None,
            timings: false,
            after_update: None,
            update_source: None,
            pretend_version: None,
            task: Task::App,
            relaunch_args: Vec::new(),
            read_only: false,
            own_config: false,
            setup_page: None,
            setup: SetupFlags::default(),
        };
        // The first flag that only means something to the app.
        let mut for_app = None;
        while let Some(arg) = args.pop_front() {
            // What is not used as a value is looked at as a flag of its own.
            check(options.take(&arg, args.front()).map(|value| {
                let is_inherited = !NOT_INHERITED.iter().any(|flag| arg == *flag);
                let has_value = value.is_some();
                let mut for_setup = LOOKS.iter().chain(&SETUP_FLAGS);
                if for_app.is_none() && !for_setup.any(|flag| arg == *flag) {
                    for_app = Some(arg.clone());
                }
                if is_inherited {
                    options.relaunch_args.push(arg);
                    options.relaunch_args.extend(value);
                }
                if has_value {
                    args.pop_front();
                }
            }))?;
        }

        // In whatever order the flags came: fakes need no protection.
        if options.read_only && options.source == Source::System {
            options.source = Source::SystemReadOnly;
        }
        if !options.is_development() {
            // The real program only ever trusts GitHub and its own version.
            let is_given = [
                ("--update-source", options.update_source.take().is_some()),
                (
                    "--pretend-version",
                    options.pretend_version.take().is_some(),
                ),
            ];
            for (flag, _) in is_given.into_iter().filter(|(_, is_given)| *is_given) {
                check(Err(format!("{flag} is for development runs, see below")))?;
            }
            // What is not said cannot be misunderstood by a later version.
            options.relaunch_args.clear();
        }
        options.task = match options.decide(is_setup, is_hand_over, for_app.as_deref()) {
            Ok(task) => task,
            Err(mistake) => {
                check(Err(mistake))?;
                Task::App
            }
        };
        Ok(options)
    }

    /// For a program with a name like any other.
    #[cfg(test)]
    pub fn parse<A: Into<OsString>>(args: impl IntoIterator<Item = A>) -> Result<Self, String> {
        Self::parse_as(false, args)
    }

    /// `for_app` is a flag that makes no sense for a setup. Whoever gives one
    /// wants something else than a setup, so there is none.
    fn decide(
        &self,
        is_setup: bool,
        is_hand_over: bool,
        for_app: Option<&OsStr>,
    ) -> Result<Task, String> {
        let flags = &self.setup;
        let given = flags.first();
        let page = self.setup_page.filter(|_| self.after_update.is_none());
        let without_setup = page.map_or(Task::App, Task::Preview);
        if is_hand_over {
            // The old version waits for the app, whatever the file is called:
            // somebody can have renamed it. A setup would never report in.
            return match given {
                Some(flag) => Err(format!("{flag} cannot follow an update")),
                None => Ok(without_setup),
            };
        }
        if page.is_some() {
            return match given {
                Some(flag) => Err(format!("{flag} does not go with --setup-page")),
                // Touches nothing, so it may have any name.
                None => Ok(without_setup),
            };
        }
        let mode = match (flags.install, flags.uninstall) {
            (true, true) => return Err(format!("either {INSTALL} or {UNINSTALL}")),
            (_, true) => ui::Mode::Uninstall,
            (true, _) => ui::Mode::Install,
            _ if is_setup => ui::Mode::Install,
            _ => {
                return match given {
                    Some(flag) => Err(format!("{flag} needs {INSTALL} or {UNINSTALL}")),
                    None => Ok(Task::App),
                };
            }
        };
        if let Some(flag) = for_app {
            let flag = flag.to_string_lossy();
            return Err(format!("{flag} is not for installing or uninstalling"));
        }
        let sandbox = flags.sandbox.clone();
        Ok(Task::Setup(Setup {
            mode,
            is_quiet: flags.quiet,
            computer: sandbox.map_or(Computer::Real, Computer::Sandbox),
        }))
    }

    /// Takes in one flag. Returns `next`, in the form to pass on, if that was
    /// its value.
    fn take(&mut self, flag: &OsStr, next: Option<&OsString>) -> Result<Option<OsString>, String> {
        let name = flag.to_string_lossy();
        let value = || {
            // The hand-over is never a value. Then one is missing before it.
            next.filter(|next| *next != HANDOVER_FLAG)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let text = || {
            let value = value()?;
            let text = value.to_str();
            text.ok_or_else(|| format!("not a text: {}", value.to_string_lossy()))
        };
        match &*name {
            "--show" => self.show = true,
            "--settings" => (self.show, self.settings) = (true, true),
            "--demo" => self.source = Source::Demo,
            "--demo-empty" => self.source = Source::DemoEmpty,
            "--read-only" => self.read_only = true,
            "--cycle-theme" => self.cycle_theme = true,
            "--timings" => self.timings = true,
            "--high-contrast" => self.theme.high_contrast = true,
            "--no-transparency" => self.theme.no_transparency = true,
            "--reduce-motion" => self.theme.reduce_motion = true,
            "--theme" => {
                self.theme.mode = Some(match text()? {
                    "light" => Mode::Light,
                    "dark" => Mode::Dark,
                    other => return Err(format!("unknown theme: {other}")),
                });
                return Ok(next.cloned());
            }
            "--accent" => {
                let text = text()?;
                let color = parse_hex(text).ok_or_else(|| format!("not a color: {text}"))?;
                self.theme.accent = Some(color);
                return Ok(next.cloned());
            }
            "--text-scale" => {
                let text = text()?;
                let scale = text.parse().map_err(|_| format!("not a number: {text}"))?;
                self.theme.text_scale = Some(scale);
                return Ok(next.cloned());
            }
            "--lang" => {
                let tag = text()?;
                let language = Translation::for_tag(tag);
                self.language =
                    Some(language.ok_or_else(|| format!("unsupported language: {tag}"))?);
                return Ok(next.cloned());
            }
            "--config" => {
                // Also without a usable value: this is not the user's instance.
                self.own_config = true;
                // A new version starts in the folder of the program, where a
                // relative path would mean another file.
                let path = std::path::absolute(value()?)
                    .map_err(|error| format!("not a usable path: {error}"))?;
                self.config = Some(path.clone());
                return Ok(Some(path.into()));
            }
            HANDOVER_FLAG => {
                let text = text()?;
                let pid = text
                    .parse()
                    .map_err(|_| format!("not a process id: {text}"))?;
                self.after_update = Some(pid);
                return Ok(next.cloned());
            }
            "--update-source" => {
                let url = text()?;
                let source =
                    Endpoint::local(url).map_err(|_| format!("not a test server: {url}"))?;
                self.update_source = Some(source);
                return Ok(next.cloned());
            }
            "--pretend-version" => {
                let text = text()?;
                let version = Version::parse(text).map_err(|_| format!("not a version: {text}"))?;
                self.pretend_version = Some(version);
                return Ok(next.cloned());
            }
            INSTALL => self.setup.install = true,
            UNINSTALL => self.setup.uninstall = true,
            QUIET => self.setup.quiet = true,
            SANDBOX => {
                // A forgotten folder must not swallow the next flag.
                let folder = value()?;
                if folder.to_string_lossy().starts_with("--") {
                    return Err(format!("{name} needs a value"));
                }
                let folder = std::path::absolute(folder)
                    .map_err(|error| format!("not a usable path: {error}"))?;
                self.setup.sandbox = Some(folder);
                return Ok(next.cloned());
            }
            "--setup-page" => {
                self.setup_page = Some(Page::parse(text()?)?);
                return Ok(next.cloned());
            }
            other => return Err(format!("unknown option: {other}")),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args)
    }

    #[test]
    fn no_flags_means_real_audio_and_no_overrides() {
        let options = parse(&[]).expect("valid");
        assert!(!options.show);
        assert_eq!(options.source, Source::System);
        assert!(!options.is_development());
        assert_eq!(options.theme, ThemeOverrides::default());
    }

    #[test]
    fn flags_are_understood() {
        let options = parse(&[
            "--show", "--demo", "--theme", "light", "--accent", "#ff8800",
        ])
        .expect("valid");
        assert!(options.show);
        assert_eq!(options.source, Source::Demo);
        assert_eq!(options.theme.mode, Some(Mode::Light));
        assert_eq!(options.theme.accent, parse_hex("ff8800"));
    }

    #[test]
    fn every_language_can_be_asked_for() {
        for language in LANGUAGES {
            let options = parse(&["--lang", language.tag]).expect("valid");
            assert_eq!(options.language, Some(language));
            assert!(usage().contains(language.tag));
        }
        assert!(!usage().contains(['{', '}']));
    }

    #[test]
    fn read_only_protects_the_real_devices() {
        for (args, source) in [
            (&["--read-only", "--show"][..], Source::SystemReadOnly),
            (&["--read-only", "--demo"], Source::Demo),
            (&["--demo", "--read-only"], Source::Demo),
        ] {
            let options = parse(args).expect("valid");
            assert_eq!(options.source, source);
            assert!(options.is_development());
        }
    }

    #[test]
    fn mistakes_are_reported() {
        for args in [
            &["--theme"][..],
            &["--theme", "blue"],
            &["--accent", "red"],
            &["--lang", "xx"],
            &["--config"],
            &["--config", ""],
            &["--nope"],
            &["--demo", "stray"],
            &["--demo", "--update-source"],
            &["--demo", "--update-source", "https://github.com"],
            &["--demo", "--update-source", "http://127.0.0.1"],
            &["--demo", "--pretend-version"],
            &["--demo", "--pretend-version", "1.0"],
            &["--setup-page"],
            &["--setup-page", "install"],
            &["--setup-page", "install:nope"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn a_page_of_the_setup_can_be_asked_for() {
        let options = parse(&["--setup-page", "install:fresh", "--lang", "tr"]).expect("valid");
        let page = Page::parse("install:fresh").expect("valid");
        assert_eq!(options.task, Task::Preview(page));
        assert_eq!(parse(&[]).expect("valid").task, Task::App);
    }

    const SOURCE: [&str; 2] = ["--update-source", "http://127.0.0.1:8080"];
    const VERSION: [&str; 2] = ["--pretend-version", "0.0.1"];

    #[test]
    fn the_real_program_cannot_be_pointed_at_other_updates() {
        for flag in [SOURCE, VERSION] {
            assert!(parse(&flag).is_err(), "{flag:?}");
            assert!(parse(&["--show", flag[0], flag[1]]).is_err(), "{flag:?}");
            for mode in ["--demo", "--demo-empty", "--read-only"] {
                // In whatever order.
                for args in [[flag[0], flag[1], mode], [mode, flag[0], flag[1]]] {
                    let options = parse(&args).expect("valid");
                    assert_eq!(options.update_source.is_some(), flag == SOURCE);
                    assert_eq!(options.pretend_version.is_some(), flag == VERSION);
                }
            }
            assert!(parse(&["--config", "x.ini", flag[0], flag[1]]).is_ok());
        }
    }

    #[test]
    fn a_hand_over_is_understood_in_every_mode() {
        for mode in [&[][..], &["--demo"], &["--read-only"]] {
            let mut args = mode.to_vec();
            args.extend([HANDOVER_FLAG, "4242"]);
            let options = parse(&args).expect("valid");
            assert_eq!(options.after_update, Some(4242));
            assert_eq!(options.is_development(), !mode.is_empty());
        }
        assert_eq!(parse(&[]).expect("valid").after_update, None);
    }

    /// Whatever else an old version says, wherever it says it.
    #[test]
    fn a_hand_over_never_fails() {
        for strange in [
            &["--future"][..],
            &["--future", "value"],
            &["--future", "--value"],
            &["stray", "--", "-x", ""],
            &["--theme", "blue"],
            &["--accent", "red"],
            &["--text-scale", "big"],
            &["--lang", "xx"],
            &["--theme"],
            &["--pretend-version"],
            &["--update-source", "https://github.com"],
        ] {
            assert!(parse(strange).is_err(), "{strange:?} without a hand-over");
            for mode in [&[][..], &["--demo"], &["--read-only"], &["--config", "x"]] {
                let hand_over = &[HANDOVER_FLAG, "7"][..];
                for args in [
                    [mode, strange, hand_over],
                    [strange, mode, hand_over],
                    [hand_over, mode, strange],
                    [strange, hand_over, mode],
                    [mode, hand_over, strange],
                ] {
                    let args = args.concat();
                    let options = parse(&args).expect("never fails");
                    assert_eq!(options.after_update, Some(7), "{args:?}");
                    assert_eq!(options.is_development(), !mode.is_empty(), "{args:?}");
                    assert_eq!(options.config.is_some(), mode.len() == 2, "{args:?}");
                    assert_eq!(options.theme, ThemeOverrides::default());
                }
            }
        }
    }

    #[test]
    fn a_hand_over_without_a_usable_id_is_a_normal_start() {
        for args in [
            &[HANDOVER_FLAG][..],
            &[HANDOVER_FLAG, "me"],
            &[HANDOVER_FLAG, "-1"],
            &[HANDOVER_FLAG, "4294967296"],
        ] {
            let options = parse(args).expect("never fails");
            assert_eq!(options.after_update, None);
            assert!(!options.is_development());
        }
        let options = parse(&[HANDOVER_FLAG, "--demo"]).expect("never fails");
        assert_eq!(options.after_update, None);
        assert_eq!(options.source, Source::Demo);
    }

    /// Otherwise a trial would go on with the user's own settings.
    #[test]
    fn a_settings_file_that_cannot_be_used_does_not_make_a_run_real() {
        for args in [
            &["--config", HANDOVER_FLAG, "7"][..],
            &["--config", "", HANDOVER_FLAG, "7"],
            &[HANDOVER_FLAG, "7", "--config"],
        ] {
            let options = parse(args).expect("never fails");
            assert_eq!(options.after_update, Some(7), "{args:?}");
            assert_eq!(options.config, None);
            assert!(options.is_development(), "{args:?}");
        }
    }

    #[test]
    fn a_hand_over_leaves_out_what_the_real_program_may_not_do() {
        let args = [SOURCE, VERSION, [HANDOVER_FLAG, "7"]].concat();
        let options = parse(&args).expect("never fails");
        assert_eq!(options.after_update, Some(7));
        assert!(options.update_source.is_none() && options.pretend_version.is_none());
    }

    #[test]
    fn arguments_need_not_be_valid_text() {
        use std::os::windows::ffi::OsStringExt;
        let odd = || OsString::from_wide(&[0xd800, 0x0078]);
        assert!(Options::parse([odd()]).is_err());
        assert!(Options::parse(["--lang".into(), odd()]).is_err());
        let options = Options::parse([odd(), HANDOVER_FLAG.into(), "7".into()]);
        assert_eq!(options.expect("never fails").after_update, Some(7));
        let options = Options::parse(["--config".into(), odd()]).expect("a path");
        assert!(options.config.is_some_and(|path| path.ends_with(odd())));
    }

    #[test]
    fn the_settings_page_opens_the_flyout() {
        let options = parse(&["--settings"]).expect("valid");
        assert!(options.show && options.settings);
        assert!(!parse(&["--show"]).expect("valid").settings);
    }

    const REAL: Computer = Computer::Real;

    fn setup(mode: ui::Mode, is_quiet: bool, computer: Computer) -> Task {
        Task::Setup(Setup {
            mode,
            is_quiet,
            computer,
        })
    }

    #[test]
    fn a_setup_goes_by_the_beginning_of_its_name() {
        let is = |name: &str| is_setup(&Path::new(r"C:\Users\Test\Downloads").join(name));
        for name in [
            "EarRustSetup.exe",
            "earrustsetup.exe",
            "earrustsetup (2).exe",
            "EarRustSetup (1).exe",
            "EarRustSetup-0.2.0.exe",
            "EARRUSTSETUP.EXE",
            "EarRustSetup",
            "EarRustSetupß.exe",
        ] {
            assert!(is(name), "{name}");
        }
        for name in [
            "earrust.exe",
            "EarRust (1).exe",
            "MyEarRustSetup.exe",
            "EarRust Setup.exe",
            "EarRustSetu.exe",
            "EarRustSetuß.exe",
            "EarRust-uninstall-1.exe",
            "setup.exe",
            "",
        ] {
            assert!(!is(name), "{name}");
        }
        // The folder has nothing to do with it.
        assert!(!is_setup(Path::new(r"C:\EarRustSetup\earrust.exe")));
    }

    #[test]
    fn the_name_of_a_setup_need_not_be_valid_text() {
        use std::os::windows::ffi::OsStringExt;
        let odd = |start: &str| {
            let name: Vec<_> = start.encode_utf16().chain([0xd800]).collect();
            is_setup(Path::new(&OsString::from_wide(&name)))
        };
        assert!(odd("EarRustSetup"));
        assert!(!odd("EarRustSetu"));
        assert!(!odd(""));
    }

    #[test]
    fn flags_and_name_decide_what_the_program_is() {
        use ui::Mode::{Install, Uninstall};
        let folder = r"C:\Try it";
        let sandbox = || Computer::Sandbox(folder.into());
        let page = || Task::Preview(Page::parse("install:fresh").expect("valid"));
        for (args, plain, named_setup) in [
            // A normal start is what it always was.
            (&[][..], Task::App, setup(Install, false, REAL)),
            (
                &["--lang", "tr", "--reduce-motion"],
                Task::App,
                setup(Install, false, REAL),
            ),
            (
                &["--install"],
                setup(Install, false, REAL),
                setup(Install, false, REAL),
            ),
            (
                &["--uninstall"],
                setup(Uninstall, false, REAL),
                setup(Uninstall, false, REAL),
            ),
            (
                &["--quiet", "--install"],
                setup(Install, true, REAL),
                setup(Install, true, REAL),
            ),
            // As in the Windows list of installed programs.
            (
                &["--uninstall", "--quiet"],
                setup(Uninstall, true, REAL),
                setup(Uninstall, true, REAL),
            ),
            (
                &["--uninstall", "--quiet", "--sandbox", folder],
                setup(Uninstall, true, sandbox()),
                setup(Uninstall, true, sandbox()),
            ),
            (
                &["--sandbox", folder, "--install", "--theme", "dark"],
                setup(Install, false, sandbox()),
                setup(Install, false, sandbox()),
            ),
            (&["--setup-page", "install:fresh"], page(), page()),
        ] {
            let task = |is_setup| Options::parse_as(is_setup, args).expect("valid").task;
            assert_eq!(task(false), plain, "{args:?}");
            assert_eq!(task(true), named_setup, "{args:?} as a setup");
        }
    }

    #[test]
    fn quiet_and_a_sandbox_need_a_setup() {
        use ui::Mode::Install;
        for args in [&["--quiet"][..], &["--sandbox", r"C:\Try"]] {
            assert!(parse(args).is_err(), "{args:?}");
            let task = Options::parse_as(true, args).expect("valid").task;
            assert!(
                matches!(task, Task::Setup(Setup { mode: Install, .. })),
                "{args:?}"
            );
        }
    }

    #[test]
    fn a_relative_sandbox_does_not_depend_on_where_the_setup_goes() {
        let task = parse(&["--install", "--sandbox", "here"])
            .expect("valid")
            .task;
        let here = std::path::absolute("here").expect("valid");
        assert_eq!(
            task,
            setup(ui::Mode::Install, false, Computer::Sandbox(here))
        );
    }

    /// Whoever asks for something else must not end up with an installation.
    #[test]
    fn a_setup_is_nothing_but_a_setup() {
        for args in [
            &["--install", "--uninstall"][..],
            &["--install", "--sandbox"],
            &["--install", "--sandbox", ""],
            // Not a folder of this name on the real computer's drive.
            &["--sandbox", "--uninstall"],
            &["--install", "--sandbox", "--quiet"],
            &["--install", "--nope"],
            &["--uninstall", "stray"],
        ] {
            for is_setup in [false, true] {
                assert!(Options::parse_as(is_setup, args).is_err(), "{args:?}");
            }
        }
        for other in [
            &["--show"][..],
            &["--settings"],
            &["--demo"],
            &["--demo-empty"],
            &["--read-only"],
            &["--config", "x.ini"],
            &["--timings"],
            &["--cycle-theme"],
        ] {
            assert!(Options::parse_as(true, other).is_err(), "{other:?}");
            for flag in ["--install", "--uninstall"] {
                for args in [[&[flag][..], other], [other, &[flag]]] {
                    assert!(parse(&args.concat()).is_err(), "{args:?}");
                }
            }
        }
        for flag in ["--install", "--uninstall", "--quiet"] {
            let args = [flag, "--setup-page", "install:fresh"];
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }

    /// The old version waits for the app. It can have any name, and a setup would
    /// be a failed start.
    #[test]
    fn a_hand_over_never_leads_to_a_setup() {
        for args in [
            &[][..],
            &["--install"],
            &["--uninstall", "--quiet"],
            &["--install", "--uninstall"],
            &["--quiet"],
            &["--sandbox", r"C:\Try"],
            &["--sandbox"],
        ] {
            for is_setup in [false, true] {
                for args in [
                    [args, &[HANDOVER_FLAG, "7"]].concat(),
                    [&[HANDOVER_FLAG, "7"], args].concat(),
                ] {
                    let options = Options::parse_as(is_setup, &args).expect("never fails");
                    assert_eq!(options.task, Task::App, "{args:?}");
                    assert_eq!(options.after_update, Some(7), "{args:?}");
                }
            }
        }
    }

    #[test]
    fn the_help_explains_a_setup() {
        for flag in SETUP_FLAGS {
            assert!(usage().contains(&format!("\n    {flag} ")), "{flag}");
        }
        assert!(LOOKS.iter().all(|flag| usage().contains(flag)));
    }

    fn relaunch(args: &[&str]) -> Vec<String> {
        let args = parse(args).expect("valid").relaunch_args;
        args.into_iter()
            .map(|arg| arg.into_string().expect("text"))
            .collect()
    }

    #[test]
    fn a_new_version_starts_hidden_in_the_same_mode() {
        // The real program passes on nothing at all.
        for args in [
            &[][..],
            &["--show", HANDOVER_FLAG, "7"],
            &["--lang", "tr", "--timings", "--theme", "dark"],
        ] {
            assert!(relaunch(args).is_empty(), "{args:?}");
        }
        assert_eq!(
            relaunch(&[
                "--demo",
                "--show",
                VERSION[0],
                VERSION[1],
                "--lang",
                "tr",
                "--settings",
                SOURCE[0],
                SOURCE[1],
                HANDOVER_FLAG,
                "7",
                "--reduce-motion",
            ]),
            [
                "--demo",
                "--lang",
                "tr",
                SOURCE[0],
                SOURCE[1],
                "--reduce-motion"
            ]
        );
        // A new version is never a setup.
        let args = ["--demo", "--quiet", "--install", "--sandbox", "x"];
        let hand_over = [&args[..], &[HANDOVER_FLAG, "7"]].concat();
        assert_eq!(relaunch(&hand_over), ["--demo"]);
        // The same again for the version after that.
        let once = relaunch(&["--demo", "--timings", "--show"]);
        let args: Vec<_> = once.iter().map(String::as_str).collect();
        assert_eq!(relaunch(&args), once);
    }

    #[test]
    fn a_new_version_uses_the_same_settings_file() {
        // A value that looks like a flag is still a value.
        for name in ["here.ini", "--show"] {
            let path = std::path::absolute(name).expect("valid");
            let path = path.to_str().expect("text");
            assert_eq!(relaunch(&["--config", name]), ["--config", path]);
        }
    }
}
