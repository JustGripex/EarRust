//! The end of the Windows session while the setup is at work.
//!
//! GPUI agrees to every sign-out and shutdown. When it comes to that, GPUI runs
//! what was registered with `App::on_app_quit` and ends the process at once, so
//! the engine is waited for in there. Windows gives a program a few seconds for
//! this, and then asks the user what to do: with the reason from here, and only
//! because the window is visible.

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::core::HSTRING;

/// What Windows says about our window while it waits for it. For the thread that
/// the window belongs to.
pub struct SessionBlock {
    window: HWND,
    reason: Option<&'static str>,
}

impl SessionBlock {
    /// Without a reason yet. `None` if that is not a window of Windows.
    pub fn of(window: &Window) -> Option<Self> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(Self {
                window: HWND(handle.hwnd.get() as *mut _),
                reason: None,
            }),
            _ => None,
        }
    }

    /// `None` as soon as there is nothing to wait for.
    pub fn set(&mut self, reason: Option<&'static str>) {
        if self.reason == reason {
            return;
        }
        self.reason = reason;
        // SAFETY: only passes on a handle, which may even be outdated, and a
        // text that outlives the call.
        let result = unsafe {
            match reason {
                Some(reason) => ShutdownBlockReasonCreate(self.window, &HSTRING::from(reason)),
                None => ShutdownBlockReasonDestroy(self.window),
            }
        };
        if let Err(error) = result {
            // The engine is waited for nevertheless.
            eprintln!("earrust: Windows does not take the reason for waiting: {error}");
        }
    }
}
