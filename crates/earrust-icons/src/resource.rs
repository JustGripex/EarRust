//! Icons stored in executables, DLLs and `.ico` files, read frame by frame so
//! that Windows never gets to hand out a scaled-up small one.

use std::path::Path;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    EnumResourceNamesW, FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW,
    LoadResource, LockResource, SizeofResource,
};
use windows::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};
use windows::core::{BOOL, PCWSTR};

use crate::com::path_to_wide;
use crate::dib::decode_icon_dib;
use crate::frames::{DirectoryKind, Frame, parse_directory, rank_frames};
use crate::pixels::AppIcon;
use crate::wic::decode_image;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_ICO_LEN: u64 = 16 << 20;

/// Loads the frame that suits `size` best, in its native size. `index` follows
/// the Windows convention: negative means resource id, otherwise position.
pub(crate) fn load_icon(path: &Path, index: i32, size: u32) -> Option<AppIcon> {
    match Module::open(path) {
        Some(module) => {
            let group = module.group_icon(index)?;
            let frames = parse_directory(&group, DirectoryKind::Resource);
            best_frame(frames, size, |frame| module.resource(&ResourceName::Id(frame.location as u16), RT_ICON))
        }
        None => load_ico_file(path, size),
    }
}

fn load_ico_file(path: &Path, size: u32) -> Option<AppIcon> {
    if std::fs::metadata(path).ok().filter(|meta| meta.is_file())?.len() > MAX_ICO_LEN {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    best_frame(parse_directory(&data, DirectoryKind::File), size, |frame| {
        let start = frame.location as usize;
        data.get(start..start.checked_add(frame.len as usize)?).map(<[u8]>::to_vec)
    })
}

/// Decodes the best frame, falling back to the next one if it is damaged.
fn best_frame(mut frames: Vec<Frame>, size: u32, read: impl Fn(&Frame) -> Option<Vec<u8>>) -> Option<AppIcon> {
    rank_frames(&mut frames, size);
    frames.iter().find_map(|frame| {
        let data = read(frame)?;
        if data.starts_with(PNG_SIGNATURE) { decode_image(&data) } else { decode_icon_dib(&data) }
    })
}

/// Name of a resource: a number or a string.
enum ResourceName {
    Id(u16),
    /// Null-terminated.
    Text(Vec<u16>),
}

impl ResourceName {
    /// Copies the name an enumeration callback received.
    ///
    /// # Safety
    /// `name` must be a resource id or a valid null-terminated string.
    unsafe fn copy_from(name: PCWSTR) -> Self {
        // Windows encodes numeric ids as pointers below 64 KiB.
        match u16::try_from(name.0 as usize) {
            Ok(id) => Self::Id(id),
            Err(_) => Self::Text(unsafe { name.as_wide() }.iter().copied().chain([0]).collect()),
        }
    }

    fn as_pcwstr(&self) -> PCWSTR {
        match self {
            Self::Id(id) => PCWSTR(usize::from(*id) as *const u16),
            Self::Text(text) => PCWSTR(text.as_ptr()),
        }
    }
}

/// A PE file mapped for reading its resources; none of its code runs.
struct Module(HMODULE);

impl Module {
    fn open(path: &Path) -> Option<Self> {
        let wide = path_to_wide(path);
        // The image-resource flag lets Windows redirect to the `.mun` file that
        // holds the icons of many system DLLs.
        let flags = LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE;
        unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, flags) }.ok().map(Self)
    }

    /// Contents of the icon group with that id or position.
    fn group_icon(&self, index: i32) -> Option<Vec<u8>> {
        let name = if index < 0 {
            ResourceName::Id(u16::try_from(index.unsigned_abs()).ok()?)
        } else {
            self.group_icon_name(index as usize)?
        };
        self.resource(&name, RT_GROUP_ICON)
    }

    fn group_icon_name(&self, position: usize) -> Option<ResourceName> {
        struct Search {
            remaining: usize,
            found: Option<ResourceName>,
        }

        unsafe extern "system" fn visit(_: HMODULE, _: PCWSTR, name: PCWSTR, search: isize) -> BOOL {
            // The pointer comes from the call below and outlives the enumeration.
            let search = unsafe { &mut *(search as *mut Search) };
            if search.remaining == 0 {
                search.found = Some(unsafe { ResourceName::copy_from(name) });
                return false.into();
            }
            search.remaining -= 1;
            true.into()
        }

        let mut search = Search { remaining: position, found: None };
        // Stopping early makes this report failure, so only `found` counts.
        let _ = unsafe { EnumResourceNamesW(Some(self.0), RT_GROUP_ICON, Some(visit), &raw mut search as isize) };
        search.found
    }

    fn resource(&self, name: &ResourceName, kind: PCWSTR) -> Option<Vec<u8>> {
        unsafe {
            let info = FindResourceW(Some(self.0), name.as_pcwstr(), kind);
            if info.is_invalid() {
                return None;
            }
            let len = SizeofResource(Some(self.0), info) as usize;
            let data = LockResource(LoadResource(Some(self.0), info).ok()?).cast::<u8>();
            // The memory belongs to the module, hence the copy.
            (!data.is_null() && len > 0).then(|| std::slice::from_raw_parts(data, len).to_vec())
        }
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}
