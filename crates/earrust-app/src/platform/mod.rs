//! Thin wrappers around the Win32 calls gpui has no equivalent for.

pub mod dll_search;
pub mod instance;
pub mod locale;
pub mod menu;
pub mod run_key;
pub mod taskbar;
pub mod window_fx;

use std::cell::Cell;
use std::time::{Duration, Instant};

use earrust_update::REPOSITORY;
use gpui::App;
use windows::Win32::Foundation::RECT;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::w;

use crate::flyout::Rect;

impl From<RECT> for Rect {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

/// A null-terminated UTF-16 copy of `text`.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Opens the sound page of the Windows settings. gpui does it on another
/// thread, which matters: starting it can process messages, and those must
/// not arrive while the app is borrowed.
pub fn open_sound_settings(cx: &App) {
    cx.open_url("ms-settings:sound");
}

/// Opens the project on GitHub in the browser.
pub fn open_project_page(cx: &App) {
    cx.open_url(&project_page());
}

fn project_page() -> String {
    format!("https://github.com/{REPOSITORY}")
}

/// The Windows setting for how many lines one wheel notch scrolls.
pub fn wheel_lines() -> u32 {
    let mut lines: u32 = 0;
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&raw mut lines).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_ok() { lines } else { 0 }
}

/// Minimum interval between volume feedback chimes (e.g. during rapid wheel scrolling).
const VOLUME_FEEDBACK_COOLDOWN: Duration = Duration::from_millis(120);

/// Plays the native Windows default sound ("SystemDefault") asynchronously so
/// the user can hear the current master volume level, matching the built-in
/// Windows volume slider.
pub fn play_volume_feedback() {
    thread_local! {
        static LAST_PLAYED: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    let now = Instant::now();
    let allowed = LAST_PLAYED.with(|last| {
        if last
            .get()
            .is_some_and(|prev| now.saturating_duration_since(prev) < VOLUME_FEEDBACK_COOLDOWN)
        {
            false
        } else {
            last.set(Some(now));
            true
        }
    });
    if allowed {
        unsafe {
            let _ = PlaySoundW(
                w!("SystemDefault"),
                None,
                SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_page_is_the_repository_on_github() {
        assert_eq!(project_page(), "https://github.com/JustGripex/EarRust");
    }
}
