//! Pure color helpers: contrast, mixing, readable text and hex conversion.

use std::fmt;

/// An sRGB color with straight (non-premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel; `255` is opaque.
    pub a: u8,
}

impl Rgba {
    /// Opaque white.
    pub const WHITE: Rgba = Rgba::rgb(255, 255, 255);
    /// Opaque black.
    pub const BLACK: Rgba = Rgba::rgb(0, 0, 0);

    /// An opaque color.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// A color with alpha.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// Formats like [`to_hex`].
impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&to_hex(*self))
    }
}

/// WCAG relative luminance, from `0.0` (black) to `1.0` (white). Alpha is ignored.
pub fn relative_luminance(color: Rgba) -> f32 {
    fn linear(channel: u8) -> f32 {
        let c = f32::from(channel) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// WCAG contrast ratio, from `1.0` to `21.0`; the argument order is irrelevant.
///
/// Alpha is ignored: flatten translucent colors with [`composite`] first.
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Linear interpolation in sRGB space, alpha included: `t = 0` gives `a` and
/// `t = 1` gives `b`. `t` is clamped to `0.0..=1.0`; NaN counts as `0`.
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = unit(t);
    let channel = |a: u8, b: u8| to_channel(f32::from(a) + (f32::from(b) - f32::from(a)) * t);
    Rgba::new(channel(a.r, b.r), channel(a.g, b.g), channel(a.b, b.b), channel(a.a, b.a))
}

/// Replaces the alpha channel; `alpha` is clamped to `0.0..=1.0`.
pub fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba { a: to_channel(unit(alpha) * 255.0), ..color }
}

/// Moves a color toward white by `amount` (`0.0..=1.0`), keeping its alpha.
pub fn lighten(color: Rgba, amount: f32) -> Rgba {
    mix(color, Rgba { a: color.a, ..Rgba::WHITE }, amount)
}

/// Moves a color toward black by `amount` (`0.0..=1.0`), keeping its alpha.
pub fn darken(color: Rgba, amount: f32) -> Rgba {
    mix(color, Rgba { a: color.a, ..Rgba::BLACK }, amount)
}

/// Flattens `top` onto `bottom`, treating `bottom` as opaque.
pub fn composite(top: Rgba, bottom: Rgba) -> Rgba {
    let alpha = f32::from(top.a) / 255.0;
    mix(Rgba { a: 255, ..bottom }, Rgba { a: 255, ..top }, alpha)
}

/// Black or white, whichever has the higher contrast on `background`.
///
/// The result always reaches at least 4.5:1 (WCAG AA) on an opaque background.
pub fn readable_text_on(background: Rgba) -> Rgba {
    if contrast_ratio(Rgba::WHITE, background) >= contrast_ratio(Rgba::BLACK, background) {
        Rgba::WHITE
    } else {
        Rgba::BLACK
    }
}

/// Parses `RGB`, `RGBA`, `RRGGBB` or `RRGGBBAA`, with or without a leading `#`.
pub fn parse_hex(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    // `from_str_radix` alone would also accept a leading `+`.
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let nibble = |shift: u32| ((value >> shift) & 0xF) as u8 * 0x11;
    match digits.len() {
        3 => Some(Rgba::rgb(nibble(8), nibble(4), nibble(0))),
        4 => Some(Rgba::new(nibble(12), nibble(8), nibble(4), nibble(0))),
        6 => {
            let [_, r, g, b] = value.to_be_bytes();
            Some(Rgba::rgb(r, g, b))
        }
        8 => {
            let [r, g, b, a] = value.to_be_bytes();
            Some(Rgba::new(r, g, b, a))
        }
        _ => None,
    }
}

/// Formats as `#RRGGBB`, or `#RRGGBBAA` when the color is not opaque.
pub fn to_hex(color: Rgba) -> String {
    let Rgba { r, g, b, a } = color;
    if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") }
}

/// Clamps to `0.0..=1.0` and maps NaN to `0`.
fn unit(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value.clamp(0.0, 1.0) }
}

/// Rounds an already in-range value to a channel.
fn to_channel(value: f32) -> u8 {
    value.round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32, tolerance: f32) {
        assert!((a - b).abs() <= tolerance, "{a} is not within {tolerance} of {b}");
    }

    #[test]
    fn luminance_of_reference_colors() {
        close(relative_luminance(Rgba::BLACK), 0.0, 1e-6);
        close(relative_luminance(Rgba::WHITE), 1.0, 1e-5);
        close(relative_luminance(Rgba::rgb(255, 0, 0)), 0.2126, 1e-5);
        close(relative_luminance(Rgba::rgb(0, 255, 0)), 0.7152, 1e-5);
        close(relative_luminance(Rgba::rgb(0, 0, 255)), 0.0722, 1e-5);
        close(relative_luminance(Rgba::rgb(128, 128, 128)), 0.21586, 1e-4);
    }

    #[test]
    fn contrast_of_reference_pairs() {
        close(contrast_ratio(Rgba::BLACK, Rgba::WHITE), 21.0, 1e-3);
        close(contrast_ratio(Rgba::WHITE, Rgba::BLACK), 21.0, 1e-3);
        close(contrast_ratio(Rgba::WHITE, Rgba::WHITE), 1.0, 1e-6);
        // #767676 is the well-known lightest gray that passes AA on white.
        close(contrast_ratio(Rgba::rgb(0x76, 0x76, 0x76), Rgba::WHITE), 4.54, 0.01);
    }

    #[test]
    fn mix_interpolates_every_channel_and_clamps() {
        let a = Rgba::new(0, 100, 200, 0);
        let b = Rgba::new(255, 200, 100, 255);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Rgba::new(128, 150, 150, 128));
        assert_eq!(mix(a, b, -3.0), a);
        assert_eq!(mix(a, b, 7.0), b);
        assert_eq!(mix(a, b, f32::NAN), a);
    }

    #[test]
    fn alpha_is_replaced_and_clamped() {
        let c = Rgba::rgb(1, 2, 3);
        assert_eq!(with_alpha(c, 0.5), Rgba::new(1, 2, 3, 128));
        assert_eq!(with_alpha(c, 0.0).a, 0);
        assert_eq!(with_alpha(c, 2.0).a, 255);
        assert_eq!(with_alpha(c, -1.0).a, 0);
    }

    #[test]
    fn lighten_and_darken_keep_alpha() {
        let c = Rgba::new(100, 100, 100, 40);
        assert_eq!(lighten(c, 1.0), Rgba::new(255, 255, 255, 40));
        assert_eq!(darken(c, 1.0), Rgba::new(0, 0, 0, 40));
        assert_eq!(darken(c, 0.5), Rgba::new(50, 50, 50, 40));
        assert_eq!(lighten(c, 0.0), c);
    }

    #[test]
    fn composite_flattens_to_opaque() {
        let half_white = Rgba::new(255, 255, 255, 128);
        assert_eq!(composite(half_white, Rgba::BLACK), Rgba::rgb(128, 128, 128));
        assert_eq!(composite(Rgba::new(9, 9, 9, 0), Rgba::WHITE), Rgba::WHITE);
        assert_eq!(composite(Rgba::rgb(9, 9, 9), Rgba::WHITE), Rgba::rgb(9, 9, 9));
    }

    #[test]
    fn readable_text_always_passes_aa() {
        assert_eq!(readable_text_on(Rgba::WHITE), Rgba::BLACK);
        assert_eq!(readable_text_on(Rgba::BLACK), Rgba::WHITE);
        assert_eq!(readable_text_on(Rgba::rgb(0, 0x3E, 0x92)), Rgba::WHITE);
        assert_eq!(readable_text_on(Rgba::rgb(0x4C, 0xC2, 0xFF)), Rgba::BLACK);
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    let background = Rgba::rgb(r as u8, g as u8, b as u8);
                    let ratio = contrast_ratio(readable_text_on(background), background);
                    assert!(ratio >= 4.5, "{background}: {ratio}");
                }
            }
        }
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("#0078D4"), Some(Rgba::rgb(0, 0x78, 0xD4)));
        assert_eq!(parse_hex("0078d4"), Some(Rgba::rgb(0, 0x78, 0xD4)));
        assert_eq!(parse_hex("#0078D480"), Some(Rgba::new(0, 0x78, 0xD4, 0x80)));
        assert_eq!(parse_hex("#F0a"), Some(Rgba::rgb(0xFF, 0, 0xAA)));
        assert_eq!(parse_hex("#F0a8"), Some(Rgba::new(0xFF, 0, 0xAA, 0x88)));
        for bad in ["", "#", "#12", "#12345", "#1234567", "#123456789", "#GGGGGG", "+12345", "##12345", "é12"] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hex_formatting_round_trips() {
        assert_eq!(to_hex(Rgba::rgb(0, 0x78, 0xD4)), "#0078D4");
        assert_eq!(Rgba::new(1, 2, 3, 4).to_string(), "#01020304");
        for c in [Rgba::WHITE, Rgba::rgb(1, 2, 3), Rgba::new(9, 8, 7, 0)] {
            assert_eq!(parse_hex(&to_hex(c)), Some(c));
        }
    }
}
