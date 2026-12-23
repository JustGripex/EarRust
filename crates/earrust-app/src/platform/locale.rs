//! The user's Windows display language.

use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub fn ui_language() -> u16 {
    unsafe { GetUserDefaultUILanguage() }
}
