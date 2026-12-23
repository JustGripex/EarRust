//! DWM and window-manager effects for the flyout window: backdrop, rounded
//! corners, fading and placement.
//!
//! These calls send window messages that gpui handles by borrowing the app,
//! so they must run outside of any gpui update.

use gpui::{Rgba, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, LWA_ALPHA,
    SW_SHOWNA, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_LAYERED,
};
use windows::core::BOOL;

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

    /// Makes the window visible, optionally giving it keyboard focus.
    pub fn show(self, focus: bool) {
        unsafe {
            let _ = ShowWindow(self.0, SW_SHOWNA);
            if focus {
                let _ = SetForegroundWindow(self.0);
            }
        }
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
