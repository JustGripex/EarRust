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
    CallWindowProcW, DefWindowProcW, GWL_EXSTYLE, GWLP_WNDPROC, GetClassNameW, GetClientRect,
    GetForegroundWindow, GetPropW, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, LWA_ALPHA, MA_NOACTIVATE, RemovePropW,
    SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SetForegroundWindow, SetLayeredWindowAttributes, SetPropW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WM_MOUSEACTIVATE, WM_NCDESTROY, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE,
};
use windows::core::{BOOL, PCWSTR, w};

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
    /// so fullscreen games do not receive deactivation and minimize.
    pub fn prepare_no_activate(self) {
        unsafe {
            let style = GetWindowLongPtrW(self.0, GWL_EXSTYLE);
            SetWindowLongPtrW(self.0, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
            if GetPropW(self.0, NO_ACTIVATE_PROP).is_invalid() {
                let prev = SetWindowLongPtrW(
                    self.0,
                    GWLP_WNDPROC,
                    no_activate_wnd_proc as *const () as isize,
                );
                if prev != 0 {
                    let _ = SetPropW(self.0, NO_ACTIVATE_PROP, Some(HANDLE(prev as *mut _)));
                }
            }
        }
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
            // SAFETY: `prev` was saved directly from `SetWindowLongPtrW(GWLP_WNDPROC, ...)`
            // in `prepare_no_activate`, so it is a valid `WNDPROC` function pointer.
            let proc: WNDPROC = std::mem::transmute(prev.0);
            CallWindowProcW(proc, hwnd, message, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
    }
}
