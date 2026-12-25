//! The notification area icon: a hidden window that owns the icon, turns
//! shell callbacks into [`TrayEvent`]s and shows the context menu.

mod glyph;
mod hover;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::Rgba;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NOTIFY_ICON_MESSAGE, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
    Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    FindWindowW, GWLP_USERDATA, GetCursorPos, GetWindowLongPtrW, GetWindowThreadProcessId,
    KillTimer, PostMessageW, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_DOWN,
    RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_WHEEL, RegisterClassW, RegisterWindowMessageW,
    SM_CXSMICON, SetTimer, SetWindowLongPtrW, WHEEL_DELTA, WINDOW_STYLE, WM_APP, WM_CLOSE,
    WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_HOTKEY, WM_INPUT, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCCREATE, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WM_TIMER, WNDCLASSW,
    WS_EX_TOOLWINDOW,
};
use windows::core::w;

use crate::flyout::Rect;
use crate::hotkey::Hotkey;
use crate::platform::instance::Identity;
use crate::platform::menu::{self, MenuChoice};
use crate::platform::taskbar;
use crate::platform::window_fx::NativeWindow;
use crate::strings::Strings;
use glyph::Icon;
pub use glyph::Speaker;
use hover::{DWELL, Hover, Point, Verdict};

/// Shell callbacks for our icon.
const WM_TRAY: u32 = WM_APP + 1;
/// Sent by a second instance that wants the first one to show up.
const WM_SHOW_FLYOUT: u32 = WM_APP + 2;
const HOTKEY_ID: i32 = 1;
const ICON_ID: u32 = 1;
/// Tries again to put the icon in place after the shell refused.
const RETRY_TIMER: usize = 1;
const RETRY_INTERVAL_MS: u32 = 3000;
/// Runs while the pointer is arriving on the icon.
const DWELL_TIMER: usize = 2;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// The shell occasionally reports one click twice.
const DUPLICATE_CLICK: Duration = Duration::from_millis(80);
/// Longest tooltip the shell accepts, including the terminator.
const TOOLTIP_LEN: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayEvent {
    /// The left button went down on the icon.
    Press,
    /// Left click, or Enter/Space with the icon focused.
    Click,
    /// Another instance was started.
    Show,
    /// The global shortcut was pressed.
    Hotkey,
    /// A click landed outside the non-activating fullscreen overlay.
    OverlayOutsideClick,
    /// The pointer came to rest on the icon.
    Hover,
    /// The wheel turned over the icon, in notches; positive is up.
    Wheel(f32),
    Menu(MenuChoice),
    /// Colors, screen layout or other settings may have changed.
    EnvironmentChanged,
}

/// Whether the global shortcut is registered with Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HotkeyStatus {
    /// No shortcut is set (or recording paused it).
    #[default]
    Inactive,
    /// Registered and listening for `WM_HOTKEY`.
    Active,
    /// Windows refused registration, usually because another app holds it.
    Unavailable,
}

/// What the icon currently shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayFace {
    pub speaker: Speaker,
    pub color: Rgba,
    pub tooltip: String,
}

/// How far the shell has been told about the icon.
#[derive(Clone, Copy, Default)]
struct Registration {
    added: bool,
    /// Clicks are reported the way we expect.
    versioned: bool,
}

/// The tray icon. Lives on the UI thread; dropping it removes the icon.
pub struct Tray {
    state: Rc<TrayState>,
}

struct TrayState {
    hwnd: Cell<HWND>,
    events: async_channel::Sender<TrayEvent>,
    strings: Cell<&'static Strings>,
    face: RefCell<TrayFace>,
    /// The icon handed to the shell, with the pixel size it was drawn for.
    icon: RefCell<Option<(Icon, i32)>>,
    registration: Cell<Registration>,
    taskbar_created: u32,
    last_click: Cell<Option<Instant>>,
    /// Raw mouse input is on while hovering the icon or watching an overlay.
    hover: Cell<Hover>,
    overlay: Cell<Option<NativeWindow>>,
    raw_mouse_registered: Cell<bool>,
    dwell_began: Cell<Instant>,
    /// Currently registered global shortcut, if any.
    hotkey: Cell<Option<Hotkey>>,
    hotkey_active: Cell<bool>,
    /// The icon was taken away for good; nothing may bring it back.
    removed: Cell<bool>,
}

impl Tray {
    /// Creates the icon. Must be called on a thread that pumps messages.
    pub fn new(
        face: TrayFace,
        strings: &'static Strings,
        identity: Identity,
    ) -> windows::core::Result<(Self, async_channel::Receiver<TrayEvent>)> {
        let (events, receiver) = async_channel::unbounded();
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_procedure),
                hInstance: instance,
                lpszClassName: identity.window_class,
                ..Default::default()
            };
            RegisterClassW(&class);
            let state = Rc::new(TrayState {
                hwnd: Cell::new(HWND::default()),
                events,
                strings: Cell::new(strings),
                face: RefCell::new(face),
                icon: RefCell::new(None),
                registration: Cell::default(),
                // Broadcast when Explorer (re)starts and has lost all icons.
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                last_click: Cell::new(None),
                hover: Cell::default(),
                overlay: Cell::new(None),
                raw_mouse_registered: Cell::new(false),
                dwell_began: Cell::new(Instant::now()),
                hotkey: Cell::new(None),
                hotkey_active: Cell::new(false),
                removed: Cell::new(false),
            });
            // Top-level rather than message-only: broadcasts such as
            // TaskbarCreated and WM_SETTINGCHANGE only reach top-level windows.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                identity.window_class,
                w!("EarRust"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                // The state outlives the window: `Drop` destroys the window first.
                Some(Rc::as_ptr(&state).cast()),
            )?;
            state.hwnd.set(hwnd);
            state.sync();
            Ok((Self { state }, receiver))
        }
    }

    /// Updates icon and tooltip if anything visible changed.
    pub fn set_face(&self, face: TrayFace) {
        if *self.state.face.borrow() != face {
            let redraw = {
                let current = self.state.face.borrow();
                current.speaker != face.speaker || current.color != face.color
            };
            self.state.face.replace(face);
            if redraw {
                self.state.icon.take();
            }
            self.state.sync();
        }
    }

    /// Registers or clears the global shortcut on the tray window.
    pub fn set_hotkey(&self, shortcut: Option<Hotkey>) -> HotkeyStatus {
        self.state.set_hotkey(shortcut)
    }

    /// Watches for clicks outside a non-activating overlay so it can dismiss.
    pub fn set_overlay(&self, overlay: Option<NativeWindow>) {
        self.state.set_overlay(overlay);
    }

    /// Takes the icon out of the notification area, for good.
    pub fn remove(&self) {
        self.state.removed.set(true);
        self.state.set_overlay(None);
        self.state.stop_hovering();
        self.state.unregister_hotkey();
        self.state.registration.take();
        unsafe {
            let _ = KillTimer(Some(self.state.hwnd.get()), RETRY_TIMER);
            // Even if adding seemed to fail: it may just have taken too long.
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.state.data());
        }
    }

    pub fn icon_rect(&self) -> Option<Rect> {
        self.state.icon_rect()
    }

    /// Changes the language of the context menu.
    pub fn set_strings(&self, strings: &'static Strings) {
        self.state.strings.set(strings);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        unsafe {
            let _ = DestroyWindow(self.state.hwnd.get());
        }
    }
}

/// Asks the running instance to show its flyout.
pub fn wake_running_instance(identity: Identity) {
    unsafe {
        if let Ok(hwnd) = FindWindowW(identity.window_class, None) {
            // The user started this process, so it may take the foreground.
            // The other one may not unless that right is passed on.
            let mut process = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
            let _ = PostMessageW(Some(hwnd), WM_SHOW_FLYOUT, WPARAM(0), LPARAM(0));
        }
    }
}

impl TrayState {
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd.get(),
            uID: ICON_ID,
            ..Default::default()
        }
    }

    /// Brings the shell's copy of the icon in line with `face`.
    fn sync(&self) {
        if self.removed.get() {
            return;
        }
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, taskbar::dpi()) }.max(16);
        let face = self.face.borrow();
        let mut icon = self.icon.borrow_mut();
        if icon.as_ref().is_none_or(|(_, drawn)| *drawn != size) {
            *icon = Icon::draw(face.speaker, face.color, size).map(|icon| (icon, size));
        }

        let mut data = self.data();
        data.uFlags = NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        if let Some((icon, _)) = icon.as_ref() {
            data.uFlags |= NIF_ICON;
            data.hIcon = icon.handle();
        }
        copy_tooltip(&face.tooltip, &mut data.szTip);

        let notify =
            |action, data: &NOTIFYICONDATAW| unsafe { Shell_NotifyIconW(action, data) }.as_bool();
        let before = self.registration.get();
        let mut after = Registration {
            added: place_icon(before.added, |action| notify(action, &data)),
            versioned: before.added && before.versioned,
        };
        if after.added && !after.versioned {
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            after.versioned = notify(NIM_SETVERSION, &data);
        }
        self.registration.set(after);
        unsafe {
            if after.added && after.versioned {
                let _ = KillTimer(Some(self.hwnd.get()), RETRY_TIMER);
            } else {
                // The shell is busy or not there yet.
                SetTimer(Some(self.hwnd.get()), RETRY_TIMER, RETRY_INTERVAL_MS, None);
            }
        }
    }

    fn icon_rect(&self) -> Option<Rect> {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.hwnd.get(),
            uID: ICON_ID,
            ..Default::default()
        };
        unsafe { Shell_NotifyIconGetRect(&id) }.ok().map(Rect::from)
    }

    fn emit(&self, event: TrayEvent) {
        // The channel is unbounded and only closes at shutdown.
        let _ = self.events.try_send(event);
    }

    fn click(&self) {
        // The flyout may open right under the resting pointer.
        self.stop_hovering();
        let now = Instant::now();
        let duplicate = self
            .last_click
            .get()
            .is_some_and(|last| now.duration_since(last) < DUPLICATE_CLICK);
        self.last_click.set(Some(now));
        if !duplicate {
            self.emit(TrayEvent::Click);
        }
    }

    fn on_icon_message(&self, message: u32, at: POINT) {
        match message {
            WM_LBUTTONDOWN => self.emit(TrayEvent::Press),
            NIN_SELECT | NIN_KEYSELECT => self.click(),
            WM_CONTEXTMENU => {
                self.stop_hovering();
                if let Some(choice) = menu::show(self.hwnd.get(), at, self.strings.get()) {
                    self.emit(TrayEvent::Menu(choice));
                }
            }
            WM_MOUSEMOVE if !self.hover.get().is_over() => self.start_hovering(),
            _ => {}
        }
    }

    fn sync_raw_mouse(&self) -> bool {
        let wanted =
            !self.removed.get() && (self.hover.get().is_over() || self.overlay.get().is_some());
        if wanted == self.raw_mouse_registered.get() {
            return wanted;
        }
        let device = if wanted {
            RAWINPUTDEVICE {
                usUsagePage: 1, // Generic desktop controls.
                usUsage: 2,     // Mouse.
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: self.hwnd.get(),
            }
        } else {
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2,
                dwFlags: RIDEV_REMOVE,
                hwndTarget: HWND::default(),
            }
        };
        let ok = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
            .is_ok();
        if ok {
            self.raw_mouse_registered.set(wanted);
        }
        self.raw_mouse_registered.get()
    }

    fn set_overlay(&self, overlay: Option<NativeWindow>) {
        self.overlay.set(overlay);
        self.sync_raw_mouse();
    }

    /// The shell does not forward the wheel. While the pointer is over the
    /// icon we listen to raw mouse input instead; it also tells us when the
    /// pointer leaves, so nothing keeps running afterwards.
    fn start_hovering(&self) {
        let Some((pointer, _)) = self.pointer_on_icon() else {
            return;
        };
        self.hover.set(Hover::Arriving(pointer));
        if self.sync_raw_mouse() {
            self.start_dwell();
        } else {
            self.hover.take();
        }
    }

    fn start_dwell(&self) {
        self.dwell_began.set(Instant::now());
        unsafe {
            let dwell = DWELL.as_millis() as u32;
            SetTimer(Some(self.hwnd.get()), DWELL_TIMER, dwell, None);
        }
    }

    fn stop_dwell(&self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd.get()), DWELL_TIMER);
        }
    }

    fn on_dwell(&self) {
        // Timers repeat unless told otherwise.
        self.stop_dwell();
        let took = self.dwell_began.get().elapsed();
        // The order matters: the shell call in here can re-enter the window
        // procedure, where a click ends the hover. The state read after it is
        // the one that counts, or the hover would seem to go on.
        let now = self.pointer_on_icon();
        let (hover, verdict) = self.hover.get().after_dwell(took, now);
        if hover.is_over() {
            self.hover.set(hover);
        } else {
            self.stop_hovering();
        }
        match verdict {
            Verdict::Nothing => {}
            Verdict::Wait => self.start_dwell(),
            Verdict::Prepare => self.emit(TrayEvent::Hover),
        }
    }

    /// Asked anew each time, since icons move and other windows cover them.
    fn pointer_on_icon(&self) -> Option<(Point, Rect)> {
        let mut pointer = POINT::default();
        unsafe { GetCursorPos(&mut pointer) }.ok()?;
        let icon = self.icon_rect()?;
        (icon.contains(pointer.x, pointer.y) && taskbar::is_at(pointer))
            .then_some(((pointer.x, pointer.y), icon))
    }

    fn stop_hovering(&self) {
        if self.hover.take().is_over() {
            self.stop_dwell();
            self.sync_raw_mouse();
        }
    }

    fn on_raw_input(&self, input: HRAWINPUT) {
        let hovering = self.hover.get().is_over();
        let overlay = self.overlay.get();
        if !hovering && overlay.is_none() {
            return;
        }
        let Some((flags, wheel)) = raw_mouse(input) else {
            return;
        };
        // Raw input arrives wherever the pointer is, so this has to make sure
        // that the wheel is really meant for the icon.
        if hovering {
            if self.pointer_on_icon().is_none() {
                self.stop_hovering();
            } else if u32::from(flags) & RI_MOUSE_WHEEL != 0 {
                self.emit(TrayEvent::Wheel(f32::from(wheel) / WHEEL_DELTA as f32));
            }
        }
        if let Some(overlay) = overlay {
            let clicked = u32::from(flags)
                & (RI_MOUSE_LEFT_BUTTON_DOWN
                    | RI_MOUSE_RIGHT_BUTTON_DOWN
                    | RI_MOUSE_MIDDLE_BUTTON_DOWN)
                != 0;
            if clicked {
                let mut pointer = POINT::default();
                if unsafe { GetCursorPos(&mut pointer) }.is_ok()
                    && overlay
                        .rect()
                        .is_some_and(|rect| !rect.contains(pointer.x, pointer.y))
                {
                    self.set_overlay(None);
                    self.emit(TrayEvent::OverlayOutsideClick);
                }
            }
        }
    }

    fn set_hotkey(&self, shortcut: Option<Hotkey>) -> HotkeyStatus {
        if self.removed.get() {
            return HotkeyStatus::Inactive;
        }
        if self.hotkey_active.get() && self.hotkey.get() == shortcut && shortcut.is_some() {
            return HotkeyStatus::Active;
        }
        self.unregister_hotkey();
        let Some(hotkey) = shortcut else {
            return HotkeyStatus::Inactive;
        };
        let registered = unsafe {
            RegisterHotKey(
                Some(self.hwnd.get()),
                HOTKEY_ID,
                hotkey.modifiers.to_win32(),
                hotkey.key.vk(),
            )
        };
        if registered.is_ok() {
            self.hotkey.set(Some(hotkey));
            self.hotkey_active.set(true);
            HotkeyStatus::Active
        } else {
            self.hotkey.set(None);
            self.hotkey_active.set(false);
            HotkeyStatus::Unavailable
        }
    }

    fn unregister_hotkey(&self) {
        if self.hotkey_active.take() {
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd.get()), HOTKEY_ID);
            }
        }
        self.hotkey.set(None);
    }

    fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        match message {
            WM_TRAY => {
                // Version 4 layout: event in the low word, position in wparam.
                let event = lparam.0 as u32 & 0xffff;
                let at = POINT {
                    x: i32::from(wparam.0 as i16),
                    y: i32::from((wparam.0 >> 16) as i16),
                };
                self.on_icon_message(event, at);
            }
            WM_SHOW_FLYOUT => {
                self.stop_hovering();
                self.emit(TrayEvent::Show);
            }
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_ID => {
                self.stop_hovering();
                self.emit(TrayEvent::Hotkey);
            }
            // Polite termination requests, e.g. from an installer.
            WM_CLOSE => self.emit(TrayEvent::Menu(MenuChoice::Quit)),
            WM_INPUT => {
                self.on_raw_input(HRAWINPUT(lparam.0 as *mut _));
                return false; // Default handling frees the input buffer.
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                self.emit(TrayEvent::EnvironmentChanged);
                return false;
            }
            WM_TIMER if wparam.0 == RETRY_TIMER => self.sync(),
            WM_TIMER if wparam.0 == DWELL_TIMER => self.on_dwell(),
            WM_DISPLAYCHANGE => {
                self.sync(); // The taskbar may have a different scale now.
                self.emit(TrayEvent::EnvironmentChanged);
                return false;
            }
            _ if message == self.taskbar_created => {
                self.registration.take();
                self.sync();
            }
            _ => return false,
        }
        true
    }
}

/// Gets the icon onto the taskbar, whatever state the shell has it in; returns
/// whether that worked.
///
/// Requests can time out and still have been carried out, so what we remember
/// is only a hint: adding fails if the icon exists, modifying if it does not.
fn place_icon(added: bool, mut notify: impl FnMut(NOTIFY_ICON_MESSAGE) -> bool) -> bool {
    if (added && notify(NIM_MODIFY)) || notify(NIM_ADD) || notify(NIM_MODIFY) {
        return true;
    }
    notify(NIM_DELETE);
    notify(NIM_ADD)
}

fn raw_mouse(input: HRAWINPUT) -> Option<(u16, i16)> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    unsafe {
        let read = GetRawInputData(
            input,
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            header,
        );
        if read == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE.0 {
            return None;
        }
        let buttons = raw.data.mouse.Anonymous.Anonymous;
        Some((buttons.usButtonFlags, buttons.usButtonData as i16))
    }
}

fn copy_tooltip(text: &str, buffer: &mut [u16; TOOLTIP_LEN]) {
    buffer.fill(0);
    let mut length = 0;
    // Whole characters only, so a surrogate pair is never cut in half.
    for character in text.chars() {
        let mut units = [0; 2];
        let units = character.encode_utf16(&mut units);
        if length + units.len() >= TOOLTIP_LEN {
            break;
        }
        buffer[length..length + units.len()].copy_from_slice(units);
        length += units.len();
    }
}

unsafe extern "system" fn window_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayState;
        // Safety: set from the `Rc` in `Tray`, which destroys this window
        // before releasing the state. Only shared references are ever made,
        // as the menu and shell calls can re-enter this procedure.
        if state
            .as_ref()
            .is_some_and(|state| state.handle(message, wparam, lparam))
        {
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shell that has the icon or not, and answers accordingly.
    fn shell(mut exists: bool) -> impl FnMut(NOTIFY_ICON_MESSAGE) -> bool {
        move |action| match action {
            NIM_ADD => !std::mem::replace(&mut exists, true),
            NIM_DELETE => std::mem::replace(&mut exists, false),
            _ => exists,
        }
    }

    #[test]
    fn the_icon_recovers_from_any_mismatch() {
        for believed in [true, false] {
            for actual in [true, false] {
                assert!(place_icon(believed, shell(actual)), "{believed} {actual}");
            }
        }
    }

    #[test]
    fn an_unresponsive_shell_is_reported() {
        assert!(!place_icon(true, |_| false));
        // Stuck: neither adding nor modifying works until it is deleted.
        let mut deleted = false;
        assert!(place_icon(true, |action| match action {
            NIM_DELETE => {
                deleted = true;
                true
            }
            NIM_ADD => deleted,
            _ => false,
        }));
    }

    #[test]
    fn long_tooltips_are_cut_and_terminated() {
        let mut buffer = [0xffff; TOOLTIP_LEN];
        copy_tooltip(&"x".repeat(300), &mut buffer);
        assert_eq!(buffer[TOOLTIP_LEN - 1], 0);
        assert_eq!(buffer[TOOLTIP_LEN - 2], u16::from(b'x'));
    }

    #[test]
    fn a_cut_never_splits_a_surrogate_pair() {
        let mut buffer = [0; TOOLTIP_LEN];
        copy_tooltip(&format!("{}{}", "x".repeat(126), "🔊"), &mut buffer);
        assert_eq!(buffer[126], 0);
        assert_eq!(
            String::from_utf16(&buffer[..126])
                .expect("valid text")
                .len(),
            126
        );
    }
}
