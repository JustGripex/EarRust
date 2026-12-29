//! Draws the tray icon: a speaker glyph from the system icon font, rendered
//! with GDI into a 32-bit icon at exactly the size the taskbar needs.

use gpui::Rgba;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FW_NORMAL, GdiFlush,
    HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO};
use windows::core::PCWSTR;

use crate::components::ICON_FONT;
use crate::platform::wide;

/// Which speaker is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    Muted,
    Silent,
    Low,
    Medium,
    High,
}

impl Speaker {
    /// `None` stands for "no playback device".
    pub fn for_state(state: Option<(f32, bool)>) -> Self {
        match state {
            None | Some((_, true)) => Self::Muted,
            // Same thresholds as the volume icon of Windows itself.
            Some((volume, false)) => match earrust_core::volume::to_percent(volume) {
                0 => Self::Silent,
                1..=32 => Self::Low,
                33..=65 => Self::Medium,
                _ => Self::High,
            },
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Muted => "\u{E74F}",
            Self::Silent => "\u{E992}",
            Self::Low => "\u{E993}",
            Self::Medium => "\u{E994}",
            Self::High => "\u{E995}",
        }
    }
}

/// An owned icon handle.
pub struct Icon(HICON);

impl Icon {
    pub fn handle(&self) -> HICON {
        self.0
    }

    /// Renders the glyph as a `size`×`size` icon in one color.
    pub fn draw(speaker: Speaker, color: Rgba, size: i32) -> Option<Self> {
        let coverage = rasterize(speaker.glyph(), size)?;
        icon_from_pixels(&colorize(&coverage, color), size)
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

/// Turns glyph coverage into straight-alpha BGRA pixels.
fn colorize(coverage: &[u8], color: Rgba) -> Vec<u32> {
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
    let rgb = channel(color.r) << 16 | channel(color.g) << 8 | channel(color.b);
    coverage
        .iter()
        .map(|alpha| u32::from(*alpha) << 24 | rgb)
        .collect()
}

/// White-on-black GDI text; any color channel then equals the coverage.
fn rasterize(glyph: &str, size: i32) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // Top-down rows.
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let pixels = bitmap.ok().filter(|_| !bits.is_null()).map(|bitmap| {
            let face = wide(ICON_FONT);
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                PCWSTR(face.as_ptr()),
            );
            let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
            let old_font = SelectObject(dc, HGDIOBJ(font.0));
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00ff_ffff));
            let mut text: Vec<u16> = glyph.encode_utf16().collect();
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: size,
                bottom: size,
            };
            DrawTextW(
                dc,
                &mut text,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
            );
            // GDI batches drawing; the pixels are only complete after a flush.
            let _ = GdiFlush();
            let count = (size * size) as usize;
            let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), count)
                .iter()
                .map(|p| *p as u8)
                .collect();
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            let _ = DeleteObject(HGDIOBJ(font.0));
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            pixels
        });
        let _ = DeleteDC(dc);
        pixels
    }
}

fn icon_from_pixels(pixels: &[u32], size: i32) -> Option<Icon> {
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, Some(pixels.as_ptr().cast()));
        // Ignored for icons with an alpha channel, but still required.
        let mask_bits = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr().cast()));
        let info = ICONINFO {
            fIcon: true.into(),
            hbmColor: color,
            hbmMask: mask,
            ..Default::default()
        };
        let icon = CreateIconIndirect(&info).ok().map(Icon);
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::color::{BLACK, WHITE};

    #[test]
    fn speaker_reflects_volume_and_mute() {
        assert_eq!(Speaker::for_state(None), Speaker::Muted);
        assert_eq!(Speaker::for_state(Some((0.8, true))), Speaker::Muted);
        assert_eq!(Speaker::for_state(Some((0.0, false))), Speaker::Silent);
        assert_eq!(Speaker::for_state(Some((0.1, false))), Speaker::Low);
        assert_eq!(Speaker::for_state(Some((0.5, false))), Speaker::Medium);
        assert_eq!(Speaker::for_state(Some((1.0, false))), Speaker::High);
        // Boosted is as loud as the icon gets, and muted all the same.
        assert_eq!(Speaker::for_state(Some((2.0, false))), Speaker::High);
        assert_eq!(Speaker::for_state(Some((1.5, true))), Speaker::Muted);
    }

    #[test]
    fn colorize_keeps_coverage_as_alpha() {
        assert_eq!(
            colorize(&[0, 128, 255], WHITE),
            vec![0x00ff_ffff, 0x80ff_ffff, 0xffff_ffff]
        );
        assert_eq!(colorize(&[255], BLACK), vec![0xff00_0000]);
    }

    #[test]
    fn glyphs_render_to_something_visible() {
        for size in [16, 24, 32] {
            let coverage = rasterize(Speaker::High.glyph(), size).expect("GDI is available");
            assert_eq!(coverage.len(), (size * size) as usize);
            assert!(
                coverage.iter().any(|c| *c > 200),
                "glyph is blank at {size}px"
            );
            assert!(coverage.contains(&0), "glyph fills everything at {size}px");
        }
        assert!(Icon::draw(Speaker::Muted, WHITE, 16).is_some());
    }
}
