//! One device in a list. Clicking it chooses it at once; in the lists of the
//! cards its volume can be changed without that in the options underneath.

use std::rc::Rc;

use gpui::{
    AnimationExt, AnyElement, App, Div, ElementId, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::button::square;
use super::device_trigger::{NAME_TOOLTIP_DELAY, device_name, device_subtitle};
use super::{
    DeviceChip, IconButton, MuteButton, OnChange, OnClick, OnCommit, Percent, Slider, SliderSize,
    TextButton, Tooltip, Typography, glyph, icon, on_mute_key,
};
use crate::engine::Target;
use crate::flyout::Layout;
use crate::motion;
use crate::strings::Strings;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};
use crate::wheel::ListScroll;

/// Edge length of the button that opens the options.
const OPTIONS_SIZE: Pixels = px(28.0);

/// Handler for the pointer at a position in the window.
pub type OnPointer = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct PickerRow {
    pub id: ElementId,
    /// Symbol for the kind of device.
    pub glyph: &'static str,
    pub name: SharedString,
    pub full_name: SharedString,
    pub adapter: SharedString,
    /// Shown at the end of the row where it matters for the choice.
    pub volume: Option<f32>,
    pub muted: bool,
    /// The device in use.
    pub is_current: bool,
    /// The default device for calls.
    pub is_for_calls: bool,
    pub highlighted: bool,
    /// How far the options are unfolded, 0–1, and whether they are meant to.
    pub unfolded: f32,
    pub is_unfolded: bool,
    pub details: Option<AnyElement>,
    pub on_hover: OnPointer,
    pub on_press: OnPointer,
    pub on_click: OnClick,
    /// Shows or hides the options, if the row has any.
    pub on_details: Option<OnClick>,
    pub strings: &'static Strings,
}

impl RenderOnce for PickerRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let highlighted = self.highlighted;
        let (on_hover, on_press, on_click) = (self.on_hover, self.on_press, self.on_click);

        let choice = div()
            .id("choice")
            .role(Role::ListBoxOption)
            .aria_label(self.full_name.clone())
            .aria_selected(self.is_current)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(5.0))
            .tooltip(Tooltip::text(self.full_name))
            .tooltip_show_delay(NAME_TOOLTIP_DELAY)
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    on_press(event.position, window, cx);
                },
            )
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(DeviceChip {
                glyph: self.glyph,
                lit: self.is_current,
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(device_name(self.name, layout))
                    .child(
                        // The badge goes with the adapter, which can spare the
                        // space. The name needs all there is.
                        div()
                            .flex()
                            .gap(px(6.0))
                            .when(self.is_for_calls, |element| {
                                element.child(badge(self.strings.calls, layout, &theme))
                            })
                            .child(div().flex_1().min_w_0().child(device_subtitle(
                                self.adapter,
                                layout,
                                &theme,
                            ))),
                    ),
            )
            // Not only the color tells which one is in use.
            .when(self.is_current, |element| {
                element.child(icon(glyph::CHECK, metric.text_small, color.text))
            })
            .when_some(self.volume, |element, volume| {
                element.child(
                    div()
                        .flex_none()
                        .w(metric.text_small * 2.8)
                        .text_right()
                        .text_size(metric.text_small)
                        .text_color(color.text_muted)
                        .tabular()
                        .child(if self.muted {
                            icon(glyph::MUTED, metric.text_small, color.text_muted)
                                .ml_auto()
                                .into_any_element()
                        } else {
                            format!("{}%", (volume * 100.0).round()).into_any_element()
                        }),
                )
            });
        let is_plain = self.on_details.is_none();
        // The button would be noise on every row, but its place is kept.
        let options = self.on_details.map(|on_details| {
            div().flex_none().w(square(OPTIONS_SIZE, &theme)).when(
                highlighted || self.is_unfolded,
                |element| {
                    element.child(
                        IconButton::new("options", glyph::ADJUST, self.strings.adjust, on_details)
                            .size(OPTIONS_SIZE)
                            // The arrow keys do the same without leaving the list.
                            .skipped_by_tab(),
                    )
                },
            )
        });
        let highlight_id = (self.id.clone(), "highlight");
        div()
            .id(self.id)
            .flex_none()
            .w_full()
            .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                on_hover(event.position, window, cx);
            })
            .child(highlight(
                div()
                    .h(layout.device_row_height())
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .pr(px(if is_plain { 10.0 } else { 3.0 }))
                    .child(choice)
                    .children(options),
                highlight_id,
                highlighted,
                &theme,
            ))
            .when_some(self.details, |element, details| {
                element.child(
                    div()
                        .h(layout.picker_details_height() * self.unfolded)
                        .overflow_hidden()
                        .opacity(self.unfolded)
                        .child(details),
                )
            })
    }
}

/// Shows which entry of a list the pointer or the keys are on.
pub(super) fn highlight(
    row: Div,
    id: (ElementId, &'static str),
    highlighted: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let (color, high_contrast) = (theme.color, theme.high_contrast);
    row.rounded(theme.metric.radius_control)
        .border_1()
        .border_color(if highlighted && high_contrast {
            color.focus_ring
        } else {
            alpha(color.focus_ring, 0.0)
        })
        .with_spring(
            id,
            motion::feedback(highlighted),
            move |element, highlight| {
                element.bg(if high_contrast {
                    color.row_hover
                } else {
                    mix(
                        alpha(color.selection, 0.0),
                        color.selection,
                        highlight.0.clamp(0.0, 1.0),
                    )
                })
            },
        )
}

fn badge(text: &'static str, layout: Layout, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .h(layout.subtitle_height())
        .line_height(layout.subtitle_height() - px(2.0))
        .px(px(6.0))
        .rounded_full()
        .bg(theme.color.chip)
        .border_1()
        .border_color(theme.color.chip_border)
        .text_size(theme.metric.text_small * 0.88)
        .text_color(theme.color.text_secondary)
        .child(text)
}

/// The options of a device in the list: volume, mute, and calls.
#[derive(IntoElement)]
pub struct PickerDetails {
    pub name: SharedString,
    pub is_input: bool,
    pub volume: f32,
    /// Where the slider ends.
    pub max: f32,
    pub muted: bool,
    pub is_for_calls: bool,
    pub focus: FocusHandle,
    pub target: Target,
    pub list: Rc<ListScroll>,
    pub on_volume: OnChange,
    /// Told once the user has changed the volume, if that is to be heard.
    pub on_commit: Option<OnCommit>,
    pub on_mute: OnClick,
    pub on_calls: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for PickerDetails {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let mute_label = if self.muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let mute = MuteButton::new("mute", self.muted, mute_label, self.on_mute.clone());
        let volume = div()
            .h(Layout::ROW_CONTROLS)
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(if self.is_input {
                mute.microphone()
            } else {
                mute
            })
            .child(
                div().flex_1().min_w_0().child(
                    Slider::new(
                        "volume",
                        SliderSize::Row,
                        self.volume,
                        self.focus,
                        format!("{} – {}", self.strings.volume, self.name),
                        self.target,
                        self.on_volume,
                    )
                    .max(self.max)
                    .muted(self.muted)
                    .in_list(self.list)
                    .when_some(self.on_commit, Slider::on_commit),
                ),
            )
            .child(Percent {
                volume: self.volume,
                max: self.max,
                muted: self.muted,
            });
        let calls = if self.is_for_calls {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(theme.metric.text_small)
                .text_color(theme.color.text_muted)
                .child(icon(
                    glyph::CHECK,
                    theme.metric.text_small,
                    theme.color.text_muted,
                ))
                .child(self.strings.used_for_calls)
                .into_any_element()
        } else {
            div()
                .flex()
                .child(TextButton::new(
                    "calls",
                    self.strings.use_for_calls,
                    self.on_calls,
                ))
                .into_any_element()
        };
        div()
            .on_key_down(on_mute_key(self.on_mute))
            .h(layout.picker_details_height())
            // Lines up with the text of the row above.
            .pl(DeviceChip::size(&theme) + px(8.0))
            .pr(px(12.0))
            .child(volume)
            .child(
                div()
                    .h(layout.calls_height())
                    .pl(px(7.0))
                    .flex()
                    .items_center()
                    .child(calls),
            )
    }
}
