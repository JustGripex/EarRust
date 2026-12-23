//! What the flyout shows: the mixer, and the settings as a second page. Owns
//! the presentation state only: animations, meters, scroll positions and
//! focus. Audio state lives in [`Mixer`].

mod apps;
mod devices;
mod settings;

use std::rc::Rc;
use std::time::{Duration, Instant};

use earrust_core::Flow;
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, ScrollHandle, Styled, Subscription, Window, div, px,
};

use self::devices::DevicePanel;
use super::layout::Layout;
use super::rows::{Rows, arrange};
use crate::components::{Footer, Notice, OnChange, OnClick, Typography, glyph};
use crate::engine::{MeterBank, Mixer, Status, Target, Visualizer};
use crate::motion::{self, Easing, Tween};
use crate::preferences::{ActiveStrings, Preferences, PreferencesHandle};
use crate::strings::Strings;
use crate::theme::Theme;
use crate::wheel::ListScroll;

/// Meters do not get smoother above this rate, only more expensive.
const METER_INTERVAL: Duration = Duration::from_millis(15);
/// Without animations they only keep up to date.
const CALM_METER_INTERVAL: Duration = Duration::from_millis(50);

/// How far the pages slide while turning. In logical pixels.
const PAGE_SHIFT: f32 = 36.0;

/// The user is done with the flyout: Escape or a click somewhere else.
pub enum FlyoutEvent {
    Escape,
    FocusLost,
}

pub struct FlyoutView {
    mixer: Entity<Mixer>,
    preferences: Entity<Preferences>,
    strings: &'static Strings,
    /// 0 shows the mixer, 1 the settings.
    page: Tween,

    output: DevicePanel,
    input: DevicePanel,
    rows: Rows<FocusHandle>,
    /// Start of the staggered entrance of the rows.
    entrance: Instant,
    /// Presence of the "no apps" message.
    empty: Tween,
    /// When the output changed last, and the height from before, which is
    /// blended into the new one.
    switched: Option<(Instant, f32)>,

    meters: MeterBank,
    visualizer: Visualizer,
    last_meter: Option<Instant>,
    was_animating: bool,

    root_focus: FocusHandle,
    settings_focus: FocusHandle,
    back_focus: FocusHandle,
    scroll: ScrollHandle,
    list_scroll: Rc<ListScroll>,
    max_height: f32,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FlyoutEvent> for FlyoutView {}

impl FlyoutView {
    pub fn new(
        mixer: Entity<Mixer>,
        max_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = Instant::now();
        let preferences = cx.global::<PreferencesHandle>().0.clone();
        let subscriptions = vec![
            cx.observe(&preferences, |_, _, cx| cx.notify()),
            cx.observe_global::<ActiveStrings>(|this, cx| {
                this.strings = ActiveStrings::get(cx);
                cx.notify();
            }),
            cx.observe(&mixer, |this, _, cx| this.sync(cx)),
            cx.observe_global::<Theme>(|_, cx| cx.notify()),
            cx.observe_window_activation(window, |_, window, cx| {
                if !window.is_window_active() {
                    cx.emit(FlyoutEvent::FocusLost);
                }
            }),
        ];
        let visualizer = Visualizer::new(mixer.read(cx).source());
        let mut this = Self {
            mixer,
            preferences,
            strings: ActiveStrings::get(cx),
            page: Tween::at(0.0, now),
            output: DevicePanel::new(Flow::Output, now, cx),
            input: DevicePanel::new(Flow::Input, now, cx),
            rows: Rows::new(),
            entrance: now,
            empty: Tween::at(0.0, now),
            switched: None,
            meters: MeterBank::default(),
            visualizer,
            last_meter: None,
            was_animating: false,
            root_focus: cx.focus_handle(),
            settings_focus: tab_stop(cx),
            back_focus: tab_stop(cx),
            scroll: ScrollHandle::new(),
            list_scroll: Rc::default(),
            max_height,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        // Arrow keys work on the device volume right away.
        this.output.volume_focus.focus(window, cx);
        this
    }

    /// Starts the entrance; called when the window becomes visible.
    pub fn enter(&mut self, cx: &mut Context<Self>) {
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
    fn sync(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let animate = !cx.global::<Theme>().reduce_motion;
        let height = self.mixer_height(now, &Layout::new(cx.global::<Theme>()), cx);
        let mixer = self.mixer.read(cx);
        let output = mixer.default_device(Flow::Output).map(|d| d.id.clone());
        let input = mixer.default_device(Flow::Input).map(|d| d.id.clone());
        let items = arrange(mixer.devices(Flow::Output), output.as_deref());
        for flow in [Flow::Output, Flow::Input] {
            let devices: Vec<&str> = mixer.devices(flow).iter().map(|d| d.id.as_str()).collect();
            let panel = match flow {
                Flow::Output => &mut self.output,
                Flow::Input => &mut self.input,
            };
            panel.picker.retain(&devices);
            if devices.is_empty() {
                panel.picker.close(Duration::ZERO, now);
            }
        }

        let is_first = self.output.device.is_none();
        let is_empty = items.is_empty();
        self.input.adopt(input, now);
        if self.output.adopt(output, now) {
            self.rows.reset(items, now, || tab_stop(cx));
            self.empty = Tween::at(if is_empty { 1.0 } else { 0.0 }, now);
            self.scroll.set_offset(gpui::Point::default());
            if !is_first {
                self.switched = Some((now, height));
                self.entrance = now;
            }
        } else {
            self.rows.update(items, animate, now, || tab_stop(cx));
        }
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

    fn turn_page(&mut self, settings: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_settings() == settings {
            return;
        }
        if settings {
            self.preferences
                .update(cx, |preferences, cx| preferences.refresh_autostart(cx));
            self.close_pickers(cx);
        }
        let animate = !cx.global::<Theme>().reduce_motion;
        self.page.animate_to(
            if settings { 1.0 } else { 0.0 },
            duration(animate, motion::PAGE),
            Easing::Out,
            Instant::now(),
        );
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
        let animating = self.rows.settle(now)
            | self.output.settle(now)
            | self.input.settle(now)
            | self.empty.is_running(now)
            | self.page.is_running(now)
            | self.is_entering(now);

        let interval = if cx.global::<Theme>().reduce_motion {
            CALM_METER_INTERVAL
        } else {
            METER_INTERVAL
        };
        let elapsed = self
            .last_meter
            .map_or(interval, |last| now.saturating_duration_since(last));
        // Nothing to measure for while the settings cover the meters.
        let moving =
            elapsed >= interval && !self.shows_settings() && self.step_meters(elapsed, now, cx);
        // One frame more than needed, so that the final state is drawn too.
        if animating || moving || self.was_animating {
            cx.notify();
        }
        self.was_animating = animating;
        self.height(now, &Layout::new(cx.global::<Theme>()), cx)
    }

    /// Returns whether anything visible has changed.
    fn step_meters(&mut self, elapsed: Duration, now: Instant, cx: &mut Context<Self>) -> bool {
        self.last_meter = Some(now);
        self.mixer.update(cx, |mixer, _| mixer.poll_peaks());
        let peaks = self.mixer.read(cx).peaks();
        let output = self.output.device.as_deref();
        let peak = peaks
            .iter()
            .find(|peak| Some(peak.device_id.as_str()) == output)
            .map_or((0.0, 0.0), |peak| (peak.left, peak.right));
        // Both have to advance, whatever the other one does.
        self.meters.step(peaks, elapsed) | self.visualizer.step(output, peak, elapsed, now)
    }

    fn is_entering(&self, now: Instant) -> bool {
        let longest = motion::REVEAL + motion::STAGGER * self.rows.iter().count() as u32;
        now.saturating_duration_since(self.entrance) < longest
    }

    fn has_device(&self, flow: Flow, cx: &App) -> bool {
        self.mixer.read(cx).default_device(flow).is_some()
    }

    /// Height of the app list if nothing had to scroll.
    fn list_height(&self, now: Instant, layout: &Layout) -> Pixels {
        let (apps, groups) = self.rows.extent(now);
        (layout.app_row_height() * apps + layout.group_height() * groups)
            .max(layout.empty_height() * self.empty.value(now))
    }

    /// Height of the window, on the way from one page to the other if need be.
    fn height(&self, now: Instant, layout: &Layout, cx: &App) -> f32 {
        let mixer = self.mixer_height(now, layout, cx);
        let settings = f32::from(layout.settings_height()).min(layout.max_height(self.max_height));
        mixer + (settings - mixer) * self.page.value(now)
    }

    fn mixer_height(&self, now: Instant, layout: &Layout, cx: &App) -> f32 {
        let has_input = self.has_device(Flow::Input, cx);
        let content = if self.has_device(Flow::Output, cx) {
            layout.chrome_height(has_input)
                + self.picker_height(Flow::Output, now, layout, cx)
                + self.picker_height(Flow::Input, now, layout, cx)
                + self.list_height(now, layout)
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

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                if let Some(flow) = self.open_picker() {
                    self.close_pickers(cx);
                    self.panel(flow).trigger_focus.focus(window, cx);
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

    fn reveal_focused(&self, window: &Window, cx: &App) {
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| row.data.contains_focused(window, cx))
        {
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
        let theme = *cx.global::<Theme>();
        let gap = |height: Pixels| div().flex_none().h(height).into_any_element();
        let body = if self.has_device(Flow::Output, cx) {
            vec![
                gap(px(Layout::PADDING)),
                self.output_card(now, cx),
                gap(Layout::CARD_GAP),
                self.input_card(now, window, cx),
                self.section(&theme).into_any_element(),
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
        let view = cx.weak_entity();
        div().flex().flex_col().children(body).child(Footer {
            settings_focus: self.settings_focus.clone(),
            on_settings: Rc::new(move |window, cx| {
                // The view only goes away together with this button.
                let _ = view.update(cx, |view, cx| view.turn_page(true, window, cx));
            }),
            strings: self.strings,
        })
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
    let visible = scroll.bounds().size.height;
    if visible <= px(0.0) || content <= visible + px(1.0) {
        return None;
    }
    let track = visible - px(8.0);
    let length = (track * (visible / content)).max(px(24.0));
    let progress = (-scroll.offset().y / (content - visible)).clamp(0.0, 1.0);
    Some((px(4.0) + (track - length) * progress, length))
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
                .h(layout.settings_height())
                .left(px(PAGE_SHIFT * (1.0 - turned)))
                .opacity((turned * 2.0 - 1.0).max(0.0))
                .child(self.settings_page(cx))
        });
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(Self::on_key))
            .text_font()
            .text_size(theme.metric.text_body)
            .text_color(theme.color.text)
            .bg(theme.color.surface)
            .children(mixer)
            .children(settings)
    }
}
