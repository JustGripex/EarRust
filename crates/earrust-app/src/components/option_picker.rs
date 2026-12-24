//! A setting with many values: the row that shows the one in use and opens the
//! list of all of them, and the entries of that list. The same as the lists of
//! devices, but with nothing to say about an entry except its name.

use gpui::{
    AnimationExt, App, ElementId, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::picker_row::highlight;
use super::settings_page::{hint, title};
use super::{
    OnClick, OnKey, OnPointer, OnTrigger, SettingsScroll, Typography, chevron, glyph, icon,
};
use crate::flyout::{Layout, SettingsRow};
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};

/// Between the edge of the card and the background of the row or an entry.
const INSET: Pixels = px(4.0);
/// Where symbols start in all rows of the settings, and what follows them.
const SYMBOL: Pixels = px(14.0);
const SYMBOL_GAP: Pixels = px(12.0);
/// Of the background, for the focus ring.
const BORDER: Pixels = px(1.0);

#[derive(IntoElement)]
pub struct OptionTrigger {
    pub row: SettingsRow,
    pub symbol: &'static str,
    /// The name of the setting.
    pub title: SharedString,
    /// The value in use.
    pub value: SharedString,
    pub open: bool,
    pub focus: FocusHandle,
    pub scroll: SettingsScroll,
    pub on_click: OnTrigger,
    pub on_key: OnKey,
}

impl RenderOnce for OptionTrigger {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (color, metric) = (theme.color, theme.metric);
        let hovered = window.use_keyed_state("option-trigger", cx, |_, _| false);
        let is_hovered = *hovered.read(cx);
        let (on_click, on_key) = (self.on_click, self.on_key);
        let trigger = div()
            .id("option-trigger")
            .role(Role::ComboBox)
            .aria_label(format!("{}: {}", self.title, self.value))
            .aria_expanded(self.open)
            .track_focus(&self.focus)
            .size_full()
            .pl(SYMBOL - INSET - BORDER)
            // Puts the arrow in line with the symbol of the button further down.
            .pr(px(15.0))
            .flex()
            .items_center()
            .gap(SYMBOL_GAP)
            .rounded(metric.radius_control)
            .border(BORDER)
            .border_color(alpha(color.focus_ring, 0.0))
            .focus_visible(move |style| style.border_color(color.focus_ring))
            .on_hover(move |value, _, cx| {
                hovered.update(cx, |state, cx| {
                    *state = *value;
                    cx.notify();
                });
            })
            .on_click(move |event, window, cx| on_click(event, window, cx))
            .on_key_down(move |event, window, cx| on_key(event, window, cx))
            .child(icon(self.symbol, metric.text_icon, color.text_secondary))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(title(&theme, self.title))
                    .child(hint(&theme, self.value)),
            )
            .child(chevron(
                self.open,
                metric.text_small * 0.8,
                color.text_secondary,
            ))
            .with_spring(
                "option-trigger-hover",
                motion::feedback(is_hovered),
                move |element, hover| {
                    // The text keeps its color, so in contrast themes the
                    // background has to stay as well.
                    element.bg(if theme.high_contrast {
                        color.row_hover
                    } else {
                        mix(
                            alpha(color.control_hover, 0.0),
                            color.control_hover,
                            hover.0.clamp(0.0, 1.0),
                        )
                    })
                },
            );
        div()
            .when_some(self.scroll.focus_of(self.row), |element, focus| {
                element.track_focus(focus)
            })
            .flex_none()
            .h(Layout::new(&theme).settings_row_height(self.row))
            .p(INSET)
            .child(trigger)
    }
}

/// An entry of the list. Clicking it chooses it at once.
#[derive(IntoElement)]
pub struct OptionRow {
    pub id: ElementId,
    pub name: SharedString,
    /// Of the language that the name is written in.
    pub language_font: Option<&'static str>,
    /// The value in use.
    pub is_current: bool,
    pub highlighted: bool,
    pub on_hover: OnPointer,
    pub on_press: OnPointer,
    pub on_click: OnClick,
}

impl RenderOnce for OptionRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (color, metric) = (theme.color, theme.metric);
        let height = Layout::new(&theme).option_height();
        let (on_hover, on_press, on_click) = (self.on_hover, self.on_press, self.on_click);
        let highlight_id = (self.id.clone(), "highlight");
        let row = div()
            .h(height)
            .flex()
            .items_center()
            .gap(px(10.0))
            // Lines up with the text of the row above.
            .pl(SYMBOL + metric.text_icon + SYMBOL_GAP - INSET - BORDER)
            .pr(px(14.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_font(self.language_font)
                    .text_color(color.text)
                    .child(self.name.clone()),
            )
            .when(self.is_current, |element| {
                element.child(icon(glyph::CHECK, metric.text_small, color.text))
            });
        div()
            .id(self.id)
            .role(Role::ListBoxOption)
            .aria_label(self.name)
            .aria_selected(self.is_current)
            .flex_none()
            .mx(INSET)
            .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                on_hover(event.position, window, cx);
            })
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    on_press(event.position, window, cx);
                },
            )
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(highlight(row, highlight_id, self.highlighted, &theme))
    }
}
