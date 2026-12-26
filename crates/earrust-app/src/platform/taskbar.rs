//! Finds the taskbar, the monitor it is on and that monitor's scale.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHAppBarMessage, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GA_ROOT, GetAncestor, GetClassNameW, GetWindowThreadProcessId,
    USER_DEFAULT_SCREEN_DPI, WINDOW_STYLE, WS_CAPTION, WS_MAXIMIZE, WS_THICKFRAME, WindowFromPoint,
};
use windows::core::w;

use crate::flyout::{Anchor, Edge, Rect};
use crate::platform::window_fx::NativeWindow;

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

/// Whether the active window (or shell notification state) is a fullscreen app
/// or game, where stealing foreground focus would minimize or disrupt it.
pub fn is_fullscreen_window(foreground: Option<NativeWindow>) -> bool {
    let Some(window) = foreground.filter(|window| window.is_usable()) else {
        return false;
    };
    if is_desktop_class(&window.class_name()) {
        return false;
    }
    let target = unsafe { MonitorFromWindow(window.hwnd(), MONITOR_DEFAULTTONEAREST) };
    let (monitor, _) = monitor_rects(target);
    if window
        .window_rect()
        .is_some_and(|rect| is_fullscreen(rect, monitor, window.style()))
    {
        return true;
    }
    // Deliberately excludes `QUNS_BUSY`, which reports true system-wide even
    // when the foreground window is a normal app on a secondary monitor, and
    // `QUNS_PRESENTATION_MODE`, a switch of the user against notifications that
    // says nothing about any window. Slides that fill the monitor were found above.
    unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Placement for the global shortcut: over the active window's monitor, flush
/// with the screen corner when `is_fullscreen` is true.
pub fn active_anchor(
    foreground: Option<NativeWindow>,
    is_fullscreen: bool,
    icon: Option<Rect>,
) -> Anchor {
    let primary = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let usable = foreground.filter(|window| window.is_usable());
    let target = usable.map_or(primary, |window| unsafe {
        MonitorFromWindow(window.hwnd(), MONITOR_DEFAULTTONEAREST)
    });
    let (monitor, work) = monitor_rects(target);
    if is_fullscreen {
        Anchor {
            edge: Edge::Bottom,
            monitor,
            work: monitor,
            hidden_taskbar: None,
            icon: None,
            scale: monitor_scale(target),
        }
    } else if target == primary {
        anchor(icon)
    } else {
        Anchor {
            edge: Edge::Bottom,
            monitor,
            work,
            hidden_taskbar: None,
            icon: None,
            scale: monitor_scale(target),
        }
    }
}

fn is_desktop_class(name: &str) -> bool {
    matches!(
        name,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn is_fullscreen(window: Rect, monitor: Rect, style: WINDOW_STYLE) -> bool {
    covers(window, monitor) && !is_maximized(style)
}

/// Whether an ordinary window has been maximized. Where no taskbar takes room
/// away, such a window covers the whole monitor and its frame even sticks out,
/// but people work in it like in any other. A game or a video without borders
/// has no frame, whatever else it says about itself.
fn is_maximized(style: WINDOW_STYLE) -> bool {
    style.contains(WS_MAXIMIZE) && (style.contains(WS_CAPTION) || style.contains(WS_THICKFRAME))
}

fn covers(window: Rect, monitor: Rect) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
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
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_BORDER, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
    };

    use super::*;

    #[test]
    fn only_the_shell_counts_as_tray() {
        assert!(is_tray_class("Shell_TrayWnd"));
        assert!(is_tray_class("TopLevelWindowForOverflowXamlIsland"));
        // Explorer windows belong to the same process.
        assert!(!is_tray_class("CabinetWClass"));
        assert!(!is_tray_class(""));
    }

    #[test]
    fn recognizes_desktop_and_shell_windows() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ] {
            assert!(is_desktop_class(class), "{class}");
        }
        assert!(!is_desktop_class("POEWindowClass"));
        assert!(!is_desktop_class("CabinetWClass"));
    }

    #[test]
    fn a_window_as_large_as_its_monitor_covers_it() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert!(covers(monitor, monitor));
        assert!(!covers(
            Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032,
            },
            monitor
        ));
        let left_monitor = Rect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert!(covers(left_monitor, left_monitor));
        assert!(!covers(monitor, left_monitor));
    }

    #[test]
    fn a_maximized_window_is_not_a_game() {
        let monitor = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // How a maximized window lies on a monitor without a taskbar.
        let overhanging = Rect {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };
        // Most windows, and those that draw their own title bar.
        let framed = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let own_title = WS_POPUP | WS_THICKFRAME | WS_VISIBLE;
        for style in [framed, own_title] {
            for window in [monitor, overhanging] {
                let maximized = style | WS_MAXIMIZE;
                assert!(!is_fullscreen(window, monitor, maximized), "{style:?}");
            }
            // A game that was made as large as the monitor without that.
            assert!(is_fullscreen(monitor, monitor, style), "{style:?}");
        }
        // Without a frame it is no ordinary window, even if it is maximized.
        let borderless = WS_POPUP | WS_VISIBLE;
        for style in [borderless, borderless | WS_BORDER, borderless | WS_MAXIMIZE] {
            assert!(is_fullscreen(monitor, monitor, style), "{style:?}");
        }
    }
}
