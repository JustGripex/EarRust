//! The design tokens every view reads. Built by one pure function from a
//! [`ThemeInput`]; view code never contains a literal color.

use gpui::{Pixels, Rgba, px};

use super::color::{WHITE, alpha, contrast, ensure_contrast, hex, mix, over, readable_on};
use super::input::{HighContrastColors, Mode, ThemeInput};

/// Fully transparent, for states that paint nothing.
const NONE: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};

/// Smallest contrast we accept for running text and for graphical controls.
const TEXT_CONTRAST: f32 = 4.5;
const CONTROL_CONTRAST: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub mode: Mode,
    pub taskbar_mode: Mode,
    pub high_contrast: bool,
    /// Whether the window should ask for a system backdrop behind `surface`.
    pub backdrop: bool,
    pub reduce_motion: bool,
    pub color: Colors,
    pub metric: Metrics,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// Window background; translucent when a backdrop sits behind it.
    pub surface: Rgba,
    /// Opaque equivalent of `surface`, for thumbs and other cut-outs.
    pub surface_solid: Rgba,
    /// Outline of the whole flyout.
    pub outline: Rgba,
    pub card: Rgba,
    pub card_border: Rgba,
    pub divider: Rgba,

    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,

    pub accent: Rgba,
    pub on_accent: Rgba,

    pub row_hover: Rgba,
    pub control_hover: Rgba,
    pub control_pressed: Rgba,
    pub control_border: Rgba,
    /// Icon and text colors on top of `control_hover`/`control_pressed`.
    pub on_control_hover: Rgba,

    pub selection: Rgba,
    pub on_selection: Rgba,

    pub chip: Rgba,
    pub chip_border: Rgba,

    pub slider_track: Rgba,
    /// Filled part of a slider while nothing plays.
    pub slider_fill: Rgba,
    /// Filled part of a muted slider.
    pub slider_fill_muted: Rgba,
    pub slider_thumb: Rgba,
    pub slider_thumb_border: Rgba,

    /// Live level, painted over `slider_fill`.
    pub meter: Rgba,
    /// Unlit part of the standalone stereo meter.
    pub meter_track: Rgba,
    /// Loud, and close to clipping: the meter heats up toward its end.
    pub meter_warm: Rgba,
    pub meter_hot: Rgba,

    pub state_idle: Rgba,
    pub muted_icon: Rgba,
    pub focus_ring: Rgba,
    pub scrollbar: Rgba,

    pub tray_icon: Rgba,
}

/// Sizes in logical pixels. Text-bearing sizes already include the text scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub text_scale: f32,
    pub radius_card: Pixels,
    pub radius_control: Pixels,
    pub text_numeral: Pixels,
    pub text_unit: Pixels,
    pub text_body: Pixels,
    pub text_small: Pixels,
    pub text_icon: Pixels,
}

impl gpui::Global for Theme {}

impl Theme {
    /// Derives every token from the system's appearance settings. Motion is on;
    /// whether it is depends on the app's own settings.
    pub fn from_input(input: &ThemeInput) -> Self {
        let color = match &input.high_contrast {
            Some(palette) => high_contrast_colors(palette, input.taskbar_mode),
            None => standard_colors(input),
        };
        Self {
            mode: input.mode,
            taskbar_mode: input.taskbar_mode,
            high_contrast: input.high_contrast.is_some(),
            backdrop: input.transparency && input.high_contrast.is_none(),
            reduce_motion: false,
            color,
            metric: metrics(input.text_scale),
        }
    }

    /// The tint used for an app's letter avatar. Contrast themes get plain
    /// system colors; otherwise the hue is derived from `seed`.
    pub fn avatar(&self, seed: &str) -> (Rgba, Rgba) {
        if self.high_contrast {
            return (self.color.card, self.color.text);
        }
        // FNV-1a keeps the color of an app stable across runs.
        let hash = seed.bytes().fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        let hue = gpui::hsla((hash % 360) as f32 / 360.0, 0.55, 0.55, 1.0).to_rgb();
        let card = over(self.color.card, self.color.surface_solid);
        let fill = over(alpha(hue, 0.20), card);
        (fill, ensure_contrast(hue, fill, TEXT_CONTRAST))
    }
}

fn metrics(text_scale: f32) -> Metrics {
    let scale = if text_scale.is_finite() {
        text_scale.clamp(1.0, 2.25)
    } else {
        1.0
    };
    Metrics {
        text_scale: scale,
        radius_card: px(8.0),
        radius_control: px(6.0),
        text_numeral: px(44.0 * scale),
        text_unit: px(16.0 * scale),
        text_body: px(13.0 * scale),
        text_small: px(12.0 * scale),
        text_icon: px(15.0 * scale),
    }
}

fn standard_colors(input: &ThemeInput) -> Colors {
    let dark = input.mode == Mode::Dark;

    // Warm neutrals: near-black charcoal in dark, warm paper in light.
    let (surface_solid, ink) = if dark {
        (hex(0x231f1e), WHITE)
    } else {
        (hex(0xf4f0ee), hex(0x1c1412))
    };
    let surface = match (input.transparency, dark) {
        (false, _) => surface_solid,
        (true, true) => alpha(hex(0x1e1918), 0.72),
        (true, false) => alpha(hex(0xf7f3f1), 0.68),
    };
    let card = if dark {
        alpha(WHITE, 0.045)
    } else {
        alpha(WHITE, 0.72)
    };
    let card_solid = over(card, surface_solid);
    let tint = |a: f32| alpha(ink, a);

    let accent = input.accent.on(input.mode, card_solid, TEXT_CONTRAST);

    let text = if dark { hex(0xf7f3f1) } else { hex(0x1f1816) };
    let text_secondary = if dark { hex(0xc9c1be) } else { hex(0x574d49) };
    let text_muted = ensure_contrast(
        if dark { hex(0xaea5a2) } else { hex(0x736863) },
        card_solid,
        TEXT_CONTRAST,
    );

    let slider_track = if dark {
        alpha(WHITE, 0.14)
    } else {
        alpha(ink, 0.16)
    };
    let track_solid = over(slider_track, card_solid);
    // The resting fill must stay distinguishable from the track, yet leave
    // headroom for the brighter live level painted on top of it.
    let slider_fill = ensure_contrast(mix(track_solid, accent, 0.55), track_solid, 1.9);

    Colors {
        surface,
        surface_solid,
        outline: if dark {
            alpha(WHITE, 0.10)
        } else {
            alpha(ink, 0.12)
        },
        card,
        card_border: if dark {
            alpha(WHITE, 0.075)
        } else {
            alpha(ink, 0.075)
        },
        divider: tint(0.07),

        text,
        text_secondary,
        text_muted,

        accent,
        on_accent: readable_on(accent),

        row_hover: tint(if dark { 0.045 } else { 0.035 }),
        control_hover: tint(if dark { 0.08 } else { 0.06 }),
        control_pressed: tint(if dark { 0.045 } else { 0.10 }),
        control_border: tint(0.10),
        on_control_hover: text,

        selection: tint(if dark { 0.075 } else { 0.06 }),
        on_selection: text,

        chip: tint(if dark { 0.06 } else { 0.05 }),
        chip_border: tint(0.08),

        slider_track,
        slider_fill,
        slider_fill_muted: over(tint(0.30), card_solid),
        slider_thumb: accent,
        slider_thumb_border: if dark { hex(0x3b3533) } else { WHITE },

        meter: accent,
        meter_track: slider_track,
        meter_warm: ensure_contrast(
            if dark { hex(0xffb454) } else { hex(0xc77700) },
            card_solid,
            CONTROL_CONTRAST,
        ),
        meter_hot: ensure_contrast(
            if dark { hex(0xff6b5e) } else { hex(0xc42b1c) },
            card_solid,
            CONTROL_CONTRAST,
        ),

        state_idle: ensure_contrast(
            if dark { hex(0x7d7471) } else { hex(0x8f8580) },
            card_solid,
            CONTROL_CONTRAST,
        ),
        muted_icon: ensure_contrast(
            if dark { hex(0xff8f80) } else { hex(0xb3261e) },
            card_solid,
            TEXT_CONTRAST,
        ),
        focus_ring: text,
        scrollbar: tint(0.28),

        tray_icon: tray_icon_color(input.taskbar_mode),
    }
}

/// Contrast themes only ever use the palette the user picked, with solid
/// fills and visible borders instead of tints.
fn high_contrast_colors(palette: &HighContrastColors, taskbar_mode: Mode) -> Colors {
    let HighContrastColors {
        window,
        window_text,
        highlight,
        highlight_text,
        button_text,
        gray_text,
        ..
    } = *palette;
    Colors {
        surface: window,
        surface_solid: window,
        outline: window_text,
        card: window,
        card_border: window_text,
        divider: window_text,

        text: window_text,
        text_secondary: window_text,
        text_muted: window_text,

        accent: highlight,
        on_accent: highlight_text,

        // Rows keep their background so text on them stays window_text.
        row_hover: NONE,
        control_hover: highlight,
        control_pressed: highlight,
        control_border: button_text,
        on_control_hover: highlight_text,

        selection: highlight,
        on_selection: highlight_text,

        chip: window,
        chip_border: window_text,

        slider_track: gray_text,
        slider_fill: window_text,
        slider_fill_muted: gray_text,
        slider_thumb: button_text,
        slider_thumb_border: window,

        meter: highlight,
        meter_track: gray_text,
        meter_warm: highlight,
        meter_hot: highlight,

        state_idle: gray_text,
        muted_icon: button_text,
        focus_ring: highlight,
        scrollbar: window_text,

        // The taskbar follows the contrast theme too.
        tray_icon: if contrast(window_text, window) >= CONTROL_CONTRAST {
            window_text
        } else {
            tray_icon_color(taskbar_mode)
        },
    }
}

fn tray_icon_color(taskbar: Mode) -> Rgba {
    match taskbar {
        Mode::Dark => WHITE,
        Mode::Light => super::color::BLACK,
    }
}

#[cfg(test)]
mod tests {
    use super::super::color::BLACK;
    use super::super::input::Accent;
    use super::*;

    fn input(mode: Mode, transparency: bool) -> ThemeInput {
        ThemeInput {
            mode,
            transparency,
            ..ThemeInput::default()
        }
    }

    /// Opaque colors text can end up on: plain surface, card, hovered row.
    fn backgrounds(theme: &Theme) -> Vec<Rgba> {
        let color = &theme.color;
        // The DWM material behind a translucent surface is itself tinted, so
        // these bracket what can realistically shine through.
        let behind: &[Rgba] = match (theme.backdrop, theme.mode) {
            (false, _) => &[BLACK],
            (true, Mode::Dark) => &[BLACK, hex(0x4a4a4a)],
            (true, Mode::Light) => &[hex(0xcfcfcf), WHITE],
        };
        behind
            .iter()
            .flat_map(|b| {
                let surface = over(color.surface, *b);
                let card = over(color.card, surface);
                [
                    surface,
                    card,
                    over(color.row_hover, card),
                    over(color.chip, card),
                    over(color.control_hover, card),
                ]
            })
            .collect()
    }

    fn accents() -> [Accent; 6] {
        [
            Accent::default(),
            Accent::from_base(hex(0xffb900)),
            Accent::from_base(hex(0x4a51a8)),
            Accent::from_base(hex(0xe81123)),
            Accent::from_base(BLACK),
            Accent::from_base(WHITE),
        ]
    }

    #[test]
    fn text_is_readable_in_light_and_dark() {
        for mode in [Mode::Light, Mode::Dark] {
            for transparency in [true, false] {
                let theme = Theme::from_input(&input(mode, transparency));
                for background in backgrounds(&theme) {
                    for (name, text, minimum) in [
                        ("text", theme.color.text, 7.0),
                        ("secondary", theme.color.text_secondary, 4.5),
                        ("muted", theme.color.text_muted, 3.9),
                    ] {
                        let ratio = contrast(text, background);
                        assert!(
                            ratio >= minimum,
                            "{mode:?} {transparency} {name}: {ratio:.2} on {background:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn any_accent_stays_visible_on_cards() {
        for mode in [Mode::Light, Mode::Dark] {
            for accent in accents() {
                let theme = Theme::from_input(&ThemeInput {
                    accent,
                    ..input(mode, false)
                });
                let card = over(theme.color.card, theme.color.surface_solid);
                assert!(
                    contrast(theme.color.accent, card) >= 4.5,
                    "{mode:?} {accent:?}"
                );
                assert!(
                    contrast(theme.color.on_accent, theme.color.accent) >= 4.5,
                    "{mode:?} {accent:?}"
                );
                let track = over(theme.color.slider_track, card);
                assert!(
                    contrast(theme.color.slider_fill, track) >= 1.9,
                    "{mode:?} {accent:?}"
                );
                for heat in [theme.color.meter_warm, theme.color.meter_hot] {
                    assert!(contrast(heat, card) >= 3.0, "{mode:?}");
                }
                assert!(
                    contrast(theme.color.slider_thumb, card) >= 3.0,
                    "{mode:?} {accent:?}"
                );
            }
        }
    }

    #[test]
    fn high_contrast_uses_only_the_palette() {
        let palette = HighContrastColors::sample();
        let theme = Theme::from_input(&ThemeInput {
            high_contrast: Some(palette),
            ..ThemeInput::default()
        });
        assert!(theme.high_contrast);
        assert!(!theme.backdrop, "contrast themes must not be translucent");
        assert_eq!(theme.color.surface, palette.window);
        assert_eq!(theme.color.text, palette.window_text);
        assert_eq!(theme.color.selection, palette.highlight);
        assert_eq!(theme.color.on_selection, palette.highlight_text);
        assert!(contrast(theme.color.text, theme.color.surface) >= 7.0);
        assert!(contrast(theme.color.on_control_hover, theme.color.control_hover) >= 4.5);
        assert!(contrast(theme.color.muted_icon, theme.color.card) >= 4.5);
    }

    #[test]
    fn high_contrast_follows_a_light_palette_too() {
        let palette = HighContrastColors {
            window: WHITE,
            window_text: BLACK,
            ..HighContrastColors::sample()
        };
        let theme = Theme::from_input(&ThemeInput {
            high_contrast: Some(palette),
            ..ThemeInput::default()
        });
        assert_eq!(theme.color.tray_icon, BLACK);
        assert_eq!(theme.color.surface, WHITE);
    }

    #[test]
    fn transparency_off_makes_the_surface_solid() {
        for mode in [Mode::Light, Mode::Dark] {
            assert_eq!(Theme::from_input(&input(mode, false)).color.surface.a, 1.0);
            assert!(Theme::from_input(&input(mode, true)).color.surface.a < 1.0);
        }
    }

    #[test]
    fn tray_icon_follows_the_taskbar_not_the_app() {
        let mixed = ThemeInput {
            mode: Mode::Dark,
            taskbar_mode: Mode::Light,
            ..ThemeInput::default()
        };
        assert_eq!(Theme::from_input(&mixed).color.tray_icon, BLACK);
    }

    #[test]
    fn text_scale_is_bounded() {
        for (scale, expected) in [(0.5, 1.0), (1.5, 1.5), (9.0, 2.25), (f32::NAN, 1.0)] {
            let theme = Theme::from_input(&ThemeInput {
                text_scale: scale,
                ..ThemeInput::default()
            });
            assert_eq!(theme.metric.text_scale, expected);
        }
    }

    #[test]
    fn avatar_letters_are_readable_and_stable() {
        for mode in [Mode::Light, Mode::Dark] {
            let theme = Theme::from_input(&input(mode, false));
            for app in ["discord", "steam", "msedge", "claude", "spotify"] {
                let (fill, letter) = theme.avatar(app);
                assert!(contrast(letter, fill) >= 4.5);
                assert_eq!(theme.avatar(app), (fill, letter));
            }
        }
    }
}
