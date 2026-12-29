//! One app in the mixer.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::{
    Avatar, LiveSpot, MuteButton, OnChange, OnClick, Percent, RouteButton, Slider, SliderSize,
    StateDot, on_mute_key,
};
use crate::engine::Target;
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
    /// Where the slider ends.
    pub max: f32,
    pub muted: bool,
    pub playing: bool,
    pub live: Rc<LiveSpot>,
    pub focus: FocusHandle,
    /// What the row's slider controls.
    pub target: Target,
    pub list: Rc<ListScroll>,
    pub on_volume: OnChange,
    pub on_mute: OnClick,
    /// Opens the list of outputs, if the app can be sent to another one.
    pub route: Option<RouteButton>,
    pub strings: &'static Strings,
}

impl AppRow {
    /// Edge length of the icon.
    pub const ICON: f32 = 24.0;
    const INSET: f32 = 10.0;
    const GAP: f32 = 12.0;
    /// Where the name begins.
    pub const TEXT: f32 = Self::INSET + Self::ICON + Self::GAP;

    /// The same in physical pixels.
    pub fn icon_pixels(scale: f32) -> u32 {
        (Self::ICON * scale).round() as u32
    }
}

/// What the pointer does with a row, kept between frames.
#[derive(Clone, Copy, Default)]
struct Pointer {
    hovered: bool,
    /// The right button went down here and is still held.
    menu: bool,
}

impl RenderOnce for AppRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let muted = self.muted;
        let pointer = window.use_keyed_state(self.id.clone(), cx, |_, _| Pointer::default());
        let is_hovered = pointer.read(cx).hovered;
        let route = self.route.map(|button| {
            // Also for those who come by with the Tab key.
            let has_focus = self.focus.is_focused(window) || button.focus.is_focused(window);
            let is_near = is_hovered || (has_focus && window.last_input_was_keyboard());
            button.shown(is_near)
        });
        let on_menu = route.as_ref().map(|button| button.on_menu.clone());
        let route_width = route.as_ref().map(|_| RouteButton::width(&theme));

        let title = div()
            .h(layout.row_title_height())
            .flex()
            .items_center()
            .gap(px(7.0))
            // Always kept free, so that nothing moves when the button appears.
            .when_some(route_width, |element, width| element.pr(width))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(metric.text_body)
                    .line_height(layout.row_title_height())
                    .text_color(color.text)
                    .child(self.name.clone()),
            )
            .child(StateDot::new(self.playing && !muted, self.live.clone()));
        let slider = Slider::new(
            "volume",
            SliderSize::Row,
            self.volume,
            self.focus,
            format!("{} – {}", self.strings.volume, self.name),
            self.target,
            self.on_volume,
        )
        .max(self.max)
        .muted(muted)
        .live(self.live)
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
            .gap(px(Self::GAP))
            .pl(px(Self::INSET))
            .pr(px(6.0))
            .rounded(metric.radius_control)
            .on_hover({
                let pointer = pointer.clone();
                move |hovered, _, cx| {
                    pointer.update(cx, |state, cx| {
                        state.hovered = *hovered;
                        cx.notify();
                    });
                }
            })
            .on_key_down(on_mute_key(self.on_mute.clone()))
            .when_some(on_menu, |element, on_menu| {
                // Not `on_aux_click`: with that gpui takes every press for the
                // beginning of a click, also one of the left button, and ends
                // the hover until the release. The row would fade while its
                // slider is dragged.
                let set = move |menu: bool| {
                    let pointer = pointer.clone();
                    move |cx: &mut App| {
                        pointer.update(cx, |state, _| std::mem::replace(&mut state.menu, menu))
                    }
                };
                let (down, up, up_out) = (set(true), set(false), set(false));
                element
                    .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                        down(cx);
                    })
                    .on_mouse_up(MouseButton::Right, move |_, window, cx| {
                        if up(cx) {
                            on_menu(window, cx);
                        }
                    })
                    .on_mouse_up_out(MouseButton::Right, move |_, _, cx| {
                        up_out(cx);
                    })
            })
            .child(self.avatar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(title)
                    .child(slider)
                    .children(route),
            )
            .child(Percent {
                volume: self.volume,
                max: self.max,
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
