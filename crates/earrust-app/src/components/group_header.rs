//! Heading of the apps on an output that is not the default one. The device
//! can be turned down or muted right here.

use std::rc::Rc;

use gpui::{
    App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::device_trigger::NAME_TOOLTIP_DELAY;
use super::{
    AppRow, MuteButton, OnChange, OnClick, Percent, Slider, SliderSize, Tooltip, icon, on_mute_key,
};
use crate::engine::Target;
use crate::flyout::Layout;
use crate::strings::Strings;
use crate::theme::Theme;
use crate::wheel::ListScroll;

#[derive(IntoElement)]
pub struct GroupHeader {
    pub id: ElementId,
    /// Symbol for the kind of device.
    pub glyph: &'static str,
    pub name: SharedString,
    pub full_name: SharedString,
    pub volume: f32,
    pub muted: bool,
    pub focus: FocusHandle,
    pub target: Target,
    pub list: Rc<ListScroll>,
    pub on_volume: OnChange,
    pub on_mute: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for GroupHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (color, metric) = (theme.color, theme.metric);
        let mute_label = if self.muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let label = format!("{} – {}", self.strings.volume, self.full_name);
        // The columns are those of the app rows.
        div()
            .id(self.id)
            .on_key_down(on_mute_key(self.on_mute.clone()))
            .h(Layout::new(&theme).group_height())
            .w_full()
            .pt(px(8.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_none()
                    .w(px(AppRow::ICON))
                    .flex()
                    .justify_center()
                    .child(icon(self.glyph, metric.text_icon, color.text_muted)),
            )
            .child(
                div()
                    .id("name")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(metric.text_small)
                    .text_color(color.text_muted)
                    .tooltip(Tooltip::text(self.full_name))
                    .tooltip_show_delay(NAME_TOOLTIP_DELAY)
                    .child(self.name),
            )
            .child(
                div().flex_none().w(px(84.0)).child(
                    Slider::new(
                        "volume",
                        SliderSize::Row,
                        self.volume,
                        self.focus,
                        label,
                        self.target,
                        self.on_volume,
                    )
                    .muted(self.muted)
                    .in_list(self.list),
                ),
            )
            .child(Percent {
                volume: self.volume,
                muted: self.muted,
            })
            .child(MuteButton::new(
                "mute",
                self.muted,
                mute_label,
                self.on_mute,
            ))
    }
}
