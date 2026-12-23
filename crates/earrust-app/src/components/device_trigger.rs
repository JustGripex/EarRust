//! The device in use, which is also the button that opens the list of all
//! devices. Built like the rows of that list, so that opening it looks like
//! the row unfolding.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnimationExt, AnyElement, App, ClickEvent, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{Tooltip, icon};
use crate::flyout::Layout;
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};

/// How long the pointer rests on a name before the full one appears.
pub const NAME_TOOLTIP_DELAY: Duration = Duration::from_millis(900);

pub type OnTrigger = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type OnKey = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct DeviceTrigger {
    pub id: &'static str,
    /// Symbol for the kind of device.
    pub glyph: &'static str,
    pub name: SharedString,
    pub full_name: SharedString,
    /// Direction and adapter.
    pub subtitle: SharedString,
    /// What activating it does, for screen readers.
    pub action: SharedString,
    pub muted: bool,
    pub open: bool,
    /// Shown before the chevron.
    pub trailing: Option<AnyElement>,
    /// 0 when the device has just taken the place of another one, 1 at rest.
    pub arrival: f32,
    pub focus: FocusHandle,
    pub on_click: OnTrigger,
    pub on_key: OnKey,
}

impl RenderOnce for DeviceTrigger {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let hovered = window.use_keyed_state(self.id, cx, |_, _| false);
        let is_hovered = *hovered.read(cx);
        let (on_click, on_key) = (self.on_click, self.on_key);
        let shift = px(8.0 * (1.0 - self.arrival));

        let text = div()
            .flex_1()
            .min_w_0()
            .relative()
            .top(shift)
            .opacity(self.arrival)
            .child(device_name(self.name, layout))
            .child(device_subtitle(self.subtitle, layout, &theme));
        div()
            .id(self.id)
            .role(Role::ComboBox)
            .aria_label(format!("{}: {}", self.action, self.full_name))
            .aria_expanded(self.open)
            .track_focus(&self.focus)
            .h(layout.device_row_height())
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(6.0))
            .rounded(metric.radius_control)
            .border_1()
            .border_color(alpha(color.focus_ring, 0.0))
            .focus_visible(move |style| style.border_color(color.focus_ring))
            .tooltip(Tooltip::text(self.full_name))
            .tooltip_show_delay(NAME_TOOLTIP_DELAY)
            .on_hover(move |value, _, cx| {
                hovered.update(cx, |state, cx| {
                    *state = *value;
                    cx.notify();
                });
            })
            .on_click(move |event, window, cx| on_click(event, window, cx))
            .on_key_down(move |event, window, cx| on_key(event, window, cx))
            .child(
                div()
                    .relative()
                    .top(shift)
                    .opacity(self.arrival)
                    .child(DeviceChip {
                        glyph: self.glyph,
                        lit: !self.muted,
                    }),
            )
            .child(text)
            .children(self.trailing)
            .child(super::chevron(
                self.open,
                metric.text_small * 0.8,
                color.text_secondary,
            ))
            .with_spring(
                // Not nested in the trigger's own id, so it needs a unique one.
                (self.id, 1_usize),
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
            )
    }
}

/// First line of anything that stands for a device.
pub(super) fn device_name(name: SharedString, layout: Layout) -> impl IntoElement {
    div()
        .h(layout.device_name_height())
        .truncate()
        .line_height(layout.device_name_height())
        .child(name)
}

/// The smaller second line.
pub(super) fn device_subtitle(
    text: SharedString,
    layout: Layout,
    theme: &Theme,
) -> impl IntoElement + use<> {
    div()
        .h(layout.subtitle_height())
        .truncate()
        .text_size(theme.metric.text_small)
        .line_height(layout.subtitle_height())
        .text_color(theme.color.text_muted)
        .child(text)
}

/// The round symbol of a device; filled with the accent color if in use.
#[derive(IntoElement)]
pub struct DeviceChip {
    pub glyph: &'static str,
    pub lit: bool,
}

impl DeviceChip {
    pub fn size(theme: &Theme) -> Pixels {
        theme.metric.text_icon * 2.0
    }
}

impl RenderOnce for DeviceChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let color = theme.color;
        div()
            .flex_none()
            .with_spring("chip", motion::value(self.lit), move |element, lit| {
                // Contrast themes have no colors in between.
                let lit = if theme.high_contrast {
                    if self.lit { 1.0 } else { 0.0 }
                } else {
                    lit.0.clamp(0.0, 1.0)
                };
                element
                    .size(Self::size(&theme))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(mix(color.chip, color.accent, lit))
                    .border_1()
                    .border_color(mix(color.chip_border, color.accent, lit))
                    .child(icon(
                        self.glyph,
                        theme.metric.text_icon,
                        mix(color.text_secondary, color.on_accent, lit),
                    ))
            })
    }
}
