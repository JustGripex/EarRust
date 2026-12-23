//! Reads what is needed from an `AppxManifest.xml` with the system's parser.

use std::path::Path;

use windows::Win32::Storage::Packaging::Appx::{
    AppxFactory, IAppxFactory, IAppxManifestApplication, IAppxManifestReader,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::PCWSTR;

use crate::com::{take_pwstr, to_wide};

/// Logo attributes from most to least suitable, with their size at 100% scale.
const LOGOS: [(&str, u32); 5] =
    [("Square44x44Logo", 44), ("Square30x30Logo", 30), ("SmallLogo", 30), ("Square150x150Logo", 150), ("Logo", 150)];

/// An open manifest. COM must stay initialized while it lives.
pub(crate) struct Manifest(IAppxManifestReader);

impl Manifest {
    pub(crate) fn open(package_dir: &Path) -> Option<Self> {
        let xml = std::fs::read(package_dir.join("AppxManifest.xml")).ok()?;
        unsafe {
            let factory: IAppxFactory = CoCreateInstance(&AppxFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let stream = SHCreateMemStream(Some(&xml))?;
            factory.CreateManifestReader(&stream).ok().map(Self)
        }
    }

    /// The package's identity name, which its string resources are filed under.
    pub(crate) fn package_name(&self) -> Option<String> {
        unsafe { take_pwstr(self.0.GetPackageId().ok()?.GetName().ok()?) }
    }

    /// Display name of the package as a whole, possibly an `ms-resource:` one.
    pub(crate) fn package_display_name(&self) -> Option<String> {
        let name = to_wide("DisplayName");
        unsafe { take_pwstr(self.0.GetProperties().ok()?.GetStringValue(PCWSTR(name.as_ptr())).ok()?) }
    }

    pub(crate) fn apps(&self) -> Vec<ManifestApp> {
        let mut apps = Vec::new();
        if let Ok(entries) = unsafe { self.0.GetApplications() } {
            while unsafe { entries.GetHasCurrent() }.is_ok_and(|has| has.as_bool()) {
                apps.extend(unsafe { entries.GetCurrent() }.ok().map(ManifestApp));
                if unsafe { entries.MoveNext() }.is_err() {
                    break;
                }
            }
        }
        apps
    }
}

/// One `Application` element.
pub(crate) struct ManifestApp(IAppxManifestApplication);

impl ManifestApp {
    fn value(&self, name: &str) -> Option<String> {
        let name = to_wide(name);
        unsafe { take_pwstr(self.0.GetStringValue(PCWSTR(name.as_ptr())).ok()?) }
    }

    pub(crate) fn id(&self) -> Option<String> {
        self.value("Id")
    }

    /// Path of the app's executable relative to the package folder.
    pub(crate) fn executable(&self) -> Option<String> {
        self.value("Executable")
    }

    /// Possibly an `ms-resource:` reference.
    pub(crate) fn display_name(&self) -> Option<String> {
        self.value("DisplayName")
    }

    /// Color of the plate behind plain logos; `None` when it is transparent.
    pub(crate) fn plate_color(&self) -> Option<[u8; 3]> {
        parse_color(&self.value("BackgroundColor")?)
    }

    /// Declared logo files with their size at 100% scale, best kind first.
    pub(crate) fn logos(&self) -> impl Iterator<Item = (String, u32)> {
        LOGOS.iter().filter_map(|(name, size)| Some((self.value(name)?, *size)))
    }
}

/// Parses `#RRGGBB` and the color names worth handling.
fn parse_color(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        // The digit check is needed because the parser also accepts a sign.
        let is_rgb = hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
        let value = u32::from_str_radix(hex, 16).ok().filter(|_| is_rgb)?;
        let [_, r, g, b] = value.to_be_bytes();
        return Some([r, g, b]);
    }
    match text.to_ascii_lowercase().as_str() {
        "black" => Some([0, 0, 0]),
        "white" => Some([255, 255, 255]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plate_colors() {
        assert_eq!(parse_color("#1e94D0"), Some([0x1e, 0x94, 0xd0]));
        assert_eq!(parse_color("White"), Some([255; 3]));
        for text in ["transparent", "", "#12", "#+12345", "#zzzzzz"] {
            assert_eq!(parse_color(text), None, "{text}");
        }
    }
}
