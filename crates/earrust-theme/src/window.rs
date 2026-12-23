//! The hidden window that receives the theme broadcasts.

use std::cell::Cell;
use std::marker::PhantomData;

use windows::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, RegisterClassW,
    WM_CLOSE, WM_DWMCOLORIZATIONCOLORCHANGED, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("EarRust.ThemeWatcher");

thread_local! {
    /// Set by the window procedure, which always runs on the owning thread.
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// A never-shown top-level window. It must not be a message-only window:
/// those do not receive broadcasts. Destroyed on drop, on its own thread.
pub(crate) struct ListenerWindow {
    hwnd: HWND,
    // Windows belong to their creating thread, so this must not be `Send`.
    _not_send: PhantomData<*const ()>,
}

impl ListenerWindow {
    pub(crate) fn new() -> windows::core::Result<Self> {
        let hwnd = unsafe {
            let instance = HINSTANCE::from(GetModuleHandleW(None)?);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            // The class is shared by all watchers and lives as long as the process.
            if RegisterClassW(&class) == 0 {
                let error = Error::from_thread();
                if error.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
                    return Err(error);
                }
            }
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!("EarRust theme watcher"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        Ok(Self { hwnd, _not_send: PhantomData })
    }

    /// The raw window handle value, for sending test messages.
    pub(crate) fn id(&self) -> isize {
        self.hwnd.0 as isize
    }

    /// Dispatches everything in the queue and returns whether an appearance
    /// change was announced since the last call.
    pub(crate) fn drain(&self) -> bool {
        let mut message = MSG::default();
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        CHANGED.replace(false)
    }
}

impl Drop for ListenerWindow {
    fn drop(&mut self) {
        // Fails only if the window is already gone.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        // Every WM_SETTINGCHANGE counts: the area name in `lparam` differs per
        // setting and may be missing, while a superfluous read is cheap.
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
            CHANGED.set(true);
        }
        // Only the owner may destroy this window; the default would close it.
        WM_CLOSE => return LRESULT(0),
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
