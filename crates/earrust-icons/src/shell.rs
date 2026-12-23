//! Icons the Windows shell renders, used when there is no better source.

use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GetDIBits, GetObjectW, HBITMAP, HDC,
};
use windows::Win32::UI::Shell::{
    FOLDERID_AppsFolder, IShellItem, IShellItemImageFactory, KF_FLAG_DONT_VERIFY, SHCreateItemFromParsingName,
    SHCreateItemInKnownFolder, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
};
use windows::core::{HRESULT, Interface, PCWSTR};

use crate::com::{path_to_wide, take_pwstr, to_wide};
use crate::pixels::{AppIcon, bgra_to_rgba, looks_premultiplied, unpremultiply};

/// Defined here because the `windows` crate files it under the unrelated Urlmon feature.
const E_PENDING: HRESULT = HRESULT(0x8000_000A_u32 as i32);

/// Together these bound the wait for a busy icon cache to half a second.
const MAX_RETRIES: u32 = 50;
const RETRY_DELAY: Duration = Duration::from_millis(10);

/// The icon Explorer shows for a file. Expects COM to be initialized.
pub(crate) fn file_icon(path: &Path, size: u32) -> Option<AppIcon> {
    let wide = path_to_wide(path);
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    item_icon(&item, size)
}

/// An app as listed in the shell's Applications folder.
pub(crate) struct StartMenuApp(IShellItem);

impl StartMenuApp {
    /// Expects COM to be initialized and to stay so while the value lives.
    pub(crate) fn find(app_user_model_id: &str) -> Option<Self> {
        let wide = to_wide(app_user_model_id);
        let item =
            unsafe { SHCreateItemInKnownFolder(&FOLDERID_AppsFolder, KF_FLAG_DONT_VERIFY, PCWSTR(wide.as_ptr())) };
        item.ok().map(Self)
    }

    pub(crate) fn display_name(&self) -> Option<String> {
        unsafe { take_pwstr(self.0.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?) }
    }

    pub(crate) fn icon(&self, size: u32) -> Option<AppIcon> {
        item_icon(&self.0, size)
    }
}

fn item_icon(item: &IShellItem, size: u32) -> Option<AppIcon> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let side = i32::try_from(size).ok()?;
    let mut attempt = 0;
    loop {
        match unsafe { factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY) } {
            Ok(bitmap) => return read_bitmap(&Bitmap(bitmap)),
            // Another thread is loading the same icon into the shell's cache.
            Err(error) if error.code() == E_PENDING && attempt < MAX_RETRIES => {
                attempt += 1;
                std::thread::sleep(RETRY_DELAY);
            }
            Err(_) => return None,
        }
    }
}

/// Owned GDI bitmap.
struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// Owned memory device context.
struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

fn read_bitmap(bitmap: &Bitmap) -> Option<AppIcon> {
    let mut info = BITMAP::default();
    let info_len = size_of::<BITMAP>() as i32;
    let written = unsafe { GetObjectW(bitmap.0.into(), info_len, Some((&raw mut info).cast::<c_void>())) };
    let (width, height) = (info.bmWidth, info.bmHeight);
    if written != info_len || !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return None;
    }

    let dc = MemoryDc(unsafe { CreateCompatibleDC(None) });
    if dc.0.is_invalid() {
        return None;
    }
    let mut request = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative asks for top-down rows whatever the bitmap itself uses.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let rows = unsafe {
        GetDIBits(dc.0, bitmap.0, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut request, DIB_RGB_COLORS)
    };
    if rows != height {
        return None;
    }

    if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        // No alpha channel at all: the bitmap is opaque.
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    } else if looks_premultiplied(&pixels) {
        unpremultiply(&mut pixels);
    }
    bgra_to_rgba(&mut pixels);
    Some(AppIcon { width: width as u32, height: height as u32, rgba: pixels })
}
