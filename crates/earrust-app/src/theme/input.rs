//! What the operating system tells us about appearance, as plain data.
//!
//! This is the theme seam: anything that can fill a [`ThemeInput`] (Windows or
//! the developer flags) can drive the whole UI.

use gpui::Rgba;

use super::color::{BLACK, WHITE, contrast, ensure_contrast, hex, mix};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

/// The tints Windows derives from the accent color, as far as they are used:
/// dark surfaces take the light ones and the other way around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accent {
    pub light2: Rgba,
    pub light3: Rgba,
    pub dark1: Rgba,
    pub dark2: Rgba,
    pub dark3: Rgba,
}

impl Accent {
    /// Approximates the system's tints for callers that only know the accent.
    pub fn from_base(base: Rgba) -> Self {
        Self {
            light2: mix(base, WHITE, 0.48),
            light3: mix(base, WHITE, 0.68),
            dark1: mix(base, BLACK, 0.18),
            dark2: mix(base, BLACK, 0.36),
            dark3: mix(base, BLACK, 0.55),
        }
    }

    /// The tint for a surface: the one Fluent prescribes, or a stronger one
    /// if that would not stand out enough. Adjusted further as a last resort.
    pub fn on(&self, mode: Mode, surface: Rgba, minimum: f32) -> Rgba {
        let tints = match mode {
            Mode::Dark => &[self.light2, self.light3][..],
            Mode::Light => &[self.dark1, self.dark2, self.dark3],
        };
        tints
            .iter()
            .copied()
            .find(|tint| contrast(*tint, surface) >= minimum)
            .unwrap_or_else(|| ensure_contrast(tints[tints.len() - 1], surface, minimum))
    }
}

impl Default for Accent {
    /// The stock Windows 11 blue.
    fn default() -> Self {
        Self {
            light2: hex(0x4cc2ff),
            light3: hex(0x99ebff),
            dark1: hex(0x0067c0),
            dark2: hex(0x003e92),
            dark3: hex(0x001a68),
        }
    }
}

/// System colors of an active contrast theme, named after `GetSysColor`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighContrastColors {
    pub window: Rgba,
    pub window_text: Rgba,
    pub highlight: Rgba,
    pub highlight_text: Rgba,
    pub button_face: Rgba,
    pub button_text: Rgba,
    pub gray_text: Rgba,
    pub hotlight: Rgba,
}

impl HighContrastColors {
    /// Built-in palette behind the `--high-contrast` flag, modelled on the
    /// "Night sky" contrast theme that ships with Windows 11.
    pub fn sample() -> Self {
        Self {
            window: hex(0x000000),
            window_text: hex(0xffffff),
            highlight: hex(0xd6b4fd),
            highlight_text: hex(0x2b2b2b),
            button_face: hex(0x000000),
            button_text: hex(0xffee32),
            gray_text: hex(0xa6a6a6),
            hotlight: hex(0x8080ff),
        }
    }
}

/// Every appearance setting the UI adapts to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeInput {
    /// Mode for app surfaces ("default app mode").
    pub mode: Mode,
    /// Mode of the taskbar ("default Windows mode"); decides the tray icon color.
    pub taskbar_mode: Mode,
    pub accent: Accent,
    /// Set while a contrast theme is active; overrides everything else.
    pub high_contrast: Option<HighContrastColors>,
    /// Windows' "Transparency effects".
    pub transparency: bool,
    /// Windows' "Text size", 1.0–2.25.
    pub text_scale: f32,
}

impl Default for ThemeInput {
    fn default() -> Self {
        Self {
            mode: Mode::Dark,
            taskbar_mode: Mode::Dark,
            accent: Accent::default(),
            high_contrast: None,
            transparency: true,
            text_scale: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prescribed_tint_is_used_when_it_is_visible() {
        let accent = Accent::default();
        assert_eq!(accent.on(Mode::Dark, hex(0x2c2827), 4.5), accent.light2);
        assert_eq!(accent.on(Mode::Light, WHITE, 4.5), accent.dark1);
    }

    #[test]
    fn a_stronger_tint_steps_in_for_contrast() {
        // Yellow: the first dark tint is still too bright on white.
        let accent = Accent {
            dark1: hex(0xd8a000),
            dark2: hex(0x7a5a00),
            ..Accent::default()
        };
        assert_eq!(accent.on(Mode::Light, WHITE, 4.5), accent.dark2);
        let accent = Accent {
            light2: hex(0x404040),
            ..Accent::default()
        };
        assert_eq!(accent.on(Mode::Dark, BLACK, 4.5), accent.light3);
    }

    #[test]
    fn hopeless_tints_are_corrected() {
        let accent = Accent::from_base(BLACK);
        let dark = Accent {
            light2: BLACK,
            light3: BLACK,
            ..accent
        };
        assert!(contrast(dark.on(Mode::Dark, hex(0x202020), 4.5), hex(0x202020)) >= 4.5);
    }
}
