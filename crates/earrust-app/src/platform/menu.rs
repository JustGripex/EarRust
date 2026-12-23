//! The tray icon's context menu: a plain Win32 popup menu that follows the
//! light/dark mode.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MF_SEPARATOR, MF_STRING, PostMessageW,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenuEx, WM_NULL,
};
use windows::core::{PCSTR, PCWSTR, w};

use super::wide;
use crate::strings::Strings;
use crate::theme::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuChoice {
    SoundSettings,
    Quit,
}

const SOUND_SETTINGS: u32 = 1;
const QUIT: u32 = 2;

/// Shows the menu at a screen position and waits for the user's choice.
/// Pumps messages meanwhile, so the caller must not hold any borrow.
pub fn show(owner: HWND, at: POINT, strings: &Strings) -> Option<MenuChoice> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let choice = fill(menu, strings).and_then(|()| {
            // Without this the menu would not close when clicking elsewhere.
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY;
            let picked = TrackPopupMenuEx(menu, flags.0, at.x, at.y, owner, None);
            // Documented companion of the call above: makes the next click register.
            let _ = PostMessageW(Some(owner), WM_NULL, Default::default(), Default::default());
            match picked.0 as u32 {
                SOUND_SETTINGS => Some(MenuChoice::SoundSettings),
                QUIT => Some(MenuChoice::Quit),
                _ => None,
            }
        });
        let _ = DestroyMenu(menu);
        choice
    }
}

unsafe fn fill(menu: HMENU, strings: &Strings) -> Option<()> {
    let settings = wide(strings.open_sound_settings);
    let quit = wide(strings.quit);
    unsafe {
        AppendMenuW(
            menu,
            MF_STRING,
            SOUND_SETTINGS as usize,
            PCWSTR(settings.as_ptr()),
        )
        .ok()?;
        AppendMenuW(menu, MF_SEPARATOR, 0, None).ok()?;
        AppendMenuW(menu, MF_STRING, QUIT as usize, PCWSTR(quit.as_ptr())).ok()
    }
}

/// Lets classic menus of this process follow the given mode. Windows has no
/// documented API for it; File Explorer and most tray apps use these exports.
/// Does nothing where they are missing.
pub fn set_mode(mode: Mode) {
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;

    unsafe {
        let Ok(uxtheme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return;
        };
        let export = |ordinal: usize| GetProcAddress(uxtheme, PCSTR(ordinal as *const u8));
        if let (Some(set), Some(flush)) = (export(135), export(136)) {
            // The signatures are the ones the shell itself relies on since Windows 10 1903.
            let set: SetPreferredAppMode = std::mem::transmute(set);
            let flush: FlushMenuThemes = std::mem::transmute(flush);
            set(if mode == Mode::Dark {
                FORCE_DARK
            } else {
                FORCE_LIGHT
            });
            flush();
        }
    }
}
