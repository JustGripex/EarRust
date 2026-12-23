//! PNG decoding through the Windows Imaging Component.

use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory, WICConvertBitmapSource,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::SHCreateMemStream;

use crate::pixels::AppIcon;

/// Larger images are refused instead of allocating a huge buffer.
const MAX_SIDE: u32 = 4096;

/// Decodes an image file held in memory (PNG for icons and package logos).
/// Expects COM to be initialized.
pub(crate) fn decode_image(data: &[u8]) -> Option<AppIcon> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        // The stream copies the data.
        let stream = SHCreateMemStream(Some(data))?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        // This format has straight alpha, whatever the file uses.
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame).ok()?;

        let (mut width, mut height) = (0, 0);
        source.GetSize(&mut width, &mut height).ok()?;
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return None;
        }
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        // A null rectangle selects the whole image.
        source.CopyPixels(std::ptr::null(), width * 4, &mut rgba).ok()?;
        Some(AppIcon { width, height, rgba })
    }
}
