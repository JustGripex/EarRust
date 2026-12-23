//! Finds the taskbar, the monitor it is on and that monitor's scale.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA,
    SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GA_ROOT, GetAncestor, GetClassNameW, GetWindowThreadProcessId,
    USER_DEFAULT_SCREEN_DPI, WindowFromPoint,
};
use windows::core::w;

use crate::flyout::{Anchor, Edge, Rect};

fn window() -> Option<HWND> {
    unsafe {
        FindWindowW(w!("Shell_TrayWnd"), None)
            .ok()
            .filter(|hwnd| !hwnd.is_invalid())
    }
}

/// Scale of the taskbar, which decides the tray icon size.
pub fn dpi() -> u32 {
    window()
        .map(|hwnd| unsafe { GetDpiForWindow(hwnd) })
        .filter(|dpi| *dpi != 0)
        .unwrap_or(USER_DEFAULT_SCREEN_DPI)
}

/// Whether the topmost window at a point of the screen belongs to the taskbar
/// or to its overflow popup.
pub fn is_at(point: POINT) -> bool {
    unsafe {
        let top = GetAncestor(WindowFromPoint(point), GA_ROOT);
        let mut name = [0; 64];
        let length = GetClassNameW(top, &mut name).max(0) as usize;
        is_tray_class(&String::from_utf16_lossy(&name[..length]))
            && process_of(top) == window().and_then(process_of)
    }
}

fn is_tray_class(name: &str) -> bool {
    matches!(
        name,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            // The overflow popup in Windows 11 and 10.
            | "TopLevelWindowForOverflowXamlIsland"
            | "NotifyIconOverflowWindow"
    )
}

fn process_of(hwnd: HWND) -> Option<u32> {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    (process != 0).then_some(process)
}

/// Everything needed to place the flyout. `icon` is the tray icon's screen
/// rectangle if the shell knows it.
pub fn anchor(icon: Option<Rect>) -> Anchor {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window().unwrap_or_default(),
        ..Default::default()
    };
    let (found, state) = unsafe {
        let found = SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) != 0;
        (
            found,
            SHAppBarMessage(ABM_GETSTATE, &mut APPBARDATA { ..data }),
        )
    };
    let edge = match data.uEdge {
        _ if !found => Edge::Bottom,
        ABE_LEFT => Edge::Left,
        ABE_TOP => Edge::Top,
        ABE_RIGHT => Edge::Right,
        _ => Edge::Bottom,
    };
    // The main taskbar is always on the primary monitor. Its rectangle is no
    // help: hidden, it lies almost entirely on whatever is next to that.
    let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let (bounds, work) = monitor_rects(monitor);
    Anchor {
        edge,
        monitor: bounds,
        work,
        // An auto-hidden taskbar is not subtracted from the work area, yet
        // slides in over it while the user is on the tray.
        hidden_taskbar: (found && state as u32 & ABS_AUTOHIDE != 0).then(|| data.rc.into()),
        icon,
        scale: monitor_scale(monitor),
    }
}

fn monitor_rects(monitor: HMONITOR) -> (Rect, Rect) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        (info.rcMonitor.into(), info.rcWork.into())
    } else {
        let fallback = Rect::from(RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        });
        (fallback, fallback)
    }
}

fn monitor_scale(monitor: HMONITOR) -> f32 {
    let (mut x, mut y) = (0, 0);
    match unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } {
        Ok(()) if x != 0 => x as f32 / USER_DEFAULT_SCREEN_DPI as f32,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shell_counts_as_tray() {
        assert!(is_tray_class("Shell_TrayWnd"));
        assert!(is_tray_class("TopLevelWindowForOverflowXamlIsland"));
        // Explorer windows belong to the same process.
        assert!(!is_tray_class("CabinetWClass"));
        assert!(!is_tray_class(""));
    }
}
