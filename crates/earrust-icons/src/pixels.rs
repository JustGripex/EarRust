//! The icon type and the pure pixel operations on it.

/// An icon as plain pixels.
///
/// Straight (non-premultiplied) alpha, RGBA8, top-down rows,
/// `width * height * 4` bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct AppIcon {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pixel bytes in R, G, B, A order.
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for AppIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AppIcon({}x{})", self.width, self.height)
    }
}

/// Swaps the first and third byte of every pixel (BGRA ↔ RGBA).
pub fn bgra_to_rgba(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

/// Converts premultiplied alpha to straight alpha. The channel order of the
/// color bytes does not matter; alpha is the fourth byte.
pub fn unpremultiply(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            pixel[..3].fill(0);
        } else if alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

/// Whether the pixels can be premultiplied, meaning no color byte exceeds its
/// alpha. Real straight-alpha art practically always breaks this on an edge.
pub fn looks_premultiplied(pixels: &[u8]) -> bool {
    pixels.as_chunks::<4>().0.iter().all(|p| p[0].max(p[1]).max(p[2]) <= p[3])
}

/// Luminance of an RGB color, 0.0–1.0, without gamma correction.
fn luminance(pixel: &[u8]) -> f32 {
    (0.2126 * f32::from(pixel[0]) + 0.7152 * f32::from(pixel[1]) + 0.0722 * f32::from(pixel[2])) / 255.0
}

/// Whether an icon stands out from a light or dark background. False for the
/// white glyphs packages ship for dark surfaces when shown on a light one, and
/// the other way round.
pub(crate) fn is_visible_on(icon: &AppIcon, light_background: bool) -> bool {
    let (mut total, mut distinct) = (0.0f32, 0.0f32);
    for pixel in icon.rgba.as_chunks::<4>().0 {
        let alpha = f32::from(pixel[3]) / 255.0;
        let luminance = luminance(pixel);
        total += alpha;
        let stands_out = if light_background { luminance < 0.8 } else { luminance > 0.2 };
        if stands_out {
            distinct += alpha;
        }
    }
    total > 0.0 && distinct / total > 0.1
}

/// Puts the icon on an opaque plate of the given color.
pub(crate) fn composite_on(icon: &mut AppIcon, color: [u8; 3]) {
    for pixel in icon.rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for (channel, plate) in pixel.iter_mut().zip(color) {
            *channel = ((u32::from(*channel) * alpha + u32::from(plate) * (255 - alpha) + 127) / 255) as u8;
        }
        pixel[3] = 255;
    }
}

/// Inverts the colors and keeps the transparency.
pub(crate) fn invert_colors(icon: &mut AppIcon) {
    for [r, g, b, _] in icon.rgba.as_chunks_mut::<4>().0 {
        (*r, *g, *b) = (255 - *r, 255 - *g, 255 - *b);
    }
}

/// Crops away the transparent margin that surrounds the art of tile-style
/// assets, so they appear as large as other icons.
pub(crate) fn trim_margin(icon: &AppIcon) -> AppIcon {
    const VISIBLE_ALPHA: u8 = 8;
    let (width, height) = (icon.width as usize, icon.height as usize);
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (i, pixel) in icon.rgba.as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] >= VISIBLE_ALPHA {
            let (x, y) = (i % width, i / width);
            (left, right) = (left.min(x), right.max(x + 1));
            (top, bottom) = (top.min(y), bottom.max(y + 1));
        }
    }
    if left >= right {
        return icon.clone();
    }
    let rgba = (top..bottom).flat_map(|y| &icon.rgba[(y * width + left) * 4..(y * width + right) * 4]).copied();
    AppIcon { width: (right - left) as u32, height: (bottom - top) as u32, rgba: rgba.collect() }
}

/// Scales an icon to `size` × `size`, centered and with its aspect ratio kept.
pub(crate) fn fit_to_square(icon: &AppIcon, size: u32) -> AppIcon {
    if icon.width == size && icon.height == size {
        return icon.clone();
    }
    let longest = u64::from(icon.width.max(icon.height).max(1));
    let scaled = |side: u32| (((u64::from(side) * u64::from(size) + longest / 2) / longest) as u32).clamp(1, size);
    let resized = resize(icon, scaled(icon.width), scaled(icon.height));
    if resized.width == size && resized.height == size {
        return resized;
    }

    let mut rgba = vec![0u8; size as usize * size as usize * 4];
    let left = (size - resized.width) as usize / 2;
    let top = (size - resized.height) as usize / 2;
    let row_len = resized.width as usize * 4;
    for (y, row) in resized.rgba.chunks_exact(row_len).enumerate() {
        let start = ((y + top) * size as usize + left) * 4;
        rgba[start..start + row_len].copy_from_slice(row);
    }
    AppIcon { width: size, height: size, rgba }
}

/// The source pixels that contribute to one destination pixel.
struct Contribution {
    first: usize,
    weights: Vec<f32>,
}

/// Catmull-Rom weights for resampling one axis. When shrinking, the kernel is
/// widened to cover every source pixel, so nothing aliases.
fn axis_weights(from: usize, to: usize) -> Vec<Contribution> {
    fn kernel(x: f32) -> f32 {
        let x = x.abs();
        if x < 1.0 {
            (1.5 * x - 2.5) * x * x + 1.0
        } else if x < 2.0 {
            ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
        } else {
            0.0
        }
    }

    let ratio = from as f32 / to as f32;
    let stretch = ratio.max(1.0);
    (0..to)
        .map(|i| {
            let center = (i as f32 + 0.5) * ratio;
            let first = (center - 2.0 * stretch).floor().max(0.0) as usize;
            let last = ((center + 2.0 * stretch).ceil() as usize).min(from).max(first + 1);
            let mut weights: Vec<f32> =
                (first..last).map(|s| kernel((s as f32 + 0.5 - center) / stretch)).collect();
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|w| *w /= sum);
            Contribution { first, weights }
        })
        .collect()
}

/// Resamples to exactly `width` × `height`. Works on premultiplied values so
/// the color of transparent pixels cannot bleed into the edges.
fn resize(icon: &AppIcon, width: u32, height: u32) -> AppIcon {
    let (from_w, from_h) = (icon.width as usize, icon.height as usize);
    let (to_w, to_h) = (width as usize, height as usize);

    let source: Vec<[f32; 4]> = icon
        .rgba
        .as_chunks::<4>().0.iter()
        .map(|p| {
            let alpha = f32::from(p[3]) / 255.0;
            [f32::from(p[0]) * alpha, f32::from(p[1]) * alpha, f32::from(p[2]) * alpha, f32::from(p[3])]
        })
        .collect();

    let blend = |contribution: &Contribution, at: &dyn Fn(usize) -> [f32; 4]| {
        let mut sum = [0.0f32; 4];
        for (i, weight) in contribution.weights.iter().enumerate() {
            let pixel = at(contribution.first + i);
            for (total, value) in sum.iter_mut().zip(pixel) {
                *total += value * weight;
            }
        }
        sum
    };

    let columns = axis_weights(from_w, to_w);
    let mut narrow = Vec::with_capacity(to_w * from_h);
    for row in source.chunks_exact(from_w) {
        narrow.extend(columns.iter().map(|c| blend(c, &|x| row[x])));
    }

    let mut rgba = Vec::with_capacity(to_w * to_h * 4);
    for c in &axis_weights(from_h, to_h) {
        for x in 0..to_w {
            let [r, g, b, a] = blend(c, &|y| narrow[y * to_w + x]);
            let alpha = a.clamp(0.0, 255.0);
            // The kernel can overshoot, hence the clamping of every channel.
            let straight = |v: f32| if alpha < 0.5 { 0 } else { (v * 255.0 / alpha).round().clamp(0.0, 255.0) as u8 };
            rgba.extend([straight(r), straight(g), straight(b), alpha.round() as u8]);
        }
    }
    AppIcon { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, pixel: [u8; 4]) -> AppIcon {
        AppIcon { width, height, rgba: pixel.repeat((width * height) as usize) }
    }

    #[test]
    fn swaps_red_and_blue() {
        let mut pixels = [1, 2, 3, 4, 5, 6, 7, 8];
        bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn unpremultiply_restores_color() {
        let mut pixels = [64, 128, 0, 128, 10, 20, 30, 255, 9, 9, 9, 0, 200, 0, 0, 100];
        unpremultiply(&mut pixels);
        assert_eq!(pixels, [128, 255, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0, 255, 0, 0, 100]);
    }

    #[test]
    fn premultiplied_detection() {
        assert!(looks_premultiplied(&[10, 20, 30, 30, 255, 255, 255, 255]));
        assert!(!looks_premultiplied(&[255, 0, 0, 128]));
    }

    #[test]
    fn resizing_keeps_a_flat_color_and_does_not_bleed() {
        // Opaque red next to transparent green: no green may appear anywhere.
        let mut icon = solid(32, 32, [255, 0, 0, 255]);
        for y in 0..32 {
            for x in 16..32 {
                icon.rgba[(y * 32 + x) * 4..][..4].copy_from_slice(&[0, 255, 0, 0]);
            }
        }
        for size in [16, 20, 48] {
            let out = fit_to_square(&icon, size);
            assert_eq!((out.width, out.height), (size, size));
            for p in out.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 0) {
                assert_eq!(&p[..3], [255, 0, 0]);
            }
            assert_eq!(out.rgba[..4], [255, 0, 0, 255]);
        }
    }

    #[test]
    fn non_square_icons_are_centered() {
        let out = fit_to_square(&solid(40, 20, [1, 2, 3, 255]), 20);
        assert_eq!((out.width, out.height, out.rgba.len()), (20, 20, 1600));
        let alpha = |x: usize, y: usize| out.rgba[(y * 20 + x) * 4 + 3];
        assert_eq!((alpha(10, 4), alpha(10, 5), alpha(10, 14), alpha(10, 15)), (0, 255, 255, 0));
    }

    #[test]
    fn margin_is_trimmed() {
        let mut icon = solid(10, 10, [0, 0, 0, 0]);
        for (x, y) in [(3, 4), (6, 5)] {
            icon.rgba[(y * 10 + x) * 4..][..4].copy_from_slice(&[9, 9, 9, 255]);
        }
        let out = trim_margin(&icon);
        assert_eq!((out.width, out.height, out.rgba.len()), (4, 2, 32));
        assert_eq!(out.rgba[..4], [9, 9, 9, 255]);
        let blank = solid(4, 4, [0, 0, 0, 0]);
        assert_eq!(trim_margin(&blank), blank);
    }

    #[test]
    fn visibility_depends_on_the_background() {
        let white = solid(2, 2, [255, 255, 255, 255]);
        let black = solid(2, 2, [0, 0, 0, 255]);
        let blue = solid(2, 2, [88, 101, 242, 255]);
        assert!(!is_visible_on(&white, true) && is_visible_on(&white, false));
        assert!(is_visible_on(&black, true) && !is_visible_on(&black, false));
        assert!(is_visible_on(&blue, true) && is_visible_on(&blue, false));
        assert!(!is_visible_on(&solid(2, 2, [0; 4]), true));
    }

    #[test]
    fn inverting_makes_a_hidden_glyph_visible() {
        let mut icon = solid(2, 2, [255, 250, 245, 100]);
        assert!(!is_visible_on(&icon, true));
        invert_colors(&mut icon);
        assert_eq!(icon.rgba[..4], [0, 5, 10, 100]);
        assert!(is_visible_on(&icon, true));
    }

    #[test]
    fn plate_fills_transparency() {
        let mut icon = AppIcon { width: 2, height: 1, rgba: vec![255, 255, 255, 255, 0, 0, 0, 0] };
        composite_on(&mut icon, [1, 2, 3]);
        assert_eq!(icon.rgba, [255, 255, 255, 255, 1, 2, 3, 255]);
    }
}
