//! Decides which [`ThemeInput`] is in effect: what the system reports, with
//! the developer overrides from the command line applied on top.

use gpui::Rgba;

use super::input::{Accent, HighContrastColors, Mode, ThemeInput};
use super::tokens::Theme;

/// Overrides from the command line; the default overrides nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ThemeOverrides {
    pub mode: Option<Mode>,
    pub accent: Option<Rgba>,
    /// Use the built-in contrast palette.
    pub high_contrast: bool,
    pub no_transparency: bool,
    pub reduce_motion: bool,
    pub text_scale: Option<f32>,
}

/// Holds the latest system input. Feed changes in through [`Self::update`].
#[derive(Clone, Copy, Debug)]
pub struct ThemeSource {
    system: ThemeInput,
    /// The app's own "Animations" setting.
    animations: bool,
    overrides: ThemeOverrides,
}

impl ThemeSource {
    pub fn new(system: ThemeInput, animations: bool, overrides: ThemeOverrides) -> Self {
        Self {
            system,
            animations,
            overrides,
        }
    }

    /// Replaces the system input; returns the new theme if anything changed.
    pub fn update(&mut self, system: ThemeInput) -> Option<Theme> {
        let before = self.theme();
        self.system = system;
        let after = self.theme();
        (before != after).then_some(after)
    }

    pub fn set_animations(&mut self, animations: bool) {
        self.animations = animations;
    }

    /// Switches between light and dark, for checking live theme changes.
    pub fn flip_mode(&mut self) {
        self.overrides.mode = Some(match self.effective().mode {
            Mode::Dark => Mode::Light,
            Mode::Light => Mode::Dark,
        });
    }

    pub fn theme(&self) -> Theme {
        Theme {
            reduce_motion: !self.animations || self.overrides.reduce_motion,
            ..Theme::from_input(&self.effective())
        }
    }

    fn effective(&self) -> ThemeInput {
        let ThemeOverrides {
            mode,
            accent,
            high_contrast,
            no_transparency,
            text_scale,
            ..
        } = self.overrides;
        ThemeInput {
            mode: mode.unwrap_or(self.system.mode),
            taskbar_mode: mode.unwrap_or(self.system.taskbar_mode),
            accent: accent.map_or(self.system.accent, Accent::from_base),
            high_contrast: if high_contrast {
                Some(HighContrastColors::sample())
            } else {
                self.system.high_contrast
            },
            transparency: self.system.transparency && !no_transparency,
            text_scale: text_scale.unwrap_or(self.system.text_scale),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::color::hex;
    use super::*;

    #[test]
    fn system_changes_produce_a_new_theme_once() {
        let mut source = ThemeSource::new(ThemeInput::default(), true, ThemeOverrides::default());
        let light = ThemeInput {
            mode: Mode::Light,
            ..ThemeInput::default()
        };
        assert_eq!(source.update(light).map(|t| t.mode), Some(Mode::Light));
        assert_eq!(source.update(light), None);
    }

    #[test]
    fn motion_follows_the_setting_and_the_flag() {
        let theme = |animations, reduce_motion| {
            let overrides = ThemeOverrides {
                reduce_motion,
                ..ThemeOverrides::default()
            };
            ThemeSource::new(ThemeInput::default(), animations, overrides).theme()
        };
        assert!(!theme(true, false).reduce_motion);
        assert!(theme(false, false).reduce_motion);
        assert!(theme(true, true).reduce_motion);
        let mut source = ThemeSource::new(ThemeInput::default(), true, ThemeOverrides::default());
        source.set_animations(false);
        assert!(source.theme().reduce_motion);
    }

    #[test]
    fn overrides_win_over_the_system() {
        let overrides = ThemeOverrides {
            mode: Some(Mode::Light),
            accent: Some(hex(0xff0000)),
            reduce_motion: true,
            ..ThemeOverrides::default()
        };
        let mut source = ThemeSource::new(ThemeInput::default(), true, overrides);
        assert_eq!(source.theme().mode, Mode::Light);
        assert!(source.theme().reduce_motion);
        assert!(
            source
                .update(ThemeInput {
                    accent: Accent::from_base(hex(0x00ff00)),
                    ..ThemeInput::default()
                })
                .is_none()
        );
    }
}
