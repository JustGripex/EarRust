//! What the keys of a keyboard type, which depends on its layout.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, HKL, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC, MapVirtualKeyExW,
    ToUnicodeEx, VK_CONTROL, VK_MENU, VK_SHIFT, VkKeyScanExW,
};

pub trait Keyboard {
    /// What a key types on its own. For `A` to `Z` Windows always answers with
    /// that capital letter, whatever the key types.
    fn character(&self, vk: u32) -> Option<char>;

    /// The key that types a character, and whether it takes Shift. `None` if it
    /// takes more than that, such as AltGr.
    fn scan(&self, ch: char) -> Option<(u32, bool)>;

    /// Whether a key types something while AltGr is held down, which for Windows
    /// is Ctrl and Alt. An accent that waits for the next letter counts.
    fn types_with_alt_gr(&self, vk: u32, shift: bool) -> bool;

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

    fn types_with_alt_gr(&self, vk: u32, shift: bool) -> bool {
        // Without this flag the question itself would count as typing and use
        // up an accent that waits for the next letter.
        const CHANGE_NOTHING: u32 = 0x4;
        const DOWN: u8 = 0x80;
        let mut state = [0; 256];
        state[usize::from(VK_CONTROL.0)] = DOWN;
        state[usize::from(VK_MENU.0)] = DOWN;
        state[usize::from(VK_SHIFT.0)] = if shift { DOWN } else { 0 };
        let mut typed = [0; 8];
        let layout = Some(self.0);
        let count = unsafe {
            let scan_code = MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC, layout);
            ToUnicodeEx(vk, scan_code, &state, &mut typed, CHANGE_NOTHING, layout)
        };
        match count {
            0 => false,
            // An accent.
            ..0 => true,
            // Ctrl alone turns letters into control characters.
            1.. => char::from_u32(typed[0].into()).is_none_or(|ch| !ch.is_control()),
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
