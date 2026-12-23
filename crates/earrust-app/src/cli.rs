//! Command-line flags. They only exist for development: verifying themes and
//! layouts without touching any Windows setting.

use std::path::PathBuf;

use crate::engine::Source;
use crate::strings::Strings;
use crate::theme::color::parse_hex;
use crate::theme::{Mode, ThemeOverrides};

pub const USAGE: &str = "\
EarRust - per-app volume mixer

    --show                Open the flyout at once and keep it open without focus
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
    --lang en|tr          Override the display language
    --config <path>       Use this settings file instead of the user's
    --timings             Report how long opening the flyout takes";

#[derive(Clone, Debug)]
pub struct Options {
    /// Flip between light and dark every two seconds.
    pub cycle_theme: bool,
    /// Open immediately, without taking the focus, and stay open.
    pub show: bool,
    pub source: Source,
    pub theme: ThemeOverrides,
    pub strings: Option<&'static Strings>,
    pub config: Option<PathBuf>,
    pub timings: bool,
}

impl Options {
    /// Runs apart from the instance the user may have running.
    pub fn is_development(&self) -> bool {
        self.source != Source::System || self.config.is_some()
    }

    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut options = Self {
            cycle_theme: false,
            show: false,
            source: Source::System,
            theme: ThemeOverrides::default(),
            strings: None,
            config: None,
            timings: false,
        };
        let mut read_only = false;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
            match arg.as_str() {
                "--show" => options.show = true,
                "--demo" => options.source = Source::Demo,
                "--demo-empty" => options.source = Source::DemoEmpty,
                "--read-only" => read_only = true,
                "--theme" => {
                    options.theme.mode = Some(match value()?.as_str() {
                        "light" => Mode::Light,
                        "dark" => Mode::Dark,
                        other => return Err(format!("unknown theme: {other}")),
                    });
                }
                "--accent" => {
                    let text = value()?;
                    options.theme.accent =
                        Some(parse_hex(&text).ok_or_else(|| format!("not a color: {text}"))?);
                }
                "--cycle-theme" => options.cycle_theme = true,
                "--config" => options.config = Some(value()?.into()),
                "--timings" => options.timings = true,
                "--high-contrast" => options.theme.high_contrast = true,
                "--no-transparency" => options.theme.no_transparency = true,
                "--reduce-motion" => options.theme.reduce_motion = true,
                "--text-scale" => {
                    let text = value()?;
                    options.theme.text_scale =
                        Some(text.parse().map_err(|_| format!("not a number: {text}"))?);
                }
                "--lang" => {
                    let tag = value()?;
                    options.strings = Some(
                        Strings::for_tag(&tag)
                            .ok_or_else(|| format!("unsupported language: {tag}"))?,
                    );
                }
                other => return Err(format!("unknown option: {other}")),
            }
        }
        // In whatever order the flags came: fakes need no protection.
        if read_only && options.source == Source::System {
            options.source = Source::SystemReadOnly;
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args.iter().map(ToString::to_string))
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
            &["--nope"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }
}
