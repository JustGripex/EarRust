//! Decodes the bitmap format stored inside icons: a header, an optional color
//! table, the color rows and a 1-bit transparency mask, all bottom-up.

use crate::pixels::{AppIcon, bgra_to_rgba};

const HEADER_LEN: usize = 40;
const MAX_SIDE: u32 = 1024;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// Bytes per bitmap row; rows are padded to 32 bits.
fn stride(width: usize, bits_per_pixel: usize) -> usize {
    (width * bits_per_pixel).div_ceil(32) * 4
}

/// Reads a packed 1-, 4- or 8-bit value; the leftmost pixel is in the high bits.
fn packed_index(row: &[u8], x: usize, bits: usize) -> usize {
    let bit = x * bits;
    let shift = 8 - bits - bit % 8;
    (usize::from(row[bit / 8]) >> shift) & ((1 << bits) - 1)
}

/// Decodes one uncompressed icon frame. `None` when the data is truncated or in
/// a format icons do not use.
pub(crate) fn decode_icon_dib(data: &[u8]) -> Option<AppIcon> {
    let header_len = u32_at(data, 0)? as usize;
    let width = u32_at(data, 4)?;
    // The stored height covers the color rows and the mask rows.
    let height = u32_at(data, 8)? / 2;
    let bits = usize::from(u16_at(data, 14)?);
    let compression = u32_at(data, 16)?;
    let colors_used = u32_at(data, 32)? as usize;
    if header_len < HEADER_LEN || compression != 0 || !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height)
    {
        return None;
    }

    let palette_len = match bits {
        1 | 4 | 8 if colors_used == 0 => 1 << bits,
        1 | 4 | 8 => colors_used.min(1 << bits),
        16 | 24 | 32 => colors_used.min(256),
        _ => return None,
    };
    let palette = data.get(header_len..header_len.checked_add(palette_len * 4)?)?;

    let (w, h) = (width as usize, height as usize);
    let color_start = header_len + palette.len();
    let color_stride = stride(w, bits);
    let color = data.get(color_start..color_start + color_stride * h)?;
    // Some 32-bit frames omit the mask; it is only needed when alpha is unused.
    let mask = data.get(color_start + color.len()..color_start + color.len() + stride(w, 1) * h);

    let mut pixels = Vec::with_capacity(w * h * 4);
    for row in color.chunks_exact(color_stride).rev() {
        for x in 0..w {
            pixels.extend(match bits {
                32 => [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]],
                24 => [row[x * 3], row[x * 3 + 1], row[x * 3 + 2], 255],
                16 => {
                    let value = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                    let channel = |shift: u16| (((value >> shift) & 31) * 255 / 31) as u8;
                    [channel(0), channel(5), channel(10), 255]
                }
                _ => match palette.get(packed_index(row, x, bits) * 4..).and_then(|c| c.first_chunk::<3>()) {
                    Some(&[b, g, r]) => [b, g, r, 255],
                    None => [0, 0, 0, 255],
                },
            });
        }
    }

    let has_alpha = bits == 32 && pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    if !has_alpha {
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        if let Some(mask) = mask {
            apply_mask(&mut pixels, mask, w);
        }
    }
    bgra_to_rgba(&mut pixels);
    Some(AppIcon { width, height, rgba: pixels })
}

/// Clears every pixel whose bit is set in a bottom-up 1-bit mask.
fn apply_mask(pixels: &mut [u8], mask: &[u8], width: usize) {
    let mask_rows = mask.chunks_exact(stride(width, 1)).rev();
    for (row, mask_row) in pixels.chunks_exact_mut(width * 4).zip(mask_rows) {
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if packed_index(mask_row, x, 1) == 1 {
                pixel.fill(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, bits: u16, body: &[&[u8]]) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend(40u32.to_le_bytes());
        data.extend(width.to_le_bytes());
        data.extend((height * 2).to_le_bytes());
        data.extend(1u16.to_le_bytes());
        data.extend(bits.to_le_bytes());
        data.extend([0; 24]);
        body.iter().for_each(|part| data.extend(*part));
        data
    }

    #[test]
    fn alpha_frames_ignore_the_mask_and_are_flipped() {
        // Bottom row first: blue, then red with half alpha.
        let data = frame(1, 2, 32, &[&[255, 0, 0, 255], &[0, 0, 255, 128], &[0x80, 0, 0, 0, 0x80, 0, 0, 0]]);
        let icon = decode_icon_dib(&data).unwrap();
        assert_eq!((icon.width, icon.height), (1, 2));
        assert_eq!(icon.rgba, [255, 0, 0, 128, 0, 0, 255, 255]);
    }

    #[test]
    fn frames_without_alpha_use_the_mask() {
        // One row of two pixels: the mask hides the second one.
        let data = frame(2, 1, 32, &[&[1, 2, 3, 0, 4, 5, 6, 0], &[0b0100_0000, 0, 0, 0]]);
        assert_eq!(decode_icon_dib(&data).unwrap().rgba, [3, 2, 1, 255, 0, 0, 0, 0]);
        let data = frame(2, 1, 24, &[&[1, 2, 3, 4, 5, 6, 0, 0], &[0b1000_0000, 0, 0, 0]]);
        assert_eq!(decode_icon_dib(&data).unwrap().rgba, [0, 0, 0, 0, 6, 5, 4, 255]);
    }

    #[test]
    fn mask_rows_are_flipped_too() {
        let data = frame(1, 2, 24, &[&[0, 0, 0, 0], &[9, 9, 9, 0], &[0x80, 0, 0, 0], &[0, 0, 0, 0]]);
        assert_eq!(decode_icon_dib(&data).unwrap().rgba, [9, 9, 9, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn palette_frames() {
        let mut palette = [0u8; 64];
        palette[4..8].copy_from_slice(&[10, 20, 30, 0]);
        let data = frame(2, 1, 4, &[&palette, &[0x10, 0, 0, 0], &[0; 4]]);
        assert_eq!(decode_icon_dib(&data).unwrap().rgba, [30, 20, 10, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn truncated_or_absurd_data_is_rejected() {
        let data = frame(2, 2, 32, &[&[0; 16], &[0; 8]]);
        assert!(decode_icon_dib(&data).is_some());
        for len in 0..56 {
            assert_eq!(decode_icon_dib(&data[..len]), None);
        }
        assert_eq!(decode_icon_dib(&frame(0, 1, 32, &[])), None);
        assert_eq!(decode_icon_dib(&frame(100_000, 100_000, 32, &[])), None);
        assert_eq!(decode_icon_dib(&frame(1, 1, 7, &[&[0; 64]])), None);
    }
}
