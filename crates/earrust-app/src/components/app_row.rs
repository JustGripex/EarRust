//! One app in the mixer.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{
    Avatar, MuteButton, OnChange, OnClick, Percent, Slider, SliderSize, StateDot, on_mute_key,
};
use crate::engine::{Level, Target};
use crate::flyout::Layout;
use crate::motion;
use crate::strings::Strings;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};
use crate::wheel::ListScroll;

#[derive(IntoElement)]
pub struct AppRow {
    pub id: ElementId,
    pub name: SharedString,
    pub avatar: Avatar,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
    pub level: Level,
    pub focus: FocusHandle,
    /// What the row's slider controls.
    pub target: Target,
    pub list: Rc<ListScroll>,
    pub on_volume: OnChange,
    pub on_mute: OnClick,
    pub strings: &'static Strings,
}

impl AppRow {
    /// Edge length of the icon.
    pub const ICON: f32 = 24.0;

    /// The same in physical pixels.
    pub fn icon_pixels(scale: f32) -> u32 {
        (Self::ICON * scale).round() as u32
    }
}

impl RenderOnce for AppRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let muted = self.muted;
        let hovered = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let is_hovered = *hovered.read(cx);

        let title = div()
            .h(layout.row_title_height())
            .flex()
            .items_center()
            .gap(px(7.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(metric.text_body)
                    .line_height(layout.row_title_height())
                    .text_color(color.text)
                    .child(self.name.clone()),
            )
            .child(StateDot::new("state", self.playing && !muted));
        let slider = Slider::new(
            "volume",
            SliderSize::Row,
            self.volume,
            self.focus,
            format!("{} – {}", self.strings.volume, self.name),
            self.target,
            self.on_volume,
        )
        .muted(muted)
        .level(self.level)
        .in_list(self.list);

        let mute_label = if muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let feedback_id = self.id.clone();
        div()
            .id(self.id)
            .h(layout.app_row_height())
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .rounded(metric.radius_control)
            .on_hover(move |value, _, cx| {
                hovered.update(cx, |state, cx| {
                    *state = *value;
                    cx.notify();
                });
            })
            .on_key_down(on_mute_key(self.on_mute.clone()))
            .child(self.avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(title)
                    .child(slider),
            )
            .child(Percent {
                volume: self.volume,
                muted,
            })
            .child(MuteButton::new("mute", muted, mute_label, self.on_mute))
            .with_spring(
                // Not nested in the row's own id, so it needs a unique one too.
                (feedback_id, "feedback"),
                motion::feedback(is_hovered),
                move |element, hover| {
                    element.bg(mix(
                        alpha(color.row_hover, 0.0),
                        color.row_hover,
                        hover.0.clamp(0.0, 1.0),
                    ))
                },
            )
    }
}
