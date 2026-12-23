//! Reads the current settings from Windows.

use std::sync::OnceLock;

use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW,
    COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::BOOL;

use crate::color::Rgba;
use crate::decode;
use crate::model::{AccentPalette, ColorMode, HighContrastColors, SystemTheme};
use crate::registry::{read_dword, read_small_binary};

pub(crate) const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
pub(crate) const ACCENT_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
pub(crate) const ACCESSIBILITY_KEY: &str = r"Software\Microsoft\Accessibility";
const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";

impl SystemTheme {
    /// Reads the current settings. Never fails: a value that cannot be read
    /// falls back to the Windows default.
    ///
    /// Safe to call from any thread, whether or not it has initialized COM,
    /// and it never changes the calling thread's apartment. The first call
    /// keeps the process-wide multithreaded apartment alive until the process
    /// exits, which does not stop any thread from becoming an STA later.
    pub fn read() -> SystemTheme {
        let personalize = |name| read_dword(HKEY_CURRENT_USER, PERSONALIZE_KEY, name);
        SystemTheme {
            app_mode: decode::mode(personalize("AppsUseLightTheme"), ColorMode::Light),
            system_mode: decode::mode(personalize("SystemUsesLightTheme"), ColorMode::Dark),
            accent: accent_palette(),
            accent_on_surfaces: decode::flag(personalize("ColorPrevalence"), false),
            high_contrast: high_contrast(),
            transparency_effects: decode::flag(personalize("EnableTransparency"), true),
            animations_enabled: animations_enabled(),
            text_scale: decode::text_scale(read_dword(HKEY_CURRENT_USER, ACCESSIBILITY_KEY, "TextScaleFactor")),
        }
    }
}

/// Tries the WinRT palette, then its registry copy, then shades derived from
/// the DWM accent, then the default blue.
fn accent_palette() -> AccentPalette {
    ui_settings_palette()
        .or_else(registry_palette)
        .or_else(|| read_dword(HKEY_CURRENT_USER, DWM_KEY, "AccentColor").map(decode::accent_abgr).map(decode::derive_palette))
        .unwrap_or(AccentPalette::WINDOWS_BLUE)
}

fn registry_palette() -> Option<AccentPalette> {
    decode::palette_blob(&read_small_binary(HKEY_CURRENT_USER, ACCENT_KEY, "AccentPalette")?)
}

fn ui_settings_palette() -> Option<AccentPalette> {
    if !keep_mta_alive() {
        return None;
    }
    let settings = UISettings::new().ok()?;
    let color = |kind| settings.GetColorValue(kind).ok().map(|c| Rgba::rgb(c.R, c.G, c.B));
    Some(AccentPalette {
        accent: color(UIColorType::Accent)?,
        light1: color(UIColorType::AccentLight1)?,
        light2: color(UIColorType::AccentLight2)?,
        light3: color(UIColorType::AccentLight3)?,
        dark1: color(UIColorType::AccentDark1)?,
        dark2: color(UIColorType::AccentDark2)?,
        dark3: color(UIColorType::AccentDark3)?,
    })
}

/// Makes WinRT usable on threads that never initialized COM, without joining
/// them to an apartment.
///
/// The usage count is deliberately never released: the `windows` crate caches
/// activation factories in statics, and those must not outlive COM.
fn keep_mta_alive() -> bool {
    static ALIVE: OnceLock<bool> = OnceLock::new();
    *ALIVE.get_or_init(|| unsafe { CoIncrementMTAUsage() }.is_ok())
}

fn high_contrast() -> Option<HighContrastColors> {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    info.dwFlags.contains(HCF_HIGHCONTRASTON).then(system_colors)
}

fn system_colors() -> HighContrastColors {
    let color = |index: SYS_COLOR_INDEX| decode::colorref(unsafe { GetSysColor(index) });
    HighContrastColors {
        window: color(COLOR_WINDOW),
        window_text: color(COLOR_WINDOWTEXT),
        highlight: color(COLOR_HIGHLIGHT),
        highlight_text: color(COLOR_HIGHLIGHTTEXT),
        button_face: color(COLOR_BTNFACE),
        button_text: color(COLOR_BTNTEXT),
        gray_text: color(COLOR_GRAYTEXT),
        hotlight: color(COLOR_HOTLIGHT),
    }
}

fn animations_enabled() -> bool {
    let mut enabled = BOOL::from(true);
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    result.is_err() || enabled.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_OK};
    use windows::Win32::System::Com::{
        APTTYPE, APTTYPE_MAINSTA, APTTYPE_STA, APTTYPEQUALIFIER, COINIT, COINIT_APARTMENTTHREADED,
        COINIT_MULTITHREADED, CoGetApartmentType, CoInitializeEx, CoUninitialize,
    };

    fn on_new_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::spawn(work).join().unwrap()
    }

    #[test]
    fn winrt_palette_is_available_and_matches_the_registry() {
        let winrt = ui_settings_palette().expect("UISettings must work on Windows 11");
        if let Some(registry) = registry_palette() {
            assert_eq!(winrt, registry);
        }
    }

    #[test]
    fn reads_the_same_theme_from_every_apartment() {
        let plain = on_new_thread(SystemTheme::read);
        let in_apartment = |mode: COINIT| {
            on_new_thread(move || unsafe {
                assert_eq!(CoInitializeEx(None, mode), S_OK);
                let theme = SystemTheme::read();
                CoUninitialize();
                theme
            })
        };
        assert_eq!(in_apartment(COINIT_APARTMENTTHREADED), plain);
        assert_eq!(in_apartment(COINIT_MULTITHREADED), plain);
        // The cached WinRT factory must survive the CoUninitialize calls above.
        assert_eq!(on_new_thread(SystemTheme::read), plain);
    }

    #[test]
    fn read_keeps_an_sta_thread_sta() {
        on_new_thread(|| unsafe {
            assert_eq!(CoInitializeEx(None, COINIT_APARTMENTTHREADED), S_OK);
            SystemTheme::read();
            let (mut kind, mut qualifier) = (APTTYPE::default(), APTTYPEQUALIFIER::default());
            CoGetApartmentType(&mut kind, &mut qualifier).unwrap();
            assert!(kind == APTTYPE_STA || kind == APTTYPE_MAINSTA, "{kind:?}");
            CoUninitialize();
        });
    }

    #[test]
    fn read_does_not_join_an_uninitialized_thread_to_an_apartment() {
        on_new_thread(|| unsafe {
            SystemTheme::read();
            let result = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            assert_ne!(result, RPC_E_CHANGED_MODE);
            assert_eq!(result, S_OK);
            CoUninitialize();
        });
    }

    #[test]
    fn system_colors_are_readable_even_without_a_contrast_theme() {
        let colors = system_colors();
        assert_ne!(colors.window, colors.window_text);
    }
}
