//! The list of apps under the device cards.

use std::time::Instant;

use earrust_core::{AppInfo, SessionState};
use gpui::{
    AnyElement, Context, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::super::device_name;
use super::super::layout::Layout;
use super::super::rows::{Group, Item, Row};
use super::{FlyoutView, scroll_indicator, scrollbar};
use crate::components::{AppRow, Avatar, GroupHeader, Notice, Typography, glyph};
use crate::engine::Target;
use crate::icons::{Icons, Identity};
use crate::theme::Theme;

impl FlyoutView {
    pub(super) fn section(&self, theme: &Theme) -> impl IntoElement + use<> {
        let count = self.rows.app_count();
        div()
            .flex_none()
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

    fn app_row(
        &self,
        device: &str,
        app: &AppInfo,
        focus: FocusHandle,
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
            avatar,
            volume: app.volume,
            muted: app.muted,
            playing: app.state == SessionState::Active,
            level: self.meters.app(device, &app.key),
            focus,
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
        let outputs = self
            .mixer
            .read(cx)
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
            muted: group.muted,
            focus,
            target: target.clone(),
            list: self.list_scroll.clone(),
            on_volume: self.change_volume(target.clone()),
            on_mute: self.toggle_mute(target),
            strings: self.strings,
        }
    }

    fn row(
        &self,
        index: usize,
        row: &Row<FocusHandle>,
        now: Instant,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let layout = Layout::new(theme);
        let presence = row.presence(now);
        let (opacity, shift) = self.entrance(index + 1, now, theme);
        let focus = row.data.clone();
        let (height, content) = match &row.item {
            Item::Group(group) => (
                layout.group_height(),
                self.group_header(group, focus, cx).into_any_element(),
            ),
            Item::App { device, app } => (
                layout.app_row_height(),
                self.app_row(device, app, focus, window, cx)
                    .into_any_element(),
            ),
        };
        div()
            .flex_none()
            .h(height * presence)
            .when(presence < 1.0, |element| element.overflow_hidden())
            .opacity(opacity * presence)
            .child(div().relative().top(shift).child(content))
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
                    .on_scroll(move |event, _, _| {
                        if handle.max_offset().y > px(0.0) {
                            gesture.scrolled(Instant::now(), event.position);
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
                    self.list_height(now, &layout) + Layout::LIST_END,
                )
                .map(|bar| scroll_indicator(bar, &theme)),
            )
            .into_any_element()
    }
}
