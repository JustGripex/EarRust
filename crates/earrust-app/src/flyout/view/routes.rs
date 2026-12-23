//! The list that unfolds under an app: the outputs its sound can be sent to.
//! Works like the lists of devices on the cards.

use std::rc::Rc;
use std::time::{Duration, Instant};

use earrust_core::{DeviceInfo, Flow};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, EntityId, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Point, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px,
};

use super::super::device_name;
use super::super::layout::Layout;
use super::super::moves::{Focus, Sent, Stop};
use super::super::picker::{Picker, Step, Verdict};
use super::super::pointer_guard::Pointer;
use super::super::rows::{Item, Row};
use super::super::scroll::reveal;
use super::apps::RowData;
use super::devices::{ids, on_screen, resize_duration};
use super::pane::{Pane, Part};
use super::{FlyoutView, scroll_indicator, scrollbar, tab_stop};
use crate::components::{AppRow, OnClick, OnPointer, PickerRow, RouteButton, glyph};
use crate::engine::{AppRef, Route};
use crate::motion::{self, Easing, Tween};
use crate::strings::fill;
use crate::theme::Theme;

/// How long the message about a failure stays: enough to read it twice.
const NOTE_STAYS: Duration = Duration::from_secs(6);

/// What a row keeps about its list of outputs.
pub(super) struct Routes {
    pub(super) picker: Picker,
    pub(super) button: FocusHandle,
    pub(super) pane: Entity<Pane>,
    scroll: ScrollHandle,
    /// Presence of the message that Windows did not move the app.
    note: Tween,
}

impl Routes {
    pub(super) fn new(now: Instant, cx: &mut Context<FlyoutView>) -> Self {
        Self {
            picker: Picker::new(now),
            button: tab_stop(cx),
            pane: Pane::new(Part::Routes, cx),
            scroll: ScrollHandle::new(),
            note: Tween::at(0.0, now),
        }
    }

    /// Returns whether anything is moving.
    pub(super) fn settle(&mut self, now: Instant) -> bool {
        self.picker.settle(now) | self.note.is_running(now)
    }
}

/// Keeps what unfolds under an app in view while it does.
pub(super) struct Follow {
    app: AppRef,
    start: Instant,
    /// How far the list was scrolled before.
    from: Pixels,
}

/// The entries of the list, from top to bottom.
fn route_ids(outputs: &[DeviceInfo]) -> Vec<&str> {
    let mut routes = vec![Route::Default.id()];
    routes.extend(ids(outputs));
    routes
}

impl FlyoutView {
    fn row_of(&self, app: &AppRef) -> Option<&Row<RowData>> {
        (self.rows.iter()).find(|row| !row.is_leaving() && row.item.is_app(app))
    }

    fn routes_mut(&mut self, app: &AppRef) -> Option<&mut Routes> {
        self.rows
            .iter_mut()
            .find(|row| !row.is_leaving() && row.item.is_app(app))
            .map(|row| &mut row.data.routes)
    }

    /// The apps that can be sent somewhere, where they are now.
    fn apps_on_screen(&self) -> Vec<AppRef> {
        let rows = self.rows.iter().filter(|row| !row.is_leaving());
        rows.filter_map(|row| row.item.routable()).collect()
    }

    fn has_open_routes(&self, app: &AppRef) -> bool {
        self.row_of(app)
            .is_some_and(|row| row.data.routes.picker.is_open())
    }

    /// Opens the list of an app, and closes any other one.
    fn show_routes(&mut self, app: &AppRef, window: &mut Window, cx: &mut Context<Self>) {
        self.close_pickers(cx);
        self.guard_clicks();
        let (now, duration) = (Instant::now(), resize_duration(cx));
        let mixer = self.mixer.clone();
        let routes = route_ids(mixer.read(cx).devices(Flow::Output));
        let Some(own) = self.routes_mut(app) else {
            return;
        };
        // The current one is highlighted as soon as it is known.
        own.picker.open(&routes, None, duration, now);
        own.scroll.set_offset(Point::default());
        // From there the keys work the list.
        own.button.clone().focus(window, cx);
        self.follow(app, now);
        mixer.update(cx, |mixer, _| mixer.ask_route(app.clone()));
        cx.notify();
    }

    fn toggle_routes(&mut self, app: &AppRef, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_open_routes(app) {
            self.close_pickers(cx);
        } else {
            self.show_routes(app, window, cx);
        }
    }

    fn on_routes_button(&mut self, app: &AppRef, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_open_routes(app) || !window.last_input_was_keyboard() {
            self.toggle_routes(app, window, cx);
            return;
        }
        let row = self.row_of(app);
        let highlighted = row.and_then(|row| row.data.routes.picker.highlighted());
        // Without a highlight there is nothing to choose yet.
        if let Some(route) = highlighted.map(Route::from_id) {
            self.choose_route(app, route, cx);
        }
    }

    fn on_routes_key(
        &mut self,
        app: &AppRef,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if !self.has_open_routes(app) {
            if key == "down" {
                self.show_routes(app, window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let Some(step) = Step::for_key(key) else {
            return;
        };
        cx.stop_propagation();
        if let Some(routes) = self.routes_mut(app)
            && let Some(index) = routes.picker.step(step)
        {
            routes.scroll.scroll_to_item(index);
        }
        cx.notify();
    }

    fn choose_route(&mut self, app: &AppRef, route: Route, cx: &mut Context<Self>) {
        self.close_pickers(cx);
        let device = match &route {
            Route::Device(id) => Some(id.clone()),
            Route::Default => {
                let default = self.mixer.read(cx).default_device(Flow::Output);
                default.map(|device| device.id.clone())
            }
        };
        let apps = self.apps_on_screen();
        self.sent = device.map(|to| Sent::new(app.clone(), to, &apps, Instant::now()));
        self.mixer
            .update(cx, |mixer, _| mixer.route_app(app.clone(), route));
    }

    fn on_route_click(&mut self, app: &AppRef, route: &str, cx: &mut Context<Self>) {
        let verdict = self
            .routes_mut(app)
            .map(|routes| routes.picker.click(route));
        match verdict {
            Some(Verdict::Choose) => self.choose_route(app, Route::from_id(route), cx),
            Some(Verdict::Close) => self.close_pickers(cx),
            Some(Verdict::Ignore) | None => {}
        }
    }

    /// Adopts what the mixer knows by now. The rows have to be up to date.
    pub(super) fn sync_routes(&mut self, now: Instant, cx: &mut Context<Self>) {
        let duration = resize_duration(cx);
        let rejected = self
            .mixer
            .update(cx, |mixer, _| mixer.take_rejected_route());
        let mixer = self.mixer.read(cx);
        let outputs = route_ids(mixer.devices(Flow::Output));
        for row in self.rows.iter_mut() {
            let is_leaving = row.is_leaving();
            let picker = &mut row.data.routes.picker;
            if !picker.is_open() {
                continue;
            }
            if is_leaving {
                picker.close(duration, now);
                continue;
            }
            picker.sync(&outputs);
            let app = row.item.routable();
            if let Some(route) = app.and_then(|app| mixer.route(&app)) {
                picker.suggest(route.id());
            }
        }
        if let Some(app) = rejected {
            self.sent.take_if(|sent| sent.is_of(&app));
            self.show_note(&app, now, cx);
        }
    }

    /// Which app has the focus, if any.
    pub(super) fn app_focus(&self, window: &Window, cx: &App) -> Focus {
        let Some(focus) = window.focused(cx).filter(|it| *it != self.root_focus) else {
            return Focus::Lost;
        };
        let stops = self.rows.iter().filter_map(|row| {
            let stop = if focus == row.data.focus {
                Stop::Volume
            } else if focus == row.data.routes.button {
                Stop::Route
            } else {
                return None;
            };
            Some(Focus::App(row.item.routable()?, stop))
        });
        stops.into_iter().next().unwrap_or(Focus::Elsewhere)
    }

    /// Goes along with an app that moves to another output. `focus` is from
    /// before the rows were updated.
    pub(super) fn follow_moves(
        &mut self,
        focus: Focus,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let apps = self.apps_on_screen();
        self.sent.take_if(|sent| sent.is_over(now));
        let is_busy = match &focus {
            Focus::Elsewhere => true,
            Focus::App(app, _) => self.sent.as_ref().is_some_and(|sent| !sent.is_of(app)),
            Focus::Lost => false,
        };
        if is_busy {
            self.stay_here();
        }
        let before = match &focus {
            Focus::App(app, _) => Some(app.clone()),
            Focus::Lost | Focus::Elsewhere => None,
        };
        let next = self.relay.next(focus, &apps, self.sent.as_ref(), now);
        if let Some((app, stop)) = next {
            let row = self.row_of(&app).map(|row| match stop {
                Stop::Volume => row.data.focus.clone(),
                Stop::Route => row.data.routes.button.clone(),
            });
            if let Some(handle) = row {
                handle.focus(window, cx);
            }
            // The next key works there, so it had better be in view.
            if before.as_ref() != Some(&app) && window.last_input_was_keyboard() {
                self.bring_into_view(&app, now);
            }
        }
        if let Some(app) = self.sent.as_mut().and_then(|sent| sent.arrival(&apps)) {
            self.bring_into_view(&app, now);
        }
    }

    /// The user is busy with something else than the app that has been sent
    /// away, so the list does not scroll to it any more.
    pub(super) fn stay_here(&mut self) {
        if let Some(sent) = &mut self.sent {
            sent.leave_alone();
        }
    }

    /// Scrolls to an app, unless a list is open. That is what the user is
    /// looking at then.
    fn bring_into_view(&mut self, app: &AppRef, now: Instant) {
        if self.open_list().is_none() {
            self.follow(app, now);
        }
    }

    /// Says under an app that it stays where it is. Without that a list would
    /// have closed and nothing else happened.
    fn show_note(&mut self, app: &AppRef, now: Instant, cx: &mut Context<Self>) {
        let duration = resize_duration(cx);
        let Some(routes) = self.routes_mut(app) else {
            return;
        };
        routes.note.animate_to(1.0, duration, Easing::Out, now);
        self.bring_into_view(app, now);
        self.keep_open_routes(now);
        self.note_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTE_STAYS).await;
            let _ = this.update(cx, |this, cx| {
                if this.fold_notes(cx) {
                    this.keep_open_routes(Instant::now());
                }
            });
        }));
        cx.notify();
    }

    /// A message above the list of an app moves that list, but must neither
    /// push it out of view nor put another entry under a click.
    fn keep_open_routes(&mut self, now: Instant) {
        let rows = self.rows.iter().filter(|row| !row.is_leaving());
        let open = rows
            .filter(|row| row.data.routes.picker.is_open())
            .find_map(|row| row.item.routable());
        if let Some(app) = open {
            self.guard_clicks();
            self.follow(&app, now);
        }
    }

    /// Returns whether there was any.
    pub(super) fn fold_notes(&mut self, cx: &mut Context<Self>) -> bool {
        let (now, duration) = (Instant::now(), resize_duration(cx));
        let mut folds = false;
        for row in self.rows.iter_mut() {
            let note = &mut row.data.routes.note;
            if note.target() == 1.0 {
                note.animate_to(0.0, duration, Easing::Out, now);
                cx.notify();
                folds = true;
            }
        }
        folds
    }

    fn follow(&mut self, app: &AppRef, now: Instant) {
        self.follow = Some(Follow {
            app: app.clone(),
            start: now,
            from: -self.scroll.offset().y,
        });
    }

    /// Scrolls along with what unfolds, so that all of it is in view in the
    /// end. Returns whether there was anything to do.
    pub(super) fn follow_routes(&mut self, now: Instant, cx: &App) -> bool {
        let Some(Follow { app, start, from }) = &self.follow else {
            return false;
        };
        let theme = cx.global::<Theme>();
        let layout = Layout::new(theme);
        // Everything as it is going to be once it has come to rest.
        let (mut content, mut target) = (px(0.0), None);
        for row in self.rows.iter().filter(|row| !row.is_leaving()) {
            let top = content;
            content += layout.item_height(&row.item) + self.final_routes_height(row, &layout, cx);
            if row.item.is_app(app) {
                target = Some(top..content);
            }
        }
        content += Layout::LIST_END;
        let around = layout.chrome_height(self.has_device(Flow::Input, cx)) - Layout::LIST_END;
        let visible = (content + around).min(px(layout.max_height(self.max_height))) - around;
        let progress = if theme.reduce_motion {
            1.0
        } else {
            motion::progress(*start, now, motion::RESIZE, Easing::Out)
        };
        if let Some(target) = target {
            let to = reveal(target, px(0.0), visible, content, *from);
            let scrolled = *from + (to - *from) * progress;
            self.scroll.set_offset(point(px(0.0), -scrolled));
        }
        // Until the rows have their full height the list cannot be scrolled
        // all the way.
        let settled = now.duration_since(*start) >= motion::RESIZE.max(motion::REVEAL);
        if theme.reduce_motion || settled {
            self.follow = None;
        }
        true
    }

    /// Height of the list of a row once it is open; the rest of it scrolls.
    fn full_routes_height(&self, row: &Row<RowData>, layout: &Layout, cx: &App) -> Pixels {
        let count = row.data.routes.picker.order().len();
        let has_input = self.has_device(Flow::Input, cx);
        layout.routes_height(count, has_input, self.max_height)
    }

    /// Height of what is unfolded under a row right now.
    pub(super) fn routes_height(
        &self,
        row: &Row<RowData>,
        now: Instant,
        layout: &Layout,
        cx: &App,
    ) -> Pixels {
        let (openness, note) = (
            row.data.routes.picker.openness(now),
            row.data.routes.note.value(now),
        );
        if openness == 0.0 && note == 0.0 {
            return px(0.0);
        }
        self.full_routes_height(row, layout, cx) * openness + layout.note_height() * note
    }

    /// The same once nothing moves any more.
    fn final_routes_height(&self, row: &Row<RowData>, layout: &Layout, cx: &App) -> Pixels {
        let routes = &row.data.routes;
        let list = if routes.picker.is_open() {
            self.full_routes_height(row, layout, cx)
        } else {
            px(0.0)
        };
        list + layout.note_height() * routes.note.target()
    }

    pub(super) fn route_button(
        &self,
        row: &Row<RowData>,
        name: &str,
        cx: &Context<Self>,
    ) -> Option<RouteButton> {
        let app = row.item.routable()?;
        let routes = &row.data.routes;
        let act = |act: fn(&mut Self, &AppRef, &mut Window, &mut Context<Self>)| {
            let (view, app) = (cx.weak_entity(), app.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |view, cx| act(view, &app, window, cx));
            }) as OnClick
        };
        let (view, of_key) = (cx.weak_entity(), app.clone());
        Some(RouteButton {
            label: SharedString::from(fill(self.strings.app_output, name)),
            open: routes.picker.is_open(),
            shown: false,
            focus: routes.button.clone(),
            on_click: act(Self::on_routes_button),
            on_key: Rc::new(move |event, window, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.on_routes_key(&of_key, event, window, cx);
                });
            }),
            on_menu: act(Self::toggle_routes),
        })
    }

    /// What is unfolded under the row that owns this pane.
    pub(super) fn routes(
        &self,
        pane: EntityId,
        now: Instant,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let row = (self.rows.iter()).find(|row| row.data.routes.pane.entity_id() == pane)?;
        let Item::App { app: info, .. } = &row.item else {
            return None;
        };
        let app = row.item.routable()?;
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let routes = &row.data.routes;
        let (openness, note) = (routes.picker.openness(now), routes.note.value(now));
        let content = div()
            .w_full()
            .when(openness > 0.0, |element| {
                let name = self.app_name(info, window, cx);
                let height = self.full_routes_height(row, &layout, cx);
                let list = self.route_list(&app, routes, &name, cx);
                let all = layout.picker_height(routes.picker.order().len(), 0.0);
                let bar = scrollbar(&routes.scroll, all).map(|bar| scroll_indicator(bar, &theme));
                element.child(
                    div()
                        .h(height * openness)
                        .overflow_hidden()
                        .opacity(openness)
                        .child(div().relative().h(height).child(list).children(bar)),
                )
            })
            .when(note > 0.0, |element| {
                element.child(
                    div()
                        .h(layout.note_height() * note)
                        .overflow_hidden()
                        .opacity(note)
                        .child(self.note(&theme, layout)),
                )
            });
        Some(content.into_any_element())
    }

    fn note(&self, theme: &Theme, layout: Layout) -> impl IntoElement + use<> {
        let text = self.strings.route_rejected;
        div()
            .id("note")
            .role(Role::Alert)
            .aria_label(text)
            .h(layout.subtitle_height())
            // Lines up with the name of the app.
            .pl(px(AppRow::TEXT))
            .pr(px(10.0))
            .truncate()
            .text_size(theme.metric.text_small)
            .line_height(layout.subtitle_height())
            .text_color(theme.color.text_secondary)
            .child(text)
    }

    fn route_list(
        &self,
        app: &AppRef,
        routes: &Routes,
        name: &str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let mixer = self.mixer.read(cx);
        let outputs = mixer.devices(Flow::Output);
        let default = mixer.default_device(Flow::Output);
        let current = mixer.route(app);
        let short = |device: &DeviceInfo| {
            let names = outputs.iter().map(|device| device.name.as_str());
            SharedString::from(device_name::unambiguous(&device.name, names).to_owned())
        };
        let rows: Vec<_> = (routes.picker.order().iter())
            .filter_map(|id| {
                let route = Route::from_id(id);
                let is_current = current == Some(&route);
                let highlighted = routes.picker.highlighted() == Some(id);
                let (glyph, name, full_name, detail) = match &route {
                    Route::Default => {
                        let name = SharedString::from(self.strings.follow_default);
                        let detail = default.map(short).unwrap_or_default();
                        let full = SharedString::from(format!("{name} – {detail}"));
                        (glyph::LINK, name, full, detail)
                    }
                    Route::Device(id) => {
                        let device = outputs.iter().find(|device| device.id == *id)?;
                        (
                            glyph::for_device(device.form_factor),
                            short(device),
                            SharedString::from(device.name.clone()),
                            SharedString::from(device_name::split(&device.name).1.to_owned()),
                        )
                    }
                };
                let row = PickerRow {
                    id: ElementId::from(SharedString::from(id.clone())),
                    glyph,
                    name,
                    full_name,
                    adapter: detail,
                    volume: None,
                    muted: false,
                    is_current,
                    is_for_calls: false,
                    highlighted,
                    unfolded: 0.0,
                    is_unfolded: false,
                    details: None,
                    on_hover: Self::on_route_pointer(app, id, cx, |routes, id, pointer| {
                        routes.picker.hover(id, pointer)
                    }),
                    on_press: Self::on_route_pointer(app, id, cx, |routes, id, pointer| {
                        routes.picker.press(id, pointer);
                        false
                    }),
                    on_click: {
                        let (view, app, id) = (cx.weak_entity(), app.clone(), id.clone());
                        Rc::new(move |_, cx| {
                            let _ = view.update(cx, |view, cx| view.on_route_click(&app, &id, cx));
                        })
                    },
                    on_details: None,
                    strings: self.strings,
                };
                Some(row)
            })
            .collect();
        let handle = routes.scroll.clone();
        div()
            .size_full()
            // The apps around it stay where they are while this is scrolled.
            .on_scroll(move |_, _, cx| {
                if handle.max_offset().y > px(0.0) {
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .id("routes")
                    .role(Role::ListBox)
                    .aria_label(fill(self.strings.app_output, name))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&routes.scroll)
                    .flex()
                    .flex_col()
                    .py(Layout::PICKER_MARGIN)
                    .children(rows),
            )
    }

    /// Lets the list of an app know about the pointer. `act` returns whether
    /// that changes how the list looks.
    fn on_route_pointer(
        app: &AppRef,
        route: &str,
        cx: &Context<Self>,
        act: fn(&mut Routes, &str, Pointer) -> bool,
    ) -> OnPointer {
        let (view, app, route) = (cx.weak_entity(), app.clone(), route.to_owned());
        Rc::new(move |position, window, cx| {
            let Some(at) = on_screen(position, window) else {
                return;
            };
            let _ = view.update(cx, |view, cx| {
                let pointer = view.guard.judge(at, Instant::now());
                if (view.routes_mut(&app)).is_some_and(|routes| act(routes, &route, pointer)) {
                    cx.notify();
                }
            });
        })
    }
}

#[cfg(test)]
mod tests {
    use earrust_core::FormFactor;

    use super::*;

    #[test]
    fn following_the_default_comes_before_all_devices() {
        let output = |id: &str| DeviceInfo {
            id: id.into(),
            name: id.into(),
            volume: 1.0,
            muted: false,
            flow: Flow::Output,
            is_default: false,
            is_default_communications: false,
            form_factor: FormFactor::Speakers,
            apps: Vec::new(),
        };
        let outputs = [output("b"), output("a")];
        let routes: Vec<_> = route_ids(&outputs)
            .into_iter()
            .map(Route::from_id)
            .collect();
        let to = |id: &str| Route::Device(id.into());
        assert_eq!(routes, [Route::Default, to("b"), to("a")]);
    }
}
