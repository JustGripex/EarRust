//! What the keys of a keyboard type, which depends on its layout.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, HKL, MAPVK_VK_TO_CHAR, MapVirtualKeyExW, VkKeyScanExW,
};

pub trait Keyboard {
    /// What a key types on its own. For `A` to `Z` Windows always answers with
    /// that capital letter, whatever the key types.
    fn character(&self, vk: u32) -> Option<char>;

    /// The key that types a character, and whether it takes Shift. `None` if it
    /// takes more than that, such as AltGr.
    fn scan(&self, ch: char) -> Option<(u32, bool)>;

    /// Whether a key is held down, as of the message that is being handled.
    fn is_down(&self, vk: u32) -> bool;
}

/// A layout that Windows has loaded.
pub struct InstalledKeyboard(HKL);

impl InstalledKeyboard {
    /// The one that is typed with right now.
    pub fn active() -> Self {
        Self(unsafe { GetKeyboardLayout(0) })
    }
}

impl Keyboard for InstalledKeyboard {
    fn character(&self, vk: u32) -> Option<char> {
        let found = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, Some(self.0)) };
        // The upper half only marks accents that wait for the next letter.
        char::from_u32(found & 0xffff).filter(|ch| !ch.is_control() && !ch.is_whitespace())
    }

    fn scan(&self, ch: char) -> Option<(u32, bool)> {
        let code_unit = u16::try_from(u32::from(ch)).ok()?;
        let packed = unsafe { VkKeyScanExW(code_unit, self.0) } as u16;
        // Bit 0 of the upper byte is Shift; the others are Ctrl, Alt and keys
        // that only few layouts have. All of them are set if there is no key.
        match packed >> 8 {
            0 => Some((u32::from(packed), false)),
            1 => Some((u32::from(packed & 0xff), true)),
            _ => None,
        }
    }

    fn is_down(&self, vk: u32) -> bool {
        unsafe { GetKeyState(vk as i32) < 0 }
    }
}

#[cfg(test)]
pub mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;

    use super::*;

    /// Turkish Q, if the user has it. Nothing is loaded or switched for this.
    pub fn installed_turkish_q() -> Option<InstalledKeyboard> {
        let mut layouts = [HKL::default(); 32];
        let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
        let mut layouts = layouts.into_iter().take(count.max(0) as usize);
        // The language, and the layout that is the usual one for it.
        let found = layouts.find(|layout| layout.0 as u32 == 0x041f_041f);
        found.map(InstalledKeyboard)
    }
}
