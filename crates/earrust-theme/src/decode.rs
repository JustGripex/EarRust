//! Pure decoding of raw registry and Win32 values.

use crate::color::{Rgba, darken, lighten};
use crate::model::{AccentPalette, ColorMode};

/// Decodes a `COLORREF` (`0x00BBGGRR`); the top byte is unused, so the color is opaque.
pub(crate) fn colorref(value: u32) -> Rgba {
    let [r, g, b, _] = value.to_le_bytes();
    Rgba::rgb(r, g, b)
}

/// Decodes the DWM `AccentColor` value (`0xAABBGGRR`). An accent is always
/// opaque on screen, whatever alpha is stored.
pub(crate) fn accent_abgr(value: u32) -> Rgba {
    colorref(value)
}

/// Decodes an `AppsUseLightTheme`-style flag: any non-zero value means light.
pub(crate) fn mode(uses_light: Option<u32>, fallback: ColorMode) -> ColorMode {
    match uses_light {
        Some(0) => ColorMode::Dark,
        Some(_) => ColorMode::Light,
        None => fallback,
    }
}

/// Decodes a boolean DWORD.
pub(crate) fn flag(value: Option<u32>, fallback: bool) -> bool {
    value.map_or(fallback, |v| v != 0)
}

/// Parses the `AccentPalette` blob: `RR GG BB xx` entries ordered light3,
/// light2, light1, accent, dark1, dark2, dark3, then an unrelated color.
pub(crate) fn palette_blob(blob: &[u8]) -> Option<AccentPalette> {
    let entry = |index: usize| match blob.get(index * 4..index * 4 + 4)? {
        &[r, g, b, _] => Some(Rgba::rgb(r, g, b)),
        _ => None,
    };
    Some(AccentPalette {
        light3: entry(0)?,
        light2: entry(1)?,
        light1: entry(2)?,
        accent: entry(3)?,
        dark1: entry(4)?,
        dark2: entry(5)?,
        dark3: entry(6)?,
    })
}

/// Approximates the shades when only the base accent is known.
pub(crate) fn derive_palette(accent: Rgba) -> AccentPalette {
    AccentPalette {
        accent,
        light1: lighten(accent, 0.2),
        light2: lighten(accent, 0.45),
        light3: lighten(accent, 0.7),
        dark1: darken(accent, 0.2),
        dark2: darken(accent, 0.45),
        dark3: darken(accent, 0.7),
    }
}

/// Converts the text size percentage to a factor within `1.0..=2.25`.
pub(crate) fn text_scale(percent: Option<u32>) -> f32 {
    percent.unwrap_or(100).clamp(100, 225) as f32 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::relative_luminance;

    #[test]
    fn colorref_is_bgr() {
        assert_eq!(colorref(0x00D4_7800), Rgba::rgb(0x00, 0x78, 0xD4));
        assert_eq!(colorref(0x0000_00FF), Rgba::rgb(0xFF, 0, 0));
    }

    #[test]
    fn accent_dword_is_abgr_and_always_opaque() {
        assert_eq!(accent_abgr(0xFFA8_514A), Rgba::rgb(0x4A, 0x51, 0xA8));
        assert_eq!(accent_abgr(0x00A8_514A), Rgba::rgb(0x4A, 0x51, 0xA8));
    }

    #[test]
    fn modes_and_flags() {
        assert_eq!(mode(Some(0), ColorMode::Light), ColorMode::Dark);
        assert_eq!(mode(Some(1), ColorMode::Dark), ColorMode::Light);
        assert_eq!(mode(None, ColorMode::Light), ColorMode::Light);
        assert_eq!(mode(None, ColorMode::Dark), ColorMode::Dark);
        assert!(flag(Some(1), false));
        assert!(!flag(Some(0), true));
        assert!(flag(None, true));
    }

    #[test]
    fn palette_blob_order() {
        // The blob Windows writes for the default blue accent; the last entry is not a shade.
        let blob = [
            0x99, 0xEB, 0xFF, 0x00, 0x4C, 0xC2, 0xFF, 0x00, 0x00, 0x91, 0xF8, 0x00, 0x00, 0x78, 0xD4, 0x00, //
            0x00, 0x67, 0xC0, 0x00, 0x00, 0x3E, 0x92, 0x00, 0x00, 0x1A, 0x68, 0x00, 0xF7, 0x63, 0x0C, 0x00,
        ];
        assert_eq!(palette_blob(&blob), Some(AccentPalette::WINDOWS_BLUE));
        assert_eq!(palette_blob(&blob[..28]), Some(AccentPalette::WINDOWS_BLUE));
        assert_eq!(palette_blob(&blob[..27]), None);
        assert_eq!(palette_blob(&[]), None);
    }

    #[test]
    fn derived_shades_are_ordered_by_luminance() {
        let p = derive_palette(Rgba::rgb(0x4A, 0x51, 0xA8));
        let shades = [p.dark3, p.dark2, p.dark1, p.accent, p.light1, p.light2, p.light3];
        assert!(shades.windows(2).all(|w| relative_luminance(w[0]) < relative_luminance(w[1])));
    }

    #[test]
    fn text_scale_is_clamped() {
        assert_eq!(text_scale(None), 1.0);
        assert_eq!(text_scale(Some(0)), 1.0);
        assert_eq!(text_scale(Some(100)), 1.0);
        assert_eq!(text_scale(Some(150)), 1.5);
        assert_eq!(text_scale(Some(225)), 2.25);
        assert_eq!(text_scale(Some(u32::MAX)), 2.25);
    }
}
