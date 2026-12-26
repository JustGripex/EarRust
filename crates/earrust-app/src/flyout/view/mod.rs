//! What the flyout shows: the mixer, and the settings as a second page. Owns
//! the presentation state only: animations, meters, scroll positions and
//! focus. Audio state lives in [`Mixer`].

mod apps;
mod devices;
mod languages;
mod meter_clock;
mod pane;
mod routes;
mod settings;

use std::rc::Rc;
use std::time::{Duration, Instant};

use earrust_core::Flow;
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseDownEvent, ParentElement, Pixels, Render, ScrollHandle, SharedString, Styled,
    Subscription, Task, Window, div, px,
};

use self::apps::RowData;
use self::devices::DevicePanel;
use self::languages::Languages;
use self::meter_clock::MeterClock;
use self::pane::{Panes, place, redraw};
use self::routes::Follow;
use self::settings::ActionGuard;
use super::layout::Layout;
use super::moves::{FocusRelay, Sent};
use super::pointer_guard::{Pointer, PointerGuard, ScreenPoint};
use super::rows::{Rows, arrange};
use super::scroll::indicator;
use crate::app::{self, HotkeyState};
use crate::components::{
    Footer, LiveSpot, Notice, OnChange, OnClick, SettingsScroll, Typography, UpdateFace, glyph,
    pill_text,
};
use crate::engine::{MeterBank, Mixer, Status, Target, Visualizer};
use crate::hotkey::{Hotkey, Refusal};
use crate::motion::{self, Easing, Tween};
use crate::preferences::{ActiveLanguage, Preferences, PreferencesHandle};
use crate::strings::Strings;
use crate::theme::Theme;
use crate::updates::{Updates, UpdatesHandle};
use crate::wheel::ListScroll;

/// How far the pages slide while turning. In logical pixels.
const PAGE_SHIFT: f32 = 36.0;

/// With nothing to measure either, looking after things now and then is enough.
const LONG_PAUSE: Duration = Duration::from_secs(1);

/// The user is done with the flyout, or started/stopped recording a shortcut.
pub enum FlyoutEvent {
    Escape,
    FocusLost,
    RecordingShortcut(bool),
}

pub struct FlyoutView {
    mixer: Entity<Mixer>,
    preferences: Entity<Preferences>,
    strings: &'static Strings,
    updates: Entity<Updates>,
    /// The text that points to a new version, while there is one.
    pill: Option<SharedString>,
    update_guard: ActionGuard,
    /// 0 shows the mixer, 1 the settings.
    page: Tween,

    output: DevicePanel,
    input: DevicePanel,
    guard: PointerGuard,
    /// Where the mouse button went down last.
    last_press: Option<ScreenPoint>,
    rows: Rows<RowData>,
    /// The app whose list is unfolding.
    follow: Option<Follow>,
    /// The app that was sent to another output last, until it has moved.
    sent: Option<Sent>,
    relay: FocusRelay,
    /// Folds the message about a failure away.
    note_timer: Option<Task<()>>,
    panes: Panes,
    /// Whether the window has become visible.
    entered: bool,
    /// Start of the staggered entrance of the rows.
    entrance: Instant,
    /// Presence of the "no apps" message.
    empty: Tween,
    /// When the output changed last, and the height from before, which is
    /// blended into the new one.
    switched: Option<(Instant, f32)>,

    meters: MeterBank,
    input_live: Rc<LiveSpot>,
    visualizer: Visualizer,
    clock: MeterClock,
    was_animating: bool,
    /// Whether something has changed since the last frame.
    disturbed: bool,

    root_focus: FocusHandle,
    settings_focus: FocusHandle,
    back_focus: FocusHandle,
    shortcut_focus: FocusHandle,
    no_activate: bool,
    recording_shortcut: bool,
    /// What was wrong with the keys pressed last while recording.
    shortcut_refusal: Option<Refusal>,
    update_focus: FocusHandle,
    settings_scroll: SettingsScroll,
    languages: Languages,
    scroll: ScrollHandle,
    list_scroll: Rc<ListScroll>,
    max_height: f32,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FlyoutEvent> for FlyoutView {}

impl FlyoutView {
    pub fn new(
        mixer: Entity<Mixer>,
        on_settings: bool,
        no_activate: bool,
        max_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = Instant::now();
        let preferences = cx.global::<PreferencesHandle>().0.clone();
        let updates = cx.global::<UpdatesHandle>().0.clone();
        let strings = ActiveLanguage::get(cx).strings;
        let info = settings::update_info(updates.read(cx));
        let shortcut_focus = tab_stop(cx);
        let subscriptions = vec![
            cx.observe_self(Self::redraw_everything),
            cx.observe(&preferences, |this, _, cx| {
                this.choose_whether_to_listen(cx);
                cx.notify();
            }),
            cx.observe_global::<ActiveLanguage>(|this, cx| {
                this.strings = ActiveLanguage::get(cx).strings;
                this.pill = pill_text(&this.update_info(cx), this.strings);
                cx.notify();
            }),
            cx.observe_global::<HotkeyState>(|_, cx| cx.notify()),
            cx.observe(&updates, |this, _, cx| this.on_updates(cx)),
            cx.observe_in(&mixer, window, |this, _, window, cx| this.sync(window, cx)),
            cx.observe_global::<Theme>(|_, cx| cx.notify()),
            cx.on_blur(&shortcut_focus, window, |this, _, cx| {
                if this.recording_shortcut {
                    this.set_recording_shortcut(false, cx);
                }
            }),
            // A row can go away while it has the focus. Without one no key
            // would get here any more, not even Escape.
            cx.on_focus_lost(window, |this, window, cx| {
                this.root_focus.focus(window, cx);
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.set_recording_shortcut(false, cx);
                    cx.emit(FlyoutEvent::FocusLost);
                }
            }),
        ];
        let visualizer = Visualizer::new(mixer.read(cx).source());
        let mut this = Self {
            mixer,
            preferences,
            strings,
            updates,
            pill: pill_text(&info, strings),
            update_guard: ActionGuard::new(UpdateFace::new(&info, strings).action, now),
            page: Tween::at(if on_settings { 1.0 } else { 0.0 }, now),
            output: DevicePanel::new(now, cx),
            input: DevicePanel::new(now, cx),
            guard: PointerGuard::new(None, now),
            last_press: None,
            rows: Rows::new(),
            follow: None,
            sent: None,
            relay: FocusRelay::default(),
            note_timer: None,
            panes: Panes::new(cx),
            entered: false,
            entrance: now,
            empty: Tween::at(0.0, now),
            switched: None,
            meters: MeterBank::default(),
            input_live: Rc::default(),
            visualizer,
            clock: MeterClock::new(now),
            was_animating: false,
            disturbed: true,
            root_focus: cx.focus_handle(),
            settings_focus: tab_stop(cx),
            back_focus: tab_stop(cx),
            shortcut_focus,
            no_activate,
            recording_shortcut: false,
            shortcut_refusal: None,
            update_focus: tab_stop(cx),
            settings_scroll: SettingsScroll::new(cx),
            languages: Languages::new(now, cx),
            scroll: ScrollHandle::new(),
            list_scroll: Rc::default(),
            max_height,
            _subscriptions: subscriptions,
        };
        // About something that was tried before this window was there.
        this.mixer
            .update(cx, |mixer, _| mixer.take_rejected_route());
        this.sync(window, cx);
        this.choose_whether_to_listen(cx);
        // Opening the capture takes a moment, about as long as opening the
        // window; the bars should be right as soon as they are visible.
        this.visualizer.follow(this.output.device.as_deref(), now);
        // Arrow keys work on the device volume right away.
        let focus = if on_settings {
            &this.back_focus
        } else {
            &this.output.volume_focus
        };
        focus.focus(window, cx);
        this
    }

    /// Starts the entrance; called when the window becomes visible.
    pub fn enter(&mut self, cx: &mut Context<Self>) {
        self.entered = true;
        self.entrance = Instant::now();
        cx.notify();
    }

    pub fn set_max_height(&mut self, max_height: f32, cx: &mut Context<Self>) {
        if self.max_height != max_height {
            self.max_height = max_height;
            cx.notify();
        }
    }

    fn panel(&self, flow: Flow) -> &DevicePanel {
        match flow {
            Flow::Output => &self.output,
            Flow::Input => &self.input,
        }
    }

    fn panel_mut(&mut self, flow: Flow) -> &mut DevicePanel {
        match flow {
            Flow::Output => &mut self.output,
            Flow::Input => &mut self.input,
        }
    }

    /// Adopts the mixer's current state.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let focus = self.app_focus(window, cx);
        let animate = !cx.global::<Theme>().reduce_motion;
        let height = self.mixer_height(now, &Layout::new(cx.global::<Theme>()), cx);
        let mixer = self.mixer.read(cx);
        let output = mixer.default_device(Flow::Output).map(|d| d.id.clone());
        let input = mixer.default_device(Flow::Input).map(|d| d.id.clone());
        let items = arrange(mixer.devices(Flow::Output), output.as_deref());
        for flow in [Flow::Output, Flow::Input] {
            let devices = devices::ids(mixer.devices(flow));
            let panel = match flow {
                Flow::Output => &mut self.output,
                Flow::Input => &mut self.input,
            };
            panel.picker.sync(&devices);
            if devices.is_empty() {
                panel.picker.close(Duration::ZERO, now);
            }
        }

        let is_empty = items.is_empty();
        self.input.adopt(input, now);
        if self.output.adopt(output, now) {
            if (self.rows.iter()).any(|row| row.data.routes.picker.is_open()) {
                // It is gone at once, and a click may be on its way to it.
                self.guard_clicks();
            }
            self.rows.reset(items, now, || RowData::new(now, cx));
            self.empty = Tween::at(if is_empty { 1.0 } else { 0.0 }, now);
            self.scroll.set_offset(gpui::Point::default());
            // Also when the first device appears in a window that is already
            // there, because the engine was still starting.
            if self.entered {
                self.switched = Some((now, height));
                self.entrance = now;
            }
        } else {
            self.rows
                .update(items, animate, now, || RowData::new(now, cx));
        }
        self.sync_routes(now, cx);
        self.follow_moves(focus, now, window, cx);
        let empty = if is_empty { 1.0 } else { 0.0 };
        if self.empty.target() != empty {
            self.empty
                .animate_to(empty, duration(animate, motion::REVEAL), Easing::Out, now);
        }
        cx.notify();
    }

    fn shows_settings(&self) -> bool {
        self.page.target() == 1.0
    }

    /// Captures the spectrum only while the user wants it and can see it.
    fn choose_whether_to_listen(&mut self, cx: &App) {
        let is_wanted = self.preferences.read(cx).settings().spectrum;
        self.visualizer
            .listen(is_wanted && !self.shows_settings(), Instant::now());
    }

    fn set_recording_shortcut(&mut self, recording: bool, cx: &mut Context<Self>) {
        if self.recording_shortcut != recording || (recording && self.shortcut_refusal.is_some()) {
            self.recording_shortcut = recording;
            self.shortcut_refusal = None;
            cx.emit(FlyoutEvent::RecordingShortcut(recording));
            cx.notify();
        }
    }

    fn turn_page(&mut self, settings: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_settings() == settings {
            return;
        }
        self.set_recording_shortcut(false, cx);
        self.close_pickers(cx);
        if settings {
            self.preferences
                .update(cx, |preferences, cx| preferences.refresh_autostart(cx));
            // The page says whether the shortcut works.
            app::retry_shortcut(cx);
            self.settings_scroll
                .handle
                .set_offset(gpui::Point::default());
        }
        let animate = !cx.global::<Theme>().reduce_motion;
        self.page.animate_to(
            if settings { 1.0 } else { 0.0 },
            duration(animate, motion::PAGE),
            Easing::Out,
            Instant::now(),
        );
        self.choose_whether_to_listen(cx);
        // Keyboard users continue where the other page picks them up.
        let focus = if settings {
            &self.back_focus
        } else {
            &self.settings_focus
        };
        focus.focus(window, cx);
        cx.notify();
    }

    /// Advances meters and animations by one display frame and returns the
    /// height the window should have now.
    pub fn frame(&mut self, now: Instant, cx: &mut Context<Self>) -> f32 {
        let mut unfolding = self.follow_routes(now, cx);
        for row in self.rows.iter_mut() {
            unfolding |= row.data.routes.settle(now);
        }
        let animating = self.rows.settle(now)
            | unfolding
            | self.follow_languages(now, cx)
            | self.output.settle(now)
            | self.input.settle(now)
            | self.empty.is_running(now)
            | self.page.is_running(now)
            | self.is_entering(now);

        self.disturbed = false;
        if let Some(elapsed) = self.meters_due(now, cx) {
            let moved = self.step_meters(elapsed, now, cx);
            self.clock.stepped(moved, now);
        }
        // One frame more than needed, so that the final state is drawn too.
        if animating || self.was_animating {
            cx.notify();
        }
        self.was_animating = animating;
        self.height(now, &Layout::new(cx.global::<Theme>()), cx)
    }

    /// Whether [`Self::frame`] would find nothing to do.
    pub fn is_idle(&self, now: Instant, cx: &App) -> bool {
        !self.disturbed && !self.was_animating && self.meters_due(now, cx).is_none()
    }

    /// How long the next [`Self::frame`] can wait, unless the view is notified.
    /// `None` while something moves.
    pub fn pause(&self, now: Instant, cx: &App) -> Option<Duration> {
        let reduce_motion = cx.global::<Theme>().reduce_motion;
        if self.disturbed || self.was_animating {
            None
        } else if self.shows_settings() {
            Some(LONG_PAUSE)
        } else {
            Some(self.clock.until_step(reduce_motion, now))
        }
    }

    fn meters_due(&self, now: Instant, cx: &App) -> Option<Duration> {
        // Nothing to measure for while the settings cover the meters.
        if self.shows_settings() {
            return None;
        }
        self.clock.due(cx.global::<Theme>().reduce_motion, now)
    }

    /// Redraws what shows a level that has changed, and only that. Returns
    /// whether there was any.
    fn step_meters(&mut self, elapsed: Duration, now: Instant, cx: &mut Context<Self>) -> bool {
        self.mixer.update(cx, |mixer, _| mixer.poll_peaks());
        let peaks = self.mixer.read(cx).peaks();
        let output = self.output.device.as_deref();
        let peak = peaks
            .iter()
            .find(|peak| Some(peak.device_id.as_str()) == output)
            .map_or((0.0, 0.0), |peak| (peak.left, peak.right));
        // They are information rather than decoration, so without animations
        // they go on, but jump.
        let elapsed = if cx.global::<Theme>().reduce_motion {
            Duration::MAX
        } else {
            elapsed
        };
        // Both have to advance, whatever the other one does.
        let metered = self.meters.step(peaks, elapsed);
        let danced = self.visualizer.step(output, peak, elapsed, now);
        if danced {
            redraw(&self.panes.spectrum, cx);
        }
        let pulses = self.pulses(cx);
        self.clock.set_pulsing(pulses);
        if metered || pulses {
            redraw(&self.panes.live, cx);
        }
        metered || danced
    }

    /// Whatever concerns the view as a whole may concern any part of it.
    fn redraw_everything(&mut self, cx: &mut Context<Self>) {
        self.disturbed = true;
        for pane in self.panes.iter() {
            redraw(pane, cx);
        }
        for row in self.rows.iter() {
            redraw(&row.data.pane, cx);
            redraw(&row.data.routes.pane, cx);
        }
    }

    fn is_entering(&self, now: Instant) -> bool {
        let longest = motion::REVEAL + motion::STAGGER * self.rows.iter().count() as u32;
        now.saturating_duration_since(self.entrance) < longest
    }

    fn has_device(&self, flow: Flow, cx: &App) -> bool {
        self.mixer.read(cx).default_device(flow).is_some()
    }

    /// Height of the app list if nothing had to scroll.
    fn list_height(&self, now: Instant, layout: &Layout, cx: &App) -> Pixels {
        let (apps, groups) = self.rows.extent(now);
        let routes: Pixels = (self.rows.iter())
            .map(|row| self.routes_height(row, now, layout, cx) * row.presence(now))
            .sum();
        (layout.app_row_height() * apps + layout.group_height() * groups + routes)
            .max(layout.empty_height() * self.empty.value(now))
    }

    /// Height of the window, on the way from one page to the other if need be.
    fn height(&self, now: Instant, layout: &Layout, cx: &App) -> f32 {
        let mixer = self.mixer_height(now, layout, cx);
        let settings = f32::from(self.settings_height(now, *layout));
        mixer + (settings - mixer) * self.page.value(now)
    }

    fn mixer_height(&self, now: Instant, layout: &Layout, cx: &App) -> f32 {
        let has_input = self.has_device(Flow::Input, cx);
        let content = if self.has_device(Flow::Output, cx) {
            layout.chrome_height(has_input)
                + self.picker_height(Flow::Output, now, layout, cx)
                + self.picker_height(Flow::Input, now, layout, cx)
                + self.list_height(now, layout, cx)
        } else {
            layout.message_height(has_input) + self.picker_height(Flow::Input, now, layout, cx)
        };
        let height = f32::from(content).min(layout.max_height(self.max_height));
        match self.switched {
            Some((start, before)) if !cx.global::<Theme>().reduce_motion => {
                let progress = motion::progress(start, now, motion::SWITCH, Easing::Out);
                before + (height - before) * progress
            }
            _ => height,
        }
    }

    /// Opacity and displacement of the `index`th row that comes in.
    fn entrance(&self, index: usize, now: Instant, theme: &Theme) -> (f32, Pixels) {
        if theme.reduce_motion {
            return (1.0, px(0.0));
        }
        let delay = motion::STAGGER * index.min(12) as u32;
        let progress = motion::progress(self.entrance + delay, now, motion::REVEAL, Easing::Out);
        (progress, px(10.0 * (1.0 - progress)))
    }

    fn on_capture_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.recording_shortcut {
            return;
        }
        cx.stop_propagation();
        if event.is_held {
            return;
        }
        let keystroke = &event.keystroke;
        let has_command_mod =
            keystroke.modifiers.control || keystroke.modifiers.alt || keystroke.modifiers.platform;
        match keystroke.key.as_str() {
            "escape" => {
                self.set_recording_shortcut(false, cx);
                self.shortcut_focus.focus(window, cx);
            }
            "tab" if !has_command_mod => {
                self.set_recording_shortcut(false, cx);
                if keystroke.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                self.reveal_focused(window, cx);
            }
            "backspace" | "delete" if !keystroke.modifiers.modified() => {
                self.preferences
                    .update(cx, |preferences, cx| preferences.set_shortcut(None, cx));
                self.set_recording_shortcut(false, cx);
                self.shortcut_focus.focus(window, cx);
            }
            _ => match Hotkey::from_keystroke(keystroke) {
                Ok(hotkey) => {
                    self.preferences.update(cx, |preferences, cx| {
                        preferences.set_shortcut(Some(hotkey), cx);
                    });
                    self.set_recording_shortcut(false, cx);
                    self.shortcut_focus.focus(window, cx);
                }
                Err(refusal) => self.shortcut_refusal = Some(refusal),
            },
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                if let Some(opener) = self.open_list().cloned() {
                    self.close_pickers(cx);
                    opener.focus(window, cx);
                } else if self.shows_settings() {
                    self.turn_page(false, window, cx);
                } else {
                    cx.emit(FlyoutEvent::Escape);
                }
            }
            "tab" => {
                if event.keystroke.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                self.reveal_focused(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Sees every click before anything else does.
    fn on_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = devices::on_screen(event.position, window) else {
            return;
        };
        if self.guard.judge(at, Instant::now()) == Pointer::Stray {
            cx.stop_propagation();
        } else {
            self.last_press = Some(at);
            self.stay_here();
            self.relay = FocusRelay::default();
        }
    }

    fn reveal_focused(&self, window: &Window, cx: &App) {
        if self.shows_settings() {
            if let Some(row) = self.settings_scroll.focused(window, cx) {
                self.reveal_setting(row, Instant::now(), cx);
            }
            return;
        }
        if let Some(index) = self.rows.iter().position(|row| {
            let handles = [&row.data.focus, &row.data.routes.button];
            (handles.iter()).any(|handle| handle.contains_focused(window, cx))
        }) {
            self.scroll.scroll_to_item(index);
        }
    }

    fn change_volume(&self, target: Target) -> OnChange {
        let mixer = self.mixer.clone();
        Rc::new(move |change, _, cx| {
            mixer.update(cx, |mixer, cx| mixer.change_volume(&target, change, cx))
        })
    }

    fn toggle_mute(&self, target: Target) -> OnClick {
        let mixer = self.mixer.clone();
        Rc::new(move |_, cx| mixer.update(cx, |mixer, cx| mixer.toggle_mute(&target, cx)))
    }

    fn message(&self, status: Status) -> Notice {
        let strings = self.strings;
        match status {
            Status::Starting => Notice::new(glyph::SPEAKERS, strings.starting),
            Status::Unavailable => {
                Notice::new(glyph::MUTED, strings.unavailable).hint(strings.unavailable_hint)
            }
            Status::Ready => {
                Notice::new(glyph::SPEAKERS, strings.no_devices).hint(strings.no_devices_hint)
            }
        }
    }

    fn mixer_page(&self, now: Instant, window: &Window, cx: &Context<Self>) -> gpui::Div {
        let layout = Layout::new(cx.global::<Theme>());
        let gap = |height: Pixels| div().flex_none().h(height).into_any_element();
        let body = if self.has_device(Flow::Output, cx) {
            vec![
                gap(px(Layout::PADDING)),
                self.output_card(now, window, cx),
                gap(Layout::CARD_GAP),
                self.input_card(now, window, cx),
                place(&self.panes.section, layout.section_height(), window),
                self.app_list(now, window, cx),
            ]
        } else {
            let message = div()
                .flex_1()
                .min_h_0()
                .child(self.message(self.mixer.read(cx).status()));
            let mut body = vec![message.into_any_element()];
            if self.has_device(Flow::Input, cx) {
                body.extend([self.input_card(now, window, cx), gap(px(Layout::PADDING))]);
            }
            body
        };
        // Never taken over from the last frame: any other part may have moved.
        let live = div().absolute().inset_0().child(self.panes.live.clone());
        (div().flex().flex_col().children(body))
            .child(place(&self.panes.footer, layout.footer_height(), window))
            .child(live)
    }

    fn footer(&self, cx: &Context<Self>) -> Footer {
        let view = cx.weak_entity();
        Footer {
            version: self.updates.read(cx).current().clone(),
            update: self.update_pill(cx),
            settings_focus: self.settings_focus.clone(),
            on_settings: Rc::new(move |window, cx| {
                // The view only goes away together with this button.
                let _ = view.update(cx, |view, cx| view.turn_page(true, window, cx));
            }),
            strings: self.strings,
        }
    }
}

fn duration(animate: bool, duration: Duration) -> Duration {
    if animate { duration } else { Duration::ZERO }
}

/// A focus handle that can be reached with the Tab key.
fn tab_stop(cx: &App) -> FocusHandle {
    cx.focus_handle().tab_index(0).tab_stop(true)
}

/// Position and length of a scroll indicator, if the content overflows.
fn scrollbar(scroll: &ScrollHandle, content: Pixels) -> Option<(Pixels, Pixels)> {
    indicator(scroll.bounds().size.height, content, -scroll.offset().y)
}

fn scroll_indicator((top, height): (Pixels, Pixels), theme: &Theme) -> impl IntoElement + use<> {
    div()
        .absolute()
        .right(px(3.0))
        .top(top)
        .h(height)
        .w(px(3.0))
        .rounded_full()
        .bg(theme.color.scrollbar)
}

impl Render for FlyoutView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let turned = self.page.value(now);

        // While turning, both pages keep their own height; the window clips
        // them. One is gone before the other appears, so text never overlaps.
        let mixer = (turned < 1.0).then(|| {
            let page = self.mixer_page(now, window, cx).absolute().top_0().w_full();
            if turned == 0.0 {
                return page.h_full();
            }
            page.h(px(self.mixer_height(now, &layout, cx)))
                .left(px(-PAGE_SHIFT * turned))
                .opacity((1.0 - turned * 2.0).max(0.0))
        });
        let settings = (turned > 0.0).then(|| {
            div()
                .absolute()
                .top_0()
                .w_full()
                .h(self.settings_height(now, layout))
                .left(px(PAGE_SHIFT * (1.0 - turned)))
                .opacity((turned * 2.0 - 1.0).max(0.0))
                .child(self.settings_page(now, cx))
        });
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.root_focus)
            .capture_key_down(cx.listener(Self::on_capture_key))
            .on_key_down(cx.listener(Self::on_key))
            .capture_any_mouse_down(cx.listener(Self::on_press))
            .text_font(ActiveLanguage::get(cx).font)
            .text_size(theme.metric.text_body)
            .text_color(theme.color.text)
            .bg(theme.color.surface)
            .children(mixer)
            .children(settings)
    }
}
