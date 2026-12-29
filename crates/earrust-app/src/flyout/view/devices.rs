//! The two cards for output and input, and the lists of devices they open.

use std::rc::Rc;
use std::time::{Duration, Instant};

use earrust_core::{DeviceInfo, Flow, SessionState};
use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Point, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::super::device_name;
use super::super::layout::Layout;
use super::super::picker::{Picker, Step, Verdict, close_all};
use super::super::pointer_guard::{PointerGuard, ScreenPoint};
use super::pane::{of, place, place_as};
use super::{FlyoutView, duration, scroll_indicator, scrollbar, tab_stop};
use crate::components::{
    DeviceTrigger, InputCard, InputControls, Live, NoInput, Numeral, OnClick, OnCommit, OnPointer,
    OutputCard, OutputControls, PickerDetails, PickerRow, Recorders, SpectrumBars, glyph,
    on_mute_key,
};
use crate::engine::{Target, VolumeSound};
use crate::motion::{self, Easing};
use crate::platform::window_fx::NativeWindow;
use crate::theme::Theme;
use crate::wheel::ListScroll;

/// Presentation state of one of the two cards.
pub(super) struct DevicePanel {
    /// The device on the card and when it took its place.
    pub(super) device: Option<String>,
    arrived: Instant,
    pub(super) picker: Picker,
    pub(super) trigger_focus: FocusHandle,
    pub(super) volume_focus: FocusHandle,
    /// Of the slider among the options of a row.
    details_focus: FocusHandle,
    scroll: ScrollHandle,
    list_scroll: Rc<ListScroll>,
}

impl DevicePanel {
    pub(super) fn new(now: Instant, cx: &App) -> Self {
        Self {
            device: None,
            arrived: now,
            picker: Picker::new(now),
            trigger_focus: tab_stop(cx),
            volume_focus: tab_stop(cx),
            details_focus: tab_stop(cx),
            scroll: ScrollHandle::new(),
            list_scroll: Rc::default(),
        }
    }

    /// Returns whether another device took the place of the previous one.
    pub(super) fn adopt(&mut self, device: Option<String>, now: Instant) -> bool {
        if self.device == device {
            return false;
        }
        if self.device.is_some() {
            self.arrived = now;
        }
        self.device = device;
        true
    }

    /// Returns whether anything is moving.
    pub(super) fn settle(&mut self, now: Instant) -> bool {
        let arriving = now.saturating_duration_since(self.arrived) < motion::SWITCH;
        self.picker.settle(now) | arriving
    }
}

/// Where a position in the window is on the screen.
pub(super) fn on_screen(position: Point<Pixels>, window: &Window) -> Option<ScreenPoint> {
    let rect = NativeWindow::of(window)?.rect()?;
    let physical = |value: Pixels| (f32::from(value) * window.scale_factor()).round() as i32;
    Some((
        rect.left + physical(position.x),
        rect.top + physical(position.y),
    ))
}

impl FlyoutView {
    /// What has opened the list that is open, if there is one.
    pub(super) fn open_list(&self) -> Option<&FocusHandle> {
        let languages = (&self.languages.picker, &self.languages.trigger);
        let cards = [&self.output, &self.input]
            .into_iter()
            .map(|panel| (&panel.picker, &panel.trigger_focus));
        let apps = (self.rows.iter()).map(|row| {
            let routes = &row.data.routes;
            (&routes.picker, &routes.button)
        });
        cards
            .chain(apps)
            .chain([languages])
            .find(|(picker, _)| picker.is_open())
            .map(|(_, focus)| focus)
    }

    /// Everything is about to be somewhere else, so whatever is under the
    /// pointer then must not get a click that was not meant for it.
    pub(super) fn guard_clicks(&mut self) {
        self.guard = PointerGuard::new(self.last_press, Instant::now());
    }

    /// Closes all lists, on both pages.
    pub(super) fn close_pickers(&mut self, cx: &mut Context<Self>) {
        self.fold_notes(cx);
        let duration = resize_duration(cx);
        let single = [
            &mut self.output.picker,
            &mut self.input.picker,
            &mut self.languages.picker,
        ];
        let apps = (self.rows.iter_mut()).map(|row| &mut row.data.routes.picker);
        if close_all(single.into_iter().chain(apps), duration, Instant::now()) {
            self.guard_clicks();
            cx.notify();
        }
    }

    /// Opens a list, and closes any other one.
    fn show_picker(&mut self, flow: Flow, cx: &mut Context<Self>) {
        self.close_pickers(cx);
        self.guard_clicks();
        let duration = resize_duration(cx);
        let mixer = self.mixer.clone();
        let devices = ids(mixer.read(cx).devices(flow));
        let panel = self.panel_mut(flow);
        let current = panel.device.clone();
        panel
            .picker
            .open(&devices, current.as_deref(), duration, Instant::now());
        // The device in use comes first in the list.
        panel.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn on_trigger(&mut self, flow: Flow, event: &ClickEvent, cx: &mut Context<Self>) {
        let picker = &self.panel(flow).picker;
        if event.is_keyboard() {
            let highlighted = picker.highlighted().filter(|_| picker.is_open());
            match highlighted.map(str::to_owned) {
                Some(device) => self.choose(&device, cx),
                None => self.show_picker(flow, cx),
            }
        } else if event.click_count() > 1 {
            // The rest of a double-click must not undo the first half.
        } else if picker.is_open() {
            self.close_pickers(cx);
        } else {
            self.show_picker(flow, cx);
        }
    }

    fn on_trigger_key(&mut self, flow: Flow, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if !self.panel(flow).picker.is_open() {
            if key == "down" {
                self.show_picker(flow, cx);
                cx.stop_propagation();
            }
            return;
        }
        if matches!(key, "right" | "left") {
            self.unfold_highlighted(flow, key == "right", cx);
            cx.stop_propagation();
            return;
        }
        let Some(step) = Step::for_key(key) else {
            return;
        };
        cx.stop_propagation();
        let panel = self.panel_mut(flow);
        if let Some(index) = panel.picker.step(step) {
            panel.scroll.scroll_to_item(index);
        }
        cx.notify();
    }

    /// The same keys on a button among the rows, where a click leaves the focus.
    /// It goes back to the trigger, so that Enter chooses the device again.
    fn on_list_key(
        &mut self,
        flow: Flow,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moves = Step::for_key(&event.keystroke.key).is_some();
        if moves && !event.keystroke.modifiers.modified() && self.panel(flow).picker.is_open() {
            self.panel(flow).trigger_focus.focus(window, cx);
            self.on_trigger_key(flow, event, cx);
        }
    }

    fn unfold_highlighted(&mut self, flow: Flow, show: bool, cx: &mut Context<Self>) {
        if let Some(device) = self.panel(flow).picker.highlighted().map(str::to_owned) {
            self.unfold(flow, &device, show, cx);
        }
    }

    /// Shows or hides the options of a device in the list.
    fn unfold(&mut self, flow: Flow, device: &str, show: bool, cx: &mut Context<Self>) {
        self.guard_clicks();
        let duration = resize_duration(cx);
        self.panel_mut(flow)
            .picker
            .show_details(device, show, duration, Instant::now());
        cx.notify();
    }

    /// Makes a device the default one, which is what the list is for.
    fn choose(&mut self, device: &str, cx: &mut Context<Self>) {
        self.close_pickers(cx);
        self.mixer
            .update(cx, |mixer, cx| mixer.make_default(device, cx));
    }

    fn on_row_click(&mut self, flow: Flow, device: &str, cx: &mut Context<Self>) {
        match self.panel_mut(flow).picker.click(device) {
            Verdict::Choose => self.choose(device, cx),
            Verdict::Close => self.close_pickers(cx),
            Verdict::Ignore => {}
        }
    }

    /// Height the open part of a list takes up right now.
    pub(super) fn picker_height(
        &self,
        flow: Flow,
        now: Instant,
        layout: &Layout,
        cx: &App,
    ) -> Pixels {
        let openness = self.panel(flow).picker.openness(now);
        if openness == 0.0 {
            return px(0.0);
        }
        self.full_picker_height(flow, now, layout, cx) * openness
    }

    /// Height of the list once it is open; the rest of it scrolls.
    fn full_picker_height(&self, flow: Flow, now: Instant, layout: &Layout, cx: &App) -> Pixels {
        let count = self.mixer.read(cx).devices(flow).len();
        let content = layout.picker_height(count, self.panel(flow).picker.details_extent(now));
        let has_input = self.has_device(Flow::Input, cx);
        // At least one app stays in view.
        let taken = layout.chrome_height(has_input) + layout.app_row_height();
        let available = px(layout.max_height(self.max_height)) - taken;
        content.min(available.max(layout.min_picker_height()))
    }

    pub(super) fn trigger(
        &self,
        flow: Flow,
        now: Instant,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let device = self.mixer.read(cx).default_device(flow)?;
        let trailing = match flow {
            Flow::Output => None,
            Flow::Input => self.recorders(device, window, cx),
        };
        let panel = self.panel(flow);
        let strings = self.strings;
        let (id, direction, action) = match flow {
            Flow::Output => ("output", strings.output, strings.choose_output),
            Flow::Input => ("input", strings.input, strings.choose_input),
        };
        let (name, adapter) = device_name::split(&device.name);
        let subtitle = if adapter.is_empty() {
            direction.to_owned()
        } else {
            format!("{direction} · {adapter}")
        };
        let arrival = if cx.global::<Theme>().reduce_motion {
            1.0
        } else {
            motion::progress(panel.arrived, now, motion::SWITCH, Easing::Out)
        };
        let (click, key) = (cx.weak_entity(), cx.weak_entity());
        let trigger = DeviceTrigger {
            id,
            glyph: glyph::for_device(device.form_factor),
            name: SharedString::from(name.to_owned()),
            full_name: SharedString::from(device.name.clone()),
            subtitle: SharedString::from(subtitle),
            action: SharedString::from(action),
            muted: device.muted,
            open: panel.picker.is_open(),
            trailing,
            arrival,
            focus: panel.trigger_focus.clone(),
            on_click: Rc::new(move |event, _, cx| {
                let _ = click.update(cx, |view, cx| view.on_trigger(flow, event, cx));
            }),
            on_key: Rc::new(move |event, _, cx| {
                let _ = key.update(cx, |view, cx| view.on_trigger_key(flow, event, cx));
            }),
        };
        Some(trigger.into_any_element())
    }

    pub(super) fn output_card(
        &self,
        now: Instant,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(device) = self.mixer.read(cx).default_device(Flow::Output) else {
            return div().into_any_element();
        };
        let layout = Layout::new(cx.global::<Theme>());
        let panes = &self.panes;
        let card = OutputCard {
            trigger: self.trigger_pane(Flow::Output, &layout, window),
            picker: self.picker_pane(Flow::Output, now, &layout, window, cx),
            numeral: place_as(&panes.numeral, Numeral::place(), window),
            spectrum: place_as(&panes.spectrum, SpectrumBars::place(), window),
            controls: place(
                of(&panes.controls, Flow::Output),
                Layout::MASTER_CONTROLS,
                window,
            ),
        };
        let on_mute = self.toggle_mute(target(device));
        frame("output-card", Some(on_mute), card, cx)
    }

    pub(super) fn numeral(&self, cx: &App) -> Option<AnyElement> {
        let mixer = self.mixer.read(cx);
        let device = mixer.default_device(Flow::Output)?;
        let numeral = Numeral {
            volume: device.volume,
            max: mixer.max_volume(&target(device)),
            muted: device.muted,
        };
        Some(numeral.into_any_element())
    }

    pub(super) fn spectrum(&self, cx: &App) -> Option<AnyElement> {
        let device = self.mixer.read(cx).default_device(Flow::Output)?;
        Some(SpectrumBars::new(self.visualizer.bars(), device.muted).into_any_element())
    }

    pub(super) fn output_controls(&self, cx: &App) -> Option<AnyElement> {
        let mixer = self.mixer.read(cx);
        let device = mixer.default_device(Flow::Output)?;
        let target = target(device);
        let controls = OutputControls {
            name: SharedString::from(device_name::split(&device.name).0.to_owned()),
            volume: device.volume,
            max: mixer.max_volume(&target),
            muted: device.muted,
            focus: self.output.volume_focus.clone(),
            target: target.clone(),
            on_volume: self.change_volume(target.clone()),
            on_commit: follow_with_sound(),
            on_mute: self.toggle_mute(target),
            strings: self.strings,
        };
        Some(controls.into_any_element())
    }

    pub(super) fn input_card(
        &self,
        now: Instant,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(device) = self.mixer.read(cx).default_device(Flow::Input) else {
            let strings = self.strings;
            return frame("input-card", None, NoInput { strings }, cx);
        };
        let layout = Layout::new(cx.global::<Theme>());
        let controls = of(&self.panes.controls, Flow::Input);
        let card = InputCard {
            trigger: self.trigger_pane(Flow::Input, &layout, window),
            picker: self.picker_pane(Flow::Input, now, &layout, window, cx),
            controls: place(controls, Layout::ROW_CONTROLS, window),
        };
        let on_mute = self.toggle_mute(target(device));
        frame("input-card", Some(on_mute), card, cx)
    }

    pub(super) fn input_controls(&self, cx: &App) -> Option<AnyElement> {
        let device = self.mixer.read(cx).default_device(Flow::Input)?;
        let target = target(device);
        let controls = InputControls {
            name: SharedString::from(device_name::split(&device.name).0.to_owned()),
            volume: device.volume,
            muted: device.muted,
            live: self.input_live.clone(),
            focus: self.input.volume_focus.clone(),
            target: target.clone(),
            on_volume: self.change_volume(target.clone()),
            on_mute: self.toggle_mute(target),
            strings: self.strings,
        };
        Some(controls.into_any_element())
    }

    pub(super) fn is_recording(&self, cx: &App) -> bool {
        (self.mixer.read(cx).default_device(Flow::Input)).is_some_and(is_recording)
    }

    /// What moves in the input card.
    pub(super) fn live_input(&self, cx: &App) -> Option<Live> {
        let device = self.mixer.read(cx).default_device(Flow::Input)?;
        Some(Live {
            spot: self.input_live.clone(),
            level: self.meters.device(&device.id).mono(),
            pulses: is_recording(device),
            opacity: 1.0,
        })
    }

    fn trigger_pane(&self, flow: Flow, layout: &Layout, window: &Window) -> AnyElement {
        let height = layout.device_row_height();
        place(of(&self.panes.triggers, flow), height, window)
    }

    fn picker_pane(
        &self,
        flow: Flow,
        now: Instant,
        layout: &Layout,
        window: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        let height = self.picker_height(flow, now, layout, cx);
        let is_shown = self.panel(flow).picker.openness(now) > 0.0;
        is_shown.then(|| place(of(&self.panes.pickers, flow), height, window))
    }

    /// Who is recording. For information only: an app's own volume cannot be
    /// changed on an input.
    fn recorders(
        &self,
        device: &DeviceInfo,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let apps: Vec<_> = device
            .apps
            .iter()
            .filter(|app| app.state == SessionState::Active)
            .map(|app| self.app_avatar(app, Recorders::ICON, window, cx))
            .collect();
        (!apps.is_empty()).then(|| {
            Recorders {
                apps,
                live: self.input_live.clone(),
                strings: self.strings,
            }
            .into_any_element()
        })
    }

    pub(super) fn picker(
        &self,
        flow: Flow,
        now: Instant,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let panel = self.panel(flow);
        let openness = panel.picker.openness(now);
        if openness == 0.0 {
            return None;
        }
        let height = self.full_picker_height(flow, now, &layout, cx);
        let devices = self.mixer.read(cx).devices(flow);
        let content = layout.picker_height(devices.len(), panel.picker.details_extent(now));
        let rows = (panel.picker.order().iter())
            .filter_map(|id| devices.iter().find(|device| device.id == *id))
            .map(|device| self.picker_row(device, devices, now, cx));
        let (handle, gesture) = (panel.scroll.clone(), panel.list_scroll.clone());
        let list = div()
            .id("devices")
            .role(Role::ListBox)
            .aria_label(match flow {
                Flow::Output => self.strings.choose_output,
                Flow::Input => self.strings.choose_input,
            })
            .on_key_down(cx.listener(move |view, event, window, cx| {
                view.on_list_key(flow, event, window, cx);
            }))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&panel.scroll)
            .on_scroll(move |event, _, _| {
                if handle.max_offset().y > px(0.0) {
                    gesture.scrolled(Instant::now(), event.position);
                }
            })
            .flex()
            .flex_col()
            .py(Layout::PICKER_MARGIN)
            .children(rows);
        Some(
            div()
                .w_full()
                .h(height * openness)
                .overflow_hidden()
                .opacity(openness)
                .child(div().relative().h(height).child(list).children(
                    scrollbar(&panel.scroll, content).map(|bar| scroll_indicator(bar, &theme)),
                ))
                .into_any_element(),
        )
    }

    fn picker_row(
        &self,
        device: &DeviceInfo,
        devices: &[DeviceInfo],
        now: Instant,
        cx: &Context<Self>,
    ) -> PickerRow {
        let flow = device.flow;
        let picker = &self.panel(flow).picker;
        let name = device_name::unambiguous(&device.name, devices.iter().map(|d| d.name.as_str()));
        let unfolded = picker.details(&device.id, now);
        let is_unfolded = picker.has_details(&device.id);
        let pointer = |act: fn(&mut Self, Flow, &str, ScreenPoint, &mut Context<Self>)| {
            let (view, id) = (cx.weak_entity(), device.id.clone());
            Rc::new(move |position, window: &mut Window, cx: &mut App| {
                if let Some(at) = on_screen(position, window) {
                    let _ = view.update(cx, |view, cx| act(view, flow, &id, at, cx));
                }
            }) as OnPointer
        };
        let activate = |act: fn(&mut Self, Flow, &str, &mut Context<Self>)| {
            let (view, id) = (cx.weak_entity(), device.id.clone());
            Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |view, cx| act(view, flow, &id, cx));
            }) as OnClick
        };
        PickerRow {
            id: ElementId::from(SharedString::from(device.id.clone())),
            glyph: glyph::for_device(device.form_factor),
            name: SharedString::from(name.to_owned()),
            full_name: SharedString::from(device.name.clone()),
            adapter: SharedString::from(device_name::split(&device.name).1.to_owned()),
            volume: Some(device.volume),
            muted: device.muted,
            is_current: device.is_default,
            is_for_calls: device.is_default_communications,
            highlighted: picker.highlighted() == Some(&device.id),
            unfolded,
            is_unfolded,
            details: (unfolded > 0.0).then(|| {
                self.picker_details(device, is_unfolded, cx)
                    .into_any_element()
            }),
            on_hover: pointer(|view, flow, id, at, cx| {
                let pointer = view.guard.judge(at, Instant::now());
                if view.panel_mut(flow).picker.hover(id, pointer) {
                    cx.notify();
                }
            }),
            on_press: pointer(|view, flow, id, at, _| {
                let pointer = view.guard.judge(at, Instant::now());
                view.panel_mut(flow).picker.press(id, pointer);
            }),
            on_click: activate(Self::on_row_click),
            on_details: Some(activate(|view, flow, id, cx| {
                let show = !view.panel(flow).picker.has_details(id);
                view.unfold(flow, id, show, cx);
            })),
            strings: self.strings,
        }
    }

    fn picker_details(
        &self,
        device: &DeviceInfo,
        is_unfolded: bool,
        cx: &Context<Self>,
    ) -> PickerDetails {
        let panel = self.panel(device.flow);
        let target = target(device);
        let (mixer, id) = (self.mixer.clone(), device.id.clone());
        PickerDetails {
            name: SharedString::from(device.name.clone()),
            is_input: device.flow == Flow::Input,
            volume: device.volume,
            max: self.mixer.read(cx).max_volume(&target),
            muted: device.muted,
            is_for_calls: device.is_default_communications,
            focus: if is_unfolded {
                panel.details_focus.clone()
            } else {
                // Just folding away; the real one may be in use elsewhere.
                cx.focus_handle()
            },
            target: target.clone(),
            list: panel.list_scroll.clone(),
            on_volume: self.change_volume(target.clone()),
            on_commit: is_heard(device).then(follow_with_sound),
            on_mute: self.toggle_mute(target),
            on_calls: Rc::new(move |_, cx| {
                mixer.update(cx, |mixer, cx| mixer.use_for_calls(&id, cx));
            }),
            strings: self.strings,
        }
    }
}

/// Whether the sound about a new volume comes out of this very device.
fn is_heard(device: &DeviceInfo) -> bool {
    device.flow == Flow::Output && device.is_default
}

fn follow_with_sound() -> OnCommit {
    Rc::new(|adjustment, _, cx| VolumeSound::follow(adjustment, cx))
}

pub(super) fn ids(devices: &[DeviceInfo]) -> Vec<&str> {
    devices.iter().map(|device| device.id.as_str()).collect()
}

fn is_recording(device: &DeviceInfo) -> bool {
    (device.apps.iter()).any(|app| app.state == SessionState::Active)
}

fn target(device: &DeviceInfo) -> Target {
    Target::Device {
        device: device.id.clone(),
    }
}

pub(super) fn resize_duration(cx: &App) -> Duration {
    duration(!cx.global::<Theme>().reduce_motion, motion::RESIZE)
}

/// The card around `content`. The M key works anywhere in it, except where
/// something further inside has its own mute switch.
fn frame(
    id: &'static str,
    on_mute: Option<OnClick>,
    content: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let theme = cx.global::<Theme>();
    div()
        .id(id)
        .flex_none()
        .mx(px(Layout::PADDING))
        .rounded(theme.metric.radius_card)
        .bg(theme.color.card)
        .border(Layout::CARD_BORDER)
        .border_color(theme.color.card_border)
        .overflow_hidden()
        .when_some(on_mute, |element, on_mute| {
            element.on_key_down(on_mute_key(on_mute))
        })
        .child(content)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use earrust_core::FormFactor;

    use super::*;

    #[test]
    fn only_the_default_output_is_heard() {
        let device = |flow, is_default| DeviceInfo {
            id: "a".into(),
            name: "a".into(),
            volume: 0.5,
            muted: false,
            flow,
            is_default,
            is_default_communications: true,
            form_factor: FormFactor::Speakers,
            apps: Vec::new(),
        };
        assert!(is_heard(&device(Flow::Output, true)));
        assert!(!is_heard(&device(Flow::Output, false)));
        assert!(!is_heard(&device(Flow::Input, true)));
    }
}
