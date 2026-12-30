//! The list of apps under the device cards.

use std::rc::Rc;
use std::time::Instant;

use earrust_core::{AppInfo, SessionState};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, EntityId, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, prelude::FluentBuilder, px,
};

use super::super::device_name;
use super::super::layout::Layout;
use super::super::rows::{Group, Item, Row};
use super::pane::{Pane, Part, place};
use super::routes::Routes;
use super::{FlyoutView, scroll_indicator, scrollbar, tab_stop};
use crate::components::{AppRow, Avatar, GroupHeader, Live, LiveSpot, Notice, Typography, glyph};
use crate::engine::Target;
use crate::icons::{Icons, Identity};
use crate::theme::Theme;
use crate::theme::color::alpha;

/// What a row keeps while its item is updated.
pub(super) struct RowData {
    pub(super) focus: FocusHandle,
    pub(super) pane: Entity<Pane>,
    pub(super) live: Rc<LiveSpot>,
    pub(super) routes: Routes,
}

impl RowData {
    pub(super) fn new(now: Instant, cx: &mut Context<FlyoutView>) -> Self {
        Self {
            focus: tab_stop(cx),
            pane: Pane::new(Part::Row, cx),
            live: Rc::default(),
            routes: Routes::new(now, cx),
        }
    }
}

/// Whether the dot of an app pulses.
fn is_audible(app: &AppInfo) -> bool {
    app.state == SessionState::Active && !app.muted
}

impl FlyoutView {
    pub(super) fn section(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>();
        let count = self.rows.app_count();
        div()
            .flex_none()
            .w_full()
            .h(Layout::new(theme).section_height())
            .px(px(Layout::PADDING + 10.0))
            .pt(px(6.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(theme.metric.text_small)
            .text_color(theme.color.text_muted)
            .child(self.strings.apps)
            .when(count > 0, |element| {
                element.child(
                    div()
                        .px(px(7.0))
                        .rounded_full()
                        .bg(theme.color.chip)
                        .border_1()
                        .border_color(theme.color.chip_border)
                        .text_color(theme.color.text_secondary)
                        .tabular()
                        .child(count.to_string()),
                )
            })
    }

    /// Icon and name of an app. The name is the one its file carries.
    pub(super) fn app_avatar(
        &self,
        app: &AppInfo,
        size: f32,
        window: &Window,
        cx: &Context<Self>,
    ) -> Avatar {
        let identity = if app.is_system_sounds {
            Identity::default()
        } else {
            // Always the size of the rows, so that each icon is loaded once.
            let pixels = AppRow::icon_pixels(window.scale_factor());
            Icons::identity(app.exe_path.as_deref(), &app.pids, pixels, cx)
        };
        Avatar {
            name: if app.is_system_sounds {
                SharedString::from(self.strings.system_sounds)
            } else {
                identity
                    .name
                    .unwrap_or_else(|| SharedString::from(app.display_name.clone()))
            },
            key: SharedString::from(app.key.clone()),
            is_system: app.is_system_sounds,
            image: identity.icon,
            size: px(size),
        }
    }

    pub(super) fn app_name(
        &self,
        app: &AppInfo,
        window: &Window,
        cx: &Context<Self>,
    ) -> SharedString {
        self.app_avatar(app, AppRow::ICON, window, cx).name
    }

    fn app_row(
        &self,
        row: &Row<RowData>,
        device: &str,
        app: &AppInfo,
        window: &Window,
        cx: &Context<Self>,
    ) -> AppRow {
        let target = Target::App {
            device: device.to_owned(),
            app: app.key.clone(),
        };
        let avatar = self.app_avatar(app, AppRow::ICON, window, cx);
        AppRow {
            // The same app has a row on every device it plays on.
            id: ElementId::from(SharedString::from(format!("{device}/{}", app.key))),
            name: avatar.name.clone(),
            route: self.route_button(row, &avatar.name, cx),
            avatar,
            volume: app.volume,
            max: self.mixer.read(cx).max_volume(&target),
            muted: app.muted,
            playing: app.state == SessionState::Active,
            live: row.data.live.clone(),
            focus: row.data.focus.clone(),
            target: target.clone(),
            list: self.list_scroll.clone(),
            on_volume: self.change_volume(target.clone()),
            on_mute: self.toggle_mute(target),
            strings: self.strings,
        }
    }

    fn group_header(&self, group: &Group, focus: FocusHandle, cx: &Context<Self>) -> GroupHeader {
        let target = Target::Device {
            device: group.device.clone(),
        };
        let mixer = self.mixer.read(cx);
        let outputs = mixer
            .devices(earrust_core::Flow::Output)
            .iter()
            .map(|device| device.name.as_str());
        GroupHeader {
            id: ElementId::from(SharedString::from(group.device.clone())),
            glyph: glyph::for_device(group.form_factor),
            name: device_name::unambiguous(&group.name, outputs)
                .to_owned()
                .into(),
            full_name: group.name.clone().into(),
            volume: group.volume,
            max: mixer.max_volume(&target),
            muted: group.muted,
            focus,
            target: target.clone(),
            list: self.list_scroll.clone(),
            on_volume: self.change_volume(target.clone()),
            on_mute: self.toggle_mute(target),
            strings: self.strings,
        }
    }

    /// Whether any dot pulses.
    pub(super) fn pulses(&self, cx: &App) -> bool {
        let playing = (self.rows.iter())
            .any(|row| matches!(&row.item, Item::App { app, .. } if is_audible(app)));
        !cx.global::<Theme>().reduce_motion && (playing || self.is_recording(cx))
    }

    /// Everything that moves with the sound, apart from the spectrum. Has to be
    /// drawn after the rows and the input card, in the same frame.
    pub(super) fn live(&self, now: Instant, cx: &App) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let rows: Vec<Live> = (self.rows.iter().enumerate())
            .filter_map(|(index, row)| {
                let Item::App { device, app } = &row.item else {
                    return None;
                };
                let (opacity, _) = self.entrance(index + 1, now, &theme);
                Some(Live {
                    spot: row.data.live.clone(),
                    level: self.meters.app(device, &app.key),
                    pulses: is_audible(app),
                    opacity: opacity * row.presence(now),
                })
            })
            .collect();
        let input = self.live_input(cx);
        let paint = move |_, (), window: &mut Window, _: &mut App| {
            for live in input.iter().chain(&rows) {
                live.paint(now, &theme, window);
            }
        };
        canvas(|_, _, _| (), paint).size_full().into_any_element()
    }

    /// What is inside the row that owns this pane.
    pub(super) fn row_content(
        &self,
        pane: EntityId,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let row = (self.rows.iter()).find(|row| row.data.pane.entity_id() == pane)?;
        Some(match &row.item {
            Item::Group(group) => {
                let focus = row.data.focus.clone();
                self.group_header(group, focus, cx).into_any_element()
            }
            Item::App { device, app } => self
                .app_row(row, device, app, window, cx)
                .into_any_element(),
        })
    }

    fn row(
        &self,
        index: usize,
        row: &Row<RowData>,
        now: Instant,
        theme: &Theme,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let layout = Layout::new(theme);
        let presence = row.presence(now);
        let (opacity, shift) = self.entrance(index + 1, now, theme);
        let height = layout.item_height(&row.item);
        let content = place(&row.data.pane, height, window);
        let unfolded = self.routes_height(row, now, &layout, cx);
        let routes = (unfolded > px(0.0)).then(|| place(&row.data.routes.pane, unfolded, window));
        // Holds an app and its list together, among the other apps.
        let openness = row.data.routes.picker.openness(now);
        let card = theme.color.card;
        div()
            .flex_none()
            .h((height + unfolded) * presence)
            .when(presence < 1.0, |element| element.overflow_hidden())
            .opacity(opacity * presence)
            .child(
                div()
                    .relative()
                    .top(shift)
                    .when(openness > 0.0, |element| {
                        element
                            .rounded(theme.metric.radius_card)
                            .bg(alpha(card, card.a * openness))
                    })
                    .child(content)
                    .children(routes),
            )
            .into_any_element()
    }

    pub(super) fn app_list(&self, now: Instant, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.row(index, row, now, &theme, window, cx))
            .collect();
        let empty = self.empty.value(now);
        let (handle, gesture) = (self.scroll.clone(), self.list_scroll.clone());
        let view = cx.weak_entity();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("apps")
                    .size_full()
                    .px(px(Layout::PADDING))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // Reached only by what no slider has claimed.
                    .on_scroll(move |event, _, cx| {
                        if handle.max_offset().y > px(0.0) {
                            gesture.scrolled(Instant::now(), event.position);
                            let _ = view.update(cx, |view, _| view.stay_here());
                        }
                    })
                    .flex()
                    .flex_col()
                    .children(rows)
                    .child(div().flex_none().h(Layout::LIST_END)),
            )
            .when(empty > 0.0 && self.rows.is_empty(), |element| {
                let (opacity, _) = self.entrance(1, now, &theme);
                element.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(layout.empty_height())
                        .opacity(empty * opacity)
                        .child(
                            Notice::new(glyph::MUSIC, self.strings.no_apps)
                                .hint(self.strings.no_apps_hint),
                        ),
                )
            })
            .children(
                scrollbar(
                    &self.scroll,
                    self.list_height(now, &layout, cx) + Layout::LIST_END,
                )
                .map(|bar| scroll_indicator(bar, &theme)),
            )
            .into_any_element()
    }
}
