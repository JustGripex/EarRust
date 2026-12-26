//! Lifecycle of the flyout window.
//!
//! One async loop owns the window and the graphics device from creation to
//! release, so there are no overlapping open and close sequences: everyone
//! else merely changes what is `wanted` and wakes the loop. The loop also
//! runs all native window calls, since those re-enter gpui and therefore must
//! happen while the app is not borrowed.

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use async_channel::{Receiver, Sender};
use gpui::{
    App, AppContext, AsyncApp, Bounds, Context, Entity, FutureExt, GraphicalEnvironment,
    Subscription, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, WindowingRequest, point, px, size,
};

use super::click_guard::ClickGuard;
use super::grace::Grace;
use super::layout::Layout;
use super::nap::nap;
use super::position::{Anchor, Rect};
use super::view::{FlyoutEvent, FlyoutView};
use crate::app;
use crate::engine::Mixer;
use crate::motion::{self, Easing, Tween};
use crate::platform::{taskbar, window_fx::NativeWindow};
use crate::theme::Theme;

/// Longest wait for the display before going on without it.
const FRAME_TIMEOUT: Duration = Duration::from_millis(100);

/// Where the flyout anchors itself when opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    Tray,
    Active {
        foreground: Option<NativeWindow>,
        fullscreen: bool,
    },
}

/// One time that the flyout was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Opening {
    number: u32,
    by_shortcut: bool,
    no_activate: bool,
}

impl Opening {
    /// Whether the window of the opening before, which may still be fading
    /// out, will not do for this one.
    fn needs_new_window(self, shown: Self) -> bool {
        // Whether a window can be activated is settled when it is made.
        self.no_activate != shown.no_activate
            // The shortcut hands the focus back while the window fades out, and
            // opens the flyout on another monitor than the tray icon does. That
            // icon can go on with a window of its own: it has kept both.
            || (self.number != shown.number && (self.by_shortcut || shown.by_shortcut))
    }
}

/// Development options that alter how the flyout opens.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlyoutOptions {
    /// Open without taking the focus from what the user is doing, and stay open.
    pub pinned: bool,
    /// Open directly on the settings page.
    pub on_settings: bool,
    /// Report how long opening takes.
    pub timings: bool,
}

pub struct Flyout {
    mixer: Entity<Mixer>,
    options: FlyoutOptions,
    /// Tray icon rectangle, asked for whenever the flyout is placed.
    icon_rect: Box<dyn Fn() -> Option<Rect>>,
    /// Told when shortcut recording starts or stops so the global hotkey pauses.
    on_recording: Box<dyn Fn(bool)>,
    recording_active: bool,
    /// Told when a non-activating fullscreen overlay is visible so clicks
    /// outside it can dismiss it.
    on_overlay: Box<dyn Fn(Option<NativeWindow>)>,

    placement: Placement,
    /// Open without stealing foreground focus so fullscreen games never minimize.
    no_activate: bool,
    /// How often the flyout has been opened.
    openings: u32,
    /// Window to return focus to when dismissed by Escape or the shortcut.
    return_to: Option<NativeWindow>,
    /// Pending focus return executed outside any gpui update.
    restore_focus: Option<NativeWindow>,

    wanted: bool,
    clicks: ClickGuard,
    /// When opening was requested, until the window is visible.
    requested: Option<Instant>,
    openness: Tween,
    anchor: Option<Anchor>,
    theme_changed: bool,
    /// Whether the last frame has left the window where it is going to stay.
    at_rest: bool,
    /// `wanted` changed or the graphics device will be needed soon.
    signals: Sender<()>,
    /// Ends a nap of the loop, see [`Next::Nap`].
    alarm: Sender<()>,
    alarms: Receiver<()>,
    subscriptions: Vec<Subscription>,
}

/// Native state for one display frame.
struct Frame {
    /// `false` while closing.
    wanted: bool,
    rect: Rect,
    opacity: f32,
    theme: Option<Theme>,
    next: Next,
}

/// What to wait for after a frame.
enum Next {
    /// The answer to an earlier request.
    Outstanding,
    /// The display frame this one asked to be told about.
    Display(Receiver<()>),
    /// Nothing moves: this long, or until something changes.
    Nap(Duration),
}

impl Flyout {
    pub fn new(
        mixer: Entity<Mixer>,
        options: FlyoutOptions,
        icon_rect: impl Fn() -> Option<Rect> + 'static,
        on_recording: impl Fn(bool) + 'static,
        on_overlay: impl Fn(Option<NativeWindow>) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let (signals, receiver) = async_channel::unbounded();
        cx.spawn(async move |this, cx| run(this, receiver, cx).await)
            .detach();
        cx.observe_global::<Theme>(|this, _| {
            this.theme_changed = true;
            this.wake_up();
        })
        .detach();
        let (alarm, alarms) = async_channel::bounded(1);
        Self {
            mixer,
            options,
            icon_rect: Box::new(icon_rect),
            on_recording: Box::new(on_recording),
            recording_active: false,
            on_overlay: Box::new(on_overlay),
            placement: Placement::Tray,
            no_activate: false,
            openings: 0,
            return_to: None,
            restore_focus: None,
            wanted: false,
            clicks: ClickGuard::default(),
            requested: None,
            openness: Tween::at(0.0, Instant::now()),
            anchor: None,
            theme_changed: false,
            at_rest: false,
            signals,
            alarm,
            alarms,
            subscriptions: Vec::new(),
        }
    }

    /// The left button went down on the tray icon.
    pub fn press_icon(&mut self) {
        self.clicks.press(self.wanted, Instant::now());
    }

    /// The tray icon was clicked or activated by keyboard.
    pub fn click_icon(&mut self, cx: &mut Context<Self>) {
        if self.clicks.click(self.wanted, Instant::now()) {
            self.open(cx);
        } else {
            self.close(cx);
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.placement = Placement::Tray;
        self.no_activate = false;
        self.return_to = None;
        self.restore_focus = None;
        self.open_at_current_placement(cx);
    }

    /// Toggles the flyout via the global shortcut, opening on the active
    /// window's monitor. Over fullscreen apps it opens without stealing focus
    /// so games never minimize.
    pub fn toggle_hotkey(&mut self, cx: &mut Context<Self>) {
        if self.wanted {
            self.restore_focus = self.return_to.take();
            self.close(cx);
        } else {
            let own_pid = std::process::id();
            let previous = Some(NativeWindow::foreground())
                .filter(|window| window.is_usable() && window.process_id() != Some(own_pid))
                // Closed a moment ago, and the focus has not been returned yet.
                .or_else(|| self.restore_focus.filter(|window| window.is_usable()));
            let fullscreen = taskbar::is_fullscreen_window(previous);
            self.placement = Placement::Active {
                foreground: previous,
                fullscreen,
            };
            self.no_activate = fullscreen;
            self.return_to = (!fullscreen).then_some(previous).flatten();
            self.restore_focus = None;
            self.open_at_current_placement(cx);
        }
    }

    fn open_at_current_placement(&mut self, cx: &mut Context<Self>) {
        if !self.wanted {
            self.wanted = true;
            self.openings = self.openings.wrapping_add(1);
            self.requested = Some(Instant::now());
            self.retarget(cx);
            self.signal();
            app::retry_shortcut(cx);
        }
    }

    fn opening(&self) -> Opening {
        Opening {
            number: self.openings,
            by_shortcut: self.placement != Placement::Tray,
            no_activate: self.no_activate,
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.wanted {
            self.wanted = false;
            self.retarget(cx);
        }
    }

    /// Neither open nor on the way in or out.
    pub fn is_closed(&self) -> bool {
        !self.wanted && !self.openness.is_running(Instant::now())
    }

    /// Gets the graphics device ready because a click is likely to follow.
    pub fn prepare(&self) {
        if !self.wanted {
            self.signal();
        }
    }

    /// Screen layout or taskbar changed: look for the right place again.
    pub fn reposition(&mut self) {
        if self.anchor.is_some() {
            self.anchor = Some(self.find_anchor());
            self.at_rest = false;
            self.wake_up();
        }
    }

    fn report_timing(&mut self) {
        if let Some(requested) = self.requested.take()
            && self.options.timings
        {
            eprintln!(
                "earrust: opened after {} ms",
                requested.elapsed().as_millis()
            );
        }
    }

    fn find_anchor(&self) -> Anchor {
        match self.placement {
            Placement::Tray => taskbar::anchor((self.icon_rect)()),
            Placement::Active {
                foreground,
                fullscreen,
            } => taskbar::active_anchor(foreground, fullscreen, (self.icon_rect)()),
        }
    }

    fn set_recording(&mut self, recording: bool) {
        if self.recording_active != recording {
            self.recording_active = recording;
            (self.on_recording)(recording);
        }
    }

    fn signal(&self) {
        // Only fails once the loop has ended, i.e. at shutdown.
        let _ = self.signals.try_send(());
    }

    /// Ends the nap of the loop. Whatever makes [`Self::is_idle`] false, other
    /// than time going by, has to do this.
    fn wake_up(&self) {
        // Full if it has been woken already.
        let _ = self.alarm.try_send(());
    }

    fn retarget(&mut self, cx: &Context<Self>) {
        let reduce_motion = cx.global::<Theme>().reduce_motion;
        let (target, duration, easing) = if self.wanted {
            (1.0, motion::FLYOUT_OPEN, Easing::Out)
        } else {
            (0.0, motion::FLYOUT_CLOSE, Easing::In)
        };
        let duration = if reduce_motion {
            Duration::ZERO
        } else {
            duration
        };
        self.openness
            .animate_to(target, duration, easing, Instant::now());
        self.at_rest = false;
        self.wake_up();
    }

    fn on_view_event(&mut self, event: &FlyoutEvent, cx: &mut Context<Self>) {
        match event {
            FlyoutEvent::Escape => {
                self.restore_focus = self.return_to.take();
                self.close(cx);
            }
            FlyoutEvent::FocusLost if self.options.pinned || self.no_activate || !self.wanted => {}
            FlyoutEvent::FocusLost => {
                self.return_to = None;
                self.clicks.focus_lost(Instant::now());
                self.close(cx);
            }
            FlyoutEvent::RecordingShortcut(recording) => self.set_recording(*recording),
        }
    }

    /// Whether [`Self::frame`] would find nothing to do.
    fn is_idle(&self, window: &Window, cx: &App) -> bool {
        self.wanted
            && self.at_rest
            && !self.theme_changed
            && (window.root::<FlyoutView>().flatten())
                .is_some_and(|view| view.read(cx).is_idle(Instant::now(), cx))
    }

    /// Advances everything by one frame; `None` when the window can go.
    fn frame(
        &mut self,
        window: WindowHandle<FlyoutView>,
        next_frame: NextFrame,
        cx: &mut Context<Self>,
    ) -> Result<Option<Frame>> {
        let now = Instant::now();
        if !self.wanted && !self.openness.is_running(now) {
            return Ok(None);
        }
        let anchor = self.anchor.context("the flyout has not been placed")?;
        let mut next = Next::Outstanding;
        self.at_rest = self.wanted && !self.openness.is_running(now);
        let may_nap = self.at_rest && next_frame == NextFrame::IfNeeded;
        let this = cx.weak_entity();
        let height = window.update(cx, |view, window, cx| {
            view.set_max_height(anchor.max_height(), cx);
            let height = view.frame(now, cx);
            let pause = view.pause(now, cx).filter(|_| may_nap);
            if let Some(nap) = pause.and_then(nap) {
                next = Next::Nap(nap);
            } else if next_frame != NextFrame::AlreadyAsked {
                let (sender, receiver) = async_channel::bounded(1);
                next = Next::Display(receiver);
                let may_skip = next_frame == NextFrame::IfNeeded;
                call_back(this, may_skip, sender, window);
            }
            height
        })?;
        let theme = *cx.global::<Theme>();
        let openness = self.openness.value(now);
        let rest = anchor.place(Layout::new(&theme).width(), height);
        Ok(Some(Frame {
            wanted: self.wanted,
            rect: anchor.slide(rest, openness),
            // Opaque a little before it stops moving, like the system flyouts.
            opacity: (openness * 1.25).min(1.0),
            theme: std::mem::take(&mut self.theme_changed).then_some(theme),
            next,
        }))
    }
}

/// Whether to be told about the next display frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextFrame {
    /// The answer to an earlier request is still outstanding.
    AlreadyAsked,
    Any,
    /// The next one that has something to do.
    IfNeeded,
}

/// Sends once at the start of a display frame. Displays refresh far more often
/// than anything here moves, and waking the loop costs more than all it does,
/// so frames that nobody needs may be skipped.
fn call_back(this: WeakEntity<Flyout>, may_skip: bool, sender: Sender<()>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let is_idle = may_skip
            && this
                .read_with(cx, |flyout, cx| flyout.is_idle(window, cx))
                .unwrap_or(false);
        if is_idle {
            call_back(this, may_skip, sender, window);
        } else {
            // The receiver is gone if the window closes meanwhile.
            let _ = sender.try_send(());
        }
    });
}

/// Watches over a flyout that was denied the focus. It would never lose it
/// either, and so would stay open for good.
struct FocusGuard {
    wanted: bool,
    retries: u32,
    /// The window the user was in when the retries were used up.
    other: Option<NativeWindow>,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Fine,
    Retry,
    Dismiss,
}

impl FocusGuard {
    const RETRIES: u32 = 10;

    fn new(wanted: bool) -> Self {
        Self {
            wanted,
            retries: Self::RETRIES,
            other: None,
        }
    }

    /// Whether there is nothing left to watch.
    fn is_done(&self) -> bool {
        !self.wanted
    }

    /// Called every frame with the window that has the focus.
    fn check(&mut self, has_focus: bool, foreground: NativeWindow) -> Verdict {
        if has_focus {
            // From here on gpui reports when the focus is lost.
            self.wanted = false;
        }
        if !self.wanted {
            return Verdict::Fine;
        }
        if self.retries > 0 {
            self.retries -= 1;
            return Verdict::Retry;
        }
        match self.other {
            Some(other) if other != foreground => Verdict::Dismiss,
            _ => {
                self.other = Some(foreground);
                Verdict::Fine
            }
        }
    }
}

/// The owning loop; ends together with the [`Flyout`].
async fn run(this: WeakEntity<Flyout>, signals: Receiver<()>, cx: &mut AsyncApp) {
    let timer = cx.background_executor().clone();
    let mut graphics = false;
    let mut grace = Grace::default();
    loop {
        let signal = signals.recv();
        let signal = match grace.left(Instant::now()) {
            Some(left) => signal.with_timeout(left, &timer).await,
            None => Ok(signal.await),
        };
        match signal {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return,
            Err(_) => {
                grace.end();
                // Fails only if a window exists, which this loop rules out.
                graphics = cx
                    .update(|cx| cx.request_windowing(WindowingRequest::Headless))
                    .await
                    .is_err();
                continue;
            }
        }
        if !graphics {
            let request = WindowingRequest::Windowed(GraphicalEnvironment::detect());
            match cx.update(|cx| cx.request_windowing(request)).await {
                Ok(_) => graphics = true,
                Err(error) => {
                    eprintln!("earrust: no usable graphics device: {error:#}");
                    // The next click tries again.
                    let _ = this.update(cx, |this, cx| this.close(cx));
                    continue;
                }
            }
        }
        let mut was_shown = false;
        while this.read_with(cx, |this, _| this.wanted).unwrap_or(false) {
            was_shown = true;
            if let Err(error) = show(&this, cx).await {
                eprintln!("earrust: the flyout failed: {error:#}");
                let _ = this.update(cx, |this, cx| this.close(cx));
            }
        }
        // Wakes from before this point have been served.
        while signals.try_recv().is_ok() {}
        grace.grant(was_shown, Instant::now());
    }
}

/// Opens the window and drives it until it has faded out again.
async fn show(this: &WeakEntity<Flyout>, cx: &mut AsyncApp) -> Result<()> {
    let (window, opening) = this.update(cx, |this, cx| {
        let opening = this.opening();
        let anchor = this.find_anchor();
        this.anchor = Some(anchor);
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        // The first frame corrects the height; this only has to be on the
        // right monitor for the scale to be right.
        let rect = anchor.place(layout.width(), layout.max_height(anchor.max_height()));
        let logical = |physical: i32| px(physical as f32 / anchor.scale);
        let bounds = Bounds::new(
            point(logical(rect.left), logical(rect.top)),
            size(logical(rect.width()), logical(rect.height())),
        );
        let (mixer, on_settings) = (this.mixer.clone(), this.options.on_settings);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::MicaBackdrop,
            inactive_frame_interval: None,
            ..Default::default()
        };
        let window = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                FlyoutView::new(
                    mixer,
                    on_settings,
                    opening.no_activate,
                    anchor.max_height(),
                    window,
                    cx,
                )
            })
        });
        (window, opening)
    })?;
    let window = window.await?;
    let result = drive(this, window, opening, cx).await;
    // Also on errors: never leave a window behind.
    let _ = window.update(cx, |_, window, _| window.remove_window());
    let _ = this.update(cx, |this, _| {
        this.subscriptions.clear();
        this.anchor = None;
        this.set_recording(false);
        (this.on_overlay)(None);
    });
    result
}

/// Returns keyboard focus to the window that was active before the shortcut
/// opened the flyout, if EarRust still owns the foreground.
fn restore_focus(this: &WeakEntity<Flyout>, native: NativeWindow, cx: &mut AsyncApp) -> Result<()> {
    if let Some(previous) = this.update(cx, |this, _| this.restore_focus.take())?
        && previous.is_usable()
        && native.is_foreground()
    {
        previous.activate();
    }
    Ok(())
}

async fn drive(
    this: &WeakEntity<Flyout>,
    window: WindowHandle<FlyoutView>,
    opening: Opening,
    cx: &mut AsyncApp,
) -> Result<()> {
    let native = window
        .update(cx, |_, window, _| NativeWindow::of(window))?
        .context("not a Win32 window")?;
    native.prepare();
    let (theme, pinned) =
        this.read_with(cx, |this, cx| (*cx.global::<Theme>(), this.options.pinned))?;
    let no_activate = opening.no_activate;
    if no_activate && let Err(error) = native.prepare_no_activate() {
        eprintln!("earrust: a click on the flyout may take the focus: {error}");
    }
    let focus = !pinned && !no_activate;
    native.apply_theme(&theme);
    native.set_opacity(0.0);

    this.update(cx, |this, cx| {
        this.theme_changed = false;
        let view = window.entity(cx)?;
        this.subscriptions = vec![
            cx.subscribe(&view, move |this, _, event, cx| {
                // The focus that this window has given back can be reported as
                // lost only after the flyout was opened again.
                let is_late = this.opening().needs_new_window(opening);
                if !(is_late && matches!(event, FlyoutEvent::FocusLost)) {
                    this.on_view_event(event, cx);
                }
            }),
            cx.observe(&view, |this, _, _| this.wake_up()),
            // The window has been closed by someone else.
            cx.observe_release(&view, |this, _, _| this.wake_up()),
        ];
        // Whatever creating the window took is not part of the animation.
        this.openness = Tween::at(0.0, Instant::now());
        this.retarget(cx);
        view.update(cx, |view, cx| view.enter(cx));
        anyhow::Ok(())
    })??;

    let alarms = this.read_with(cx, |this, _| this.alarms.clone())?;
    let mut focus_guard = None;
    let mut overlay_active = false;
    let mut opacity = 0.0;
    let mut next: Option<Receiver<()>> = None;
    loop {
        // Opened again while this window was fading out.
        if this.read_with(cx, |this, _| {
            this.wanted && this.opening().needs_new_window(opening)
        })? {
            break;
        }
        // A flyout without the focus has to look for it all the time.
        let has_settled = focus_guard.as_ref().is_some_and(FocusGuard::is_done);
        let next_frame = match next {
            Some(_) => NextFrame::AlreadyAsked,
            None if has_settled => NextFrame::IfNeeded,
            None => NextFrame::Any,
        };
        let Some(frame) = this.update(cx, |this, cx| this.frame(window, next_frame, cx))?? else {
            break;
        };
        if let Some(theme) = frame.theme {
            native.apply_theme(&theme);
        }
        if native.rect() != Some(frame.rect) {
            native.set_rect(frame.rect);
        }
        if opacity != frame.opacity {
            opacity = frame.opacity;
            native.set_opacity(opacity);
        }
        match &mut focus_guard {
            None => {
                focus_guard = Some(FocusGuard::new(focus));
                if no_activate {
                    native.raise();
                }
                native.show(focus);
                this.update(cx, |this, _| {
                    if no_activate {
                        (this.on_overlay)(Some(native));
                        overlay_active = true;
                    }
                    this.report_timing();
                })?;
            }
            Some(_) if !frame.wanted => {
                if overlay_active {
                    let _ = this.update(cx, |this, _| (this.on_overlay)(None));
                    overlay_active = false;
                }
                restore_focus(this, native, cx)?;
            }
            Some(guard) => match guard.check(native.is_foreground(), NativeWindow::foreground()) {
                Verdict::Fine => {}
                Verdict::Retry => native.activate(),
                Verdict::Dismiss => {
                    this.update(cx, |this, cx| {
                        this.on_view_event(&FlyoutEvent::FocusLost, cx)
                    })?;
                }
            },
        }
        let timer = cx.background_executor().clone();
        match frame.next {
            Next::Outstanding => {}
            Next::Display(receiver) => next = Some(receiver),
            Next::Nap(nap) => {
                let _ = alarms.recv().with_timeout(nap, &timer).await;
                // The window is gone, for instance after Alt+F4.
                if window.update(cx, |_, _, _| ()).is_err() {
                    this.update(cx, |this, cx| this.close(cx))?;
                    break;
                }
                continue;
            }
        }
        let Some(signal) = &next else { break };
        match signal.recv().with_timeout(FRAME_TIMEOUT, &timer).await {
            Ok(Ok(())) => next = None,
            // Nothing is drawn while the window is cloaked, e.g. on another
            // desktop. Go on anyway, so that closing still works.
            Err(_) => {}
            // The window is gone, for instance after Alt+F4.
            Ok(Err(_)) => {
                this.update(cx, |this, cx| this.close(cx))?;
                break;
            }
        }
    }
    // Also restore focus when animations are off and closing exits before
    // running another frame.
    restore_focus(this, native, cx)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::HWND;

    use super::*;

    fn window(id: usize) -> NativeWindow {
        NativeWindow::from(HWND(id as *mut _))
    }

    #[test]
    fn the_shortcut_never_reuses_a_window_that_fades_out() {
        let opening = |number, by_shortcut, no_activate| Opening {
            number,
            by_shortcut,
            no_activate,
        };
        let tray = |number| opening(number, false, false);
        let shortcut = |number| opening(number, true, false);
        let overlay = |number| opening(number, true, true);
        // Nothing was opened again.
        for shown in [tray(1), shortcut(1), overlay(1)] {
            assert!(!shown.needs_new_window(shown), "{shown:?}");
        }
        // The tray icon goes on with its own window, as it always has.
        assert!(!tray(2).needs_new_window(tray(1)));
        for (now, shown) in [
            (shortcut(2), shortcut(1)),
            (shortcut(2), tray(1)),
            (tray(2), shortcut(1)),
            (overlay(2), overlay(1)),
            (overlay(2), shortcut(1)),
            (shortcut(2), overlay(1)),
            (tray(2), overlay(1)),
            // The icon was clicked while the overlay was open.
            (tray(1), overlay(1)),
        ] {
            assert!(now.needs_new_window(shown), "{now:?} after {shown:?}");
        }
    }

    #[test]
    fn a_flyout_with_focus_is_left_alone() {
        let mut guard = FocusGuard::new(true);
        assert_eq!(guard.check(true, window(1)), Verdict::Fine);
        assert_eq!(guard.check(false, window(2)), Verdict::Fine);
        // Development mode does not want the focus in the first place.
        assert_eq!(
            FocusGuard::new(false).check(false, window(2)),
            Verdict::Fine
        );
    }

    #[test]
    fn a_flyout_denied_the_focus_retries_and_then_closes_with_the_next_change() {
        let mut guard = FocusGuard::new(true);
        for _ in 0..FocusGuard::RETRIES {
            assert_eq!(guard.check(false, window(2)), Verdict::Retry);
        }
        assert_eq!(guard.check(false, window(2)), Verdict::Fine);
        assert_eq!(guard.check(false, window(2)), Verdict::Fine);
        assert_eq!(guard.check(false, window(3)), Verdict::Dismiss);
    }
}
