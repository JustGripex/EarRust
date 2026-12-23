//! Plain data describing the Windows appearance settings.

use crate::color::Rgba;

/// Light or dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorMode {
    /// Dark text on light surfaces.
    Light,
    /// Light text on dark surfaces.
    Dark,
}

impl ColorMode {
    /// Whether this is [`ColorMode::Dark`].
    pub const fn is_dark(self) -> bool {
        matches!(self, ColorMode::Dark)
    }
}

/// The user's accent color and the six shades Windows derives from it.
///
/// Fluent controls use a light shade as the fill in dark mode (`light2`) and a
/// dark shade in light mode (`dark1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccentPalette {
    /// The base accent color.
    pub accent: Rgba,
    /// Slightly lighter than the accent.
    pub light1: Rgba,
    /// Lighter than `light1`.
    pub light2: Rgba,
    /// The lightest shade.
    pub light3: Rgba,
    /// Slightly darker than the accent.
    pub dark1: Rgba,
    /// Darker than `dark1`.
    pub dark2: Rgba,
    /// The darkest shade.
    pub dark3: Rgba,
}

impl AccentPalette {
    /// The palette of the default Windows 11 blue accent.
    pub const WINDOWS_BLUE: AccentPalette = AccentPalette {
        accent: Rgba::rgb(0x00, 0x78, 0xD4),
        light1: Rgba::rgb(0x00, 0x91, 0xF8),
        light2: Rgba::rgb(0x4C, 0xC2, 0xFF),
        light3: Rgba::rgb(0x99, 0xEB, 0xFF),
        dark1: Rgba::rgb(0x00, 0x67, 0xC0),
        dark2: Rgba::rgb(0x00, 0x3E, 0x92),
        dark3: Rgba::rgb(0x00, 0x1A, 0x68),
    };
}

/// System colors of the active contrast theme.
///
/// Use them only in their intended pairs: `window_text` on `window`,
/// `highlight_text` on `highlight`, `button_text` on `button_face`;
/// `gray_text` (disabled) and `hotlight` (links) go on `window`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HighContrastColors {
    /// Page background (`COLOR_WINDOW`).
    pub window: Rgba,
    /// Body text (`COLOR_WINDOWTEXT`).
    pub window_text: Rgba,
    /// Background of selected or active items (`COLOR_HIGHLIGHT`).
    pub highlight: Rgba,
    /// Text on `highlight` (`COLOR_HIGHLIGHTTEXT`).
    pub highlight_text: Rgba,
    /// Button background (`COLOR_BTNFACE`).
    pub button_face: Rgba,
    /// Text on `button_face` (`COLOR_BTNTEXT`).
    pub button_text: Rgba,
    /// Disabled text (`COLOR_GRAYTEXT`).
    pub gray_text: Rgba,
    /// Hyperlinks (`COLOR_HOTLIGHT`).
    pub hotlight: Rgba,
}

/// A snapshot of every appearance setting the app adapts to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemTheme {
    /// "Choose your default app mode"; drives the app's own windows.
    pub app_mode: ColorMode,
    /// "Choose your default Windows mode": taskbar and Start. The tray icon
    /// must follow this one, not `app_mode`.
    pub system_mode: ColorMode,
    /// The accent color and its shades.
    pub accent: AccentPalette,
    /// "Show accent color on Start and taskbar".
    pub accent_on_surfaces: bool,
    /// Colors of the active contrast theme, or `None` when contrast themes are
    /// off. When present it takes precedence over the modes, the accent and
    /// the transparency setting.
    pub high_contrast: Option<HighContrastColors>,
    /// "Transparency effects". This is the raw setting: Windows also drops
    /// transparency in contrast themes and may do so in energy saver.
    pub transparency_effects: bool,
    /// "Animation effects". When `false` the app must reduce motion.
    pub animations_enabled: bool,
    /// Accessibility "Text size", from `1.0` to `2.25`.
    pub text_scale: f32,
}
