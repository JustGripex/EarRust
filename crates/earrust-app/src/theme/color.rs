//! Color math used while deriving theme tokens: mixing, compositing and
//! WCAG contrast. Kept free of UI types other than [`Rgba`] so it stays testable.

use gpui::Rgba;

pub const WHITE: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};
pub const BLACK: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// Opaque color from a `0xRRGGBB` literal.
pub const fn hex(rgb: u32) -> Rgba {
    Rgba {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// The same color with a different alpha.
pub const fn alpha(color: Rgba, a: f32) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a,
    }
}

/// Linear interpolation of every channel, `t` clamped to 0–1.
pub fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: lerp(from.r, to.r),
        g: lerp(from.g, to.g),
        b: lerp(from.b, to.b),
        a: lerp(from.a, to.a),
    }
}

/// Source-over compositing of `top` on an opaque `bottom`.
pub fn over(top: Rgba, bottom: Rgba) -> Rgba {
    alpha(mix(bottom, alpha(top, bottom.a), top.a), 1.0)
}

/// WCAG relative luminance of an opaque color.
pub fn luminance(color: Rgba) -> f32 {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// WCAG contrast ratio of two opaque colors, 1.0–21.0.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Nudges `color` toward white or black, whichever the background calls for,
/// until it reaches `minimum` contrast. Keeps the hue recognizable.
pub fn ensure_contrast(color: Rgba, background: Rgba, minimum: f32) -> Rgba {
    let target = if contrast(WHITE, background) >= contrast(BLACK, background) {
        WHITE
    } else {
        BLACK
    };
    (0..=20)
        .map(|step| mix(color, target, step as f32 / 20.0))
        .find(|candidate| contrast(*candidate, background) >= minimum)
        .unwrap_or(target)
}

/// Black or white, whichever reads better on `background`.
pub fn readable_on(background: Rgba) -> Rgba {
    if contrast(WHITE, background) >= contrast(BLACK, background) {
        WHITE
    } else {
        BLACK
    }
}

/// Parses `#RRGGBB` or `RRGGBB`.
pub fn parse_hex(text: &str) -> Option<Rgba> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_of_black_and_white_is_maximal() {
        assert!((contrast(BLACK, WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(WHITE, WHITE) - 1.0).abs() < 0.001);
    }

    #[test]
    fn compositing_respects_alpha() {
        assert_eq!(over(alpha(WHITE, 0.0), BLACK), BLACK);
        assert_eq!(over(WHITE, BLACK), WHITE);
        assert!((over(alpha(WHITE, 0.5), BLACK).r - 0.5).abs() < 1e-6);
    }

    #[test]
    fn ensure_contrast_reaches_the_minimum() {
        for background in [hex(0x1f1b1a), hex(0xf6f3f2), hex(0x808080)] {
            for color in [hex(0x000080), hex(0xffff00), hex(0x808080), hex(0xff0000)] {
                assert!(contrast(ensure_contrast(color, background, 4.5), background) >= 4.5);
            }
        }
    }

    #[test]
    fn ensure_contrast_leaves_good_colors_alone() {
        assert_eq!(ensure_contrast(WHITE, BLACK, 4.5), WHITE);
    }

    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_hex("#FF0000"), Some(hex(0xff0000)));
        assert_eq!(parse_hex("00ff00"), Some(hex(0x00ff00)));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#GGGGGG"), None);
        assert_eq!(parse_hex("+12345"), None);
    }
}
