//! Command-line flags. They exist for development: verifying themes, layouts
//! and updates without touching any Windows setting or the instance the user
//! has running. None of them is needed for daily use.
//!
//! The exception is [`HANDOVER_FLAG`]. An old version starts the new one with
//! it, and the real program passes on nothing else; development runs add their
//! own flags, so that the new version runs in the same mode.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use earrust_update::{Endpoint, HANDOVER_FLAG, Version};

use crate::engine::Source;
use crate::setup::ui::preview::Page;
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
                          install:fresh or uninstall:same:removed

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
const NOT_INHERITED: [&str; 5] = [
    "--show",
    "--settings",
    "--setup-page",
    "--pretend-version",
    HANDOVER_FLAG,
];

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
    /// Development mode: a window of the setup instead of the app.
    pub setup_page: Option<Page>,
    /// What a new version is started with, so that it runs in the same mode.
    pub relaunch_args: Vec<OsString>,
    read_only: bool,
    /// `--config` was given, even if it could not be used.
    own_config: bool,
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
    pub fn parse<A: Into<OsString>>(args: impl IntoIterator<Item = A>) -> Result<Self, String> {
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
            setup_page: None,
            relaunch_args: Vec::new(),
            read_only: false,
            own_config: false,
        };
        while let Some(arg) = args.pop_front() {
            // What is not used as a value is looked at as a flag of its own.
            check(options.take(&arg, args.front()).map(|value| {
                let is_inherited = !NOT_INHERITED.iter().any(|flag| arg == *flag);
                let has_value = value.is_some();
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
        Ok(options)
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
        assert_eq!(options.setup_page, Page::parse("install:fresh").ok());
        assert!(parse(&[]).expect("valid").setup_page.is_none());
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
