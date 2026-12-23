//! Translates what `earrust-theme` reads from Windows into a [`ThemeInput`].

use earrust_theme::{ColorMode, HighContrastColors as SystemContrast, SystemTheme};
use gpui::Rgba;

use super::input::{Accent, HighContrastColors, Mode, ThemeInput};

impl From<&SystemTheme> for ThemeInput {
    /// `animations_enabled` is left out on purpose: motion is governed by the
    /// app's own setting only.
    fn from(system: &SystemTheme) -> Self {
        let accent = &system.accent;
        Self {
            mode: mode(system.app_mode),
            taskbar_mode: mode(system.system_mode),
            accent: Accent {
                light2: color(accent.light2),
                light3: color(accent.light3),
                dark1: color(accent.dark1),
                dark2: color(accent.dark2),
                dark3: color(accent.dark3),
            },
            high_contrast: system.high_contrast.as_ref().map(contrast),
            transparency: system.transparency_effects,
            text_scale: system.text_scale,
        }
    }
}

fn mode(mode: ColorMode) -> Mode {
    if mode.is_dark() {
        Mode::Dark
    } else {
        Mode::Light
    }
}

fn color(color: earrust_theme::Rgba) -> Rgba {
    let channel = |c: u8| f32::from(c) / 255.0;
    Rgba {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
        a: channel(color.a),
    }
}

fn contrast(colors: &SystemContrast) -> HighContrastColors {
    HighContrastColors {
        window: color(colors.window),
        window_text: color(colors.window_text),
        highlight: color(colors.highlight),
        highlight_text: color(colors.highlight_text),
        button_face: color(colors.button_face),
        button_text: color(colors.button_text),
        gray_text: color(colors.gray_text),
        hotlight: color(colors.hotlight),
    }
}

#[cfg(test)]
mod tests {
    use earrust_theme::AccentPalette;

    use super::super::color::hex;
    use super::*;

    fn system() -> SystemTheme {
        SystemTheme {
            app_mode: ColorMode::Dark,
            system_mode: ColorMode::Light,
            accent: AccentPalette::WINDOWS_BLUE,
            accent_on_surfaces: false,
            high_contrast: None,
            transparency_effects: false,
            animations_enabled: false,
            text_scale: 1.5,
        }
    }

    #[test]
    fn everything_but_the_animation_setting_is_adopted() {
        let input = ThemeInput::from(&system());
        assert_eq!(input.mode, Mode::Dark);
        assert_eq!(input.taskbar_mode, Mode::Light);
        assert_eq!(input.accent.light2, hex(0x4cc2ff));
        assert_eq!(input.accent.dark1, hex(0x0067c0));
        assert!(!input.transparency);
        assert_eq!(input.text_scale, 1.5);
        let animated = SystemTheme {
            animations_enabled: true,
            ..system()
        };
        assert_eq!(ThemeInput::from(&animated), input);
    }

    #[test]
    fn contrast_colors_keep_their_roles() {
        let white = earrust_theme::Rgba::WHITE;
        let black = earrust_theme::Rgba::BLACK;
        let colors = SystemContrast {
            window: black,
            window_text: white,
            highlight: white,
            highlight_text: black,
            button_face: black,
            button_text: white,
            gray_text: white,
            hotlight: white,
        };
        let input = ThemeInput::from(&SystemTheme {
            high_contrast: Some(colors),
            ..system()
        });
        let mapped = input.high_contrast.expect("contrast theme");
        assert_eq!(mapped.window, hex(0x000000));
        assert_eq!(mapped.highlight_text, hex(0x000000));
        assert_eq!(mapped.window_text, hex(0xffffff));
    }
}
