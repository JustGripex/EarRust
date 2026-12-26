//! DWM and window-manager effects for the flyout window: backdrop, rounded
//! corners, fading and placement.
//!
//! These calls send window messages that gpui handles by borrowing the app,
//! so they must run outside of any gpui update.

use gpui::{Rgba, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetClassNameW,
    GetClientRect, GetForegroundWindow, GetPropW, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, LWA_ALPHA,
    MA_NOACTIVATE, RemovePropW, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetLayeredWindowAttributes, SetPropW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WINDOW_STYLE, WM_MOUSEACTIVATE, WM_NCDESTROY,
    WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE,
};
use windows::core::{BOOL, Error, PCWSTR, Result, w};

/// Window property storing gpui's original window procedure while non-activating
/// mouse-click interception is installed.
const NO_ACTIVATE_PROP: PCWSTR = w!("EarRust.NoActivateProc");

use crate::flyout::Rect;
use crate::theme::color::{luminance, over};
use crate::theme::{Mode, Theme};

/// The native window behind a gpui window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeWindow(HWND);

impl From<HWND> for NativeWindow {
    fn from(hwnd: HWND) -> Self {
        Self(hwnd)
    }
}

impl NativeWindow {
    pub fn of(window: &Window) -> Option<Self> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(Self(HWND(handle.hwnd.get() as *mut _))),
            _ => None,
        }
    }

    /// One-time setup: rounded corners, no system open/close animation, and
    /// layering so the whole window (backdrop included) can fade.
    pub fn prepare(self) {
        self.set_attribute(DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND);
        self.set_attribute(DWMWA_TRANSITIONS_FORCEDISABLED, &BOOL::from(true));
        unsafe {
            let style = GetWindowLongPtrW(self.0, GWL_EXSTYLE);
            SetWindowLongPtrW(self.0, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }
    }

    /// Prevents the window from taking foreground focus when shown or clicked,
    /// so fullscreen games do not receive deactivation and minimize. After an
    /// error the window works, but a click may still take the focus.
    pub fn prepare_no_activate(self) -> Result<()> {
        unsafe {
            let style = GetWindowLongPtrW(self.0, GWL_EXSTYLE);
            SetWindowLongPtrW(self.0, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
            if GetPropW(self.0, NO_ACTIVATE_PROP).is_invalid() {
                intercept_activation(self.0, |original| {
                    SetPropW(self.0, NO_ACTIVATE_PROP, Some(original))
                })?;
            }
        }
        Ok(())
    }

    /// Applies everything about the theme that lives outside our own drawing.
    pub fn apply_theme(self, theme: &Theme) {
        let dark = if theme.high_contrast {
            luminance(theme.color.surface_solid) < 0.18
        } else {
            theme.mode == Mode::Dark
        };
        self.set_attribute(DWMWA_USE_IMMERSIVE_DARK_MODE, &BOOL::from(dark));
        let backdrop = if theme.backdrop {
            DWMSBT_TRANSIENTWINDOW
        } else {
            DWMSBT_NONE
        };
        self.set_attribute(DWMWA_SYSTEMBACKDROP_TYPE, &backdrop);
        let border = over(theme.color.outline, theme.color.surface_solid);
        self.set_attribute(DWMWA_BORDER_COLOR, &color_ref(border));
    }

    /// Overall opacity, 0–1.
    pub fn set_opacity(self, opacity: f32) {
        let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        unsafe {
            let _ = SetLayeredWindowAttributes(self.0, COLORREF(0), alpha, LWA_ALPHA);
        }
    }

    /// The visible part of the window on the screen. The window itself is
    /// larger: it keeps the invisible resize borders of ordinary windows.
    pub fn rect(self) -> Option<Rect> {
        let mut client = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            GetClientRect(self.0, &mut client).ok()?;
            ClientToScreen(self.0, &mut origin).ok().ok()?;
        }
        let (left, top) = (origin.x, origin.y);
        Some(Rect {
            left,
            top,
            right: left + client.right,
            bottom: top + client.bottom,
        })
    }

    /// Moves and sizes the window so that its visible part covers `rect`.
    pub fn set_rect(self, rect: Rect) {
        let mut window = RECT::default();
        let rect = match (unsafe { GetWindowRect(self.0, &mut window) }, self.rect()) {
            (Ok(()), Some(visible)) => Rect {
                left: rect.left - (visible.left - window.left),
                top: rect.top - (visible.top - window.top),
                right: rect.right + (window.right - visible.right),
                bottom: rect.bottom + (window.bottom - visible.bottom),
            },
            _ => rect,
        };
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
        unsafe {
            let _ = SetWindowPos(
                self.0,
                None,
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                flags,
            );
        }
    }

    /// Puts the window above other topmost windows, which a game can be. Only
    /// for a window that is not going to be activated: that does it by itself.
    pub fn raise(self) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        unsafe {
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    /// Makes the window visible, optionally giving it keyboard focus.
    pub fn show(self, focus: bool) {
        unsafe {
            let _ = ShowWindow(self.0, SW_SHOWNA);
            if focus {
                let _ = SetForegroundWindow(self.0);
            }
        }
    }

    pub(crate) fn hwnd(self) -> HWND {
        self.0
    }

    /// Whether the window still exists, is visible and is not minimized.
    pub fn is_usable(self) -> bool {
        !self.0.is_invalid()
            && unsafe {
                IsWindow(Some(self.0)).as_bool()
                    && IsWindowVisible(self.0).as_bool()
                    && !IsIconic(self.0).as_bool()
            }
    }

    /// The outer rectangle of the window in screen coordinates.
    pub fn window_rect(self) -> Option<Rect> {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.0, &mut rect) }.ok()?;
        Some(rect.into())
    }

    /// The style bits of the window, `WS_...`.
    pub fn style(self) -> WINDOW_STYLE {
        WINDOW_STYLE(unsafe { GetWindowLongPtrW(self.0, GWL_STYLE) } as u32)
    }

    /// The process that owns this window.
    pub fn process_id(self) -> Option<u32> {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(self.0, Some(&mut process)) };
        (process != 0).then_some(process)
    }

    /// The Win32 class name of this window.
    pub fn class_name(self) -> String {
        let mut name = [0; 64];
        let length = unsafe { GetClassNameW(self.0, &mut name) }.max(0) as usize;
        String::from_utf16_lossy(&name[..length])
    }

    /// Tries once more to get the keyboard focus.
    pub fn activate(self) {
        unsafe {
            let _ = SetForegroundWindow(self.0);
        }
    }

    pub fn is_foreground(self) -> bool {
        self == Self::foreground()
    }

    /// Whatever window the user is working in.
    pub fn foreground() -> Self {
        Self(unsafe { GetForegroundWindow() })
    }

    fn set_attribute<T>(self, attribute: DWMWINDOWATTRIBUTE, value: &T) {
        // Unsupported attributes on older builds fail harmlessly.
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.0,
                attribute,
                (&raw const *value).cast(),
                size_of::<T>() as u32,
            );
        }
    }
}

fn color_ref(color: Rgba) -> COLORREF {
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
    COLORREF(channel(color.r) | channel(color.g) << 8 | channel(color.b) << 16)
}

/// Puts [`no_activate_wnd_proc`] in front of the window's own procedure. That
/// one is handed to `keep` first: the new one looks it up for every message,
/// and without it the window would be dead. After an error the window has its
/// own procedure, as before.
fn intercept_activation(hwnd: HWND, keep: impl FnOnce(HANDLE) -> Result<()>) -> Result<()> {
    unsafe {
        let original = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if original == 0 {
            return Err(Error::from_thread());
        }
        keep(HANDLE(original as *mut _))?;
        let ours = no_activate_wnd_proc as *const () as isize;
        if SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours) == 0 {
            let error = Error::from_thread();
            let _ = RemovePropW(hwnd, NO_ACTIVATE_PROP);
            return Err(error);
        }
    }
    Ok(())
}

/// Intercepts `WM_MOUSEACTIVATE` before gpui returns `MA_ACTIVATE`, allowing
/// clicks and slider drags without stealing foreground focus from a game.
unsafe extern "system" fn no_activate_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    unsafe {
        let prev = if message == WM_NCDESTROY {
            let saved = RemovePropW(hwnd, NO_ACTIVATE_PROP).unwrap_or_default();
            if !saved.is_invalid() {
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, saved.0 as isize);
            }
            saved
        } else {
            GetPropW(hwnd, NO_ACTIVATE_PROP)
        };
        if !prev.is_invalid() {
            // SAFETY: `prev` is what `GetWindowLongPtrW(GWLP_WNDPROC)` returned in
            // `intercept_activation`, so it is a valid `WNDPROC` function pointer.
            let proc: WNDPROC = std::mem::transmute(prev.0);
            CallWindowProcW(proc, hwnd, message, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_OUTOFMEMORY;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, MA_ACTIVATE, SendMessageW, WINDOW_EX_STYLE,
        WM_GETTEXTLENGTH,
    };

    use super::*;

    /// A window with a text that never gets onto the screen.
    struct Hidden(NativeWindow);

    impl Hidden {
        fn new() -> Self {
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("EarRust"),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                )
            };
            Self(hwnd.expect("a window").into())
        }

        fn send(&self, message: u32) -> u32 {
            unsafe { SendMessageW(self.0.hwnd(), message, None, None) }.0 as u32
        }

        fn procedure(&self) -> isize {
            unsafe { GetWindowLongPtrW(self.0.hwnd(), GWLP_WNDPROC) }
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.0.hwnd()) }.expect("still there");
        }
    }

    #[test]
    fn a_click_does_not_activate_and_everything_else_gets_through() {
        let window = Hidden::new();
        assert_eq!(window.send(WM_MOUSEACTIVATE), MA_ACTIVATE);
        // The second time there is nothing left to do.
        for _ in 0..2 {
            window.0.prepare_no_activate().expect("a window of ours");
            assert_eq!(window.send(WM_MOUSEACTIVATE), MA_NOACTIVATE);
            assert_eq!(window.send(WM_GETTEXTLENGTH), 7);
        }
    }

    #[test]
    fn a_window_keeps_its_own_procedure_if_that_cannot_be_kept_elsewhere() {
        let window = Hidden::new();
        let own = window.procedure();
        let refused = intercept_activation(window.0.hwnd(), |_| Err(E_OUTOFMEMORY.into()));
        assert!(refused.is_err());
        assert_eq!(window.procedure(), own);
        assert_eq!(window.send(WM_GETTEXTLENGTH), 7);
    }

    #[test]
    fn a_window_that_is_gone_is_an_error() {
        let gone = NativeWindow::from(HWND::default());
        assert!(gone.prepare_no_activate().is_err());
    }
}
