//! Heading of the apps on an output that is not the default one. The device
//! can be turned down or muted right here. Built like an app row, since names
//! of devices are long and often only differ at the end.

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
    /// Where the slider ends.
    pub max: f32,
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
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let mute_label = if self.muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let label = format!("{} – {}", self.strings.volume, self.full_name);
        let title = div()
            .id("name")
            .h(layout.row_title_height())
            .truncate()
            .text_size(metric.text_small)
            .line_height(layout.row_title_height())
            .text_color(color.text_secondary)
            .tooltip(Tooltip::text(self.full_name))
            .tooltip_show_delay(NAME_TOOLTIP_DELAY)
            .child(self.name);
        let slider = Slider::new(
            "volume",
            SliderSize::Row,
            self.volume,
            self.focus,
            label,
            self.target,
            self.on_volume,
        )
        .max(self.max)
        .muted(self.muted)
        .in_list(self.list);
        div()
            .id(self.id)
            .on_key_down(on_mute_key(self.on_mute.clone()))
            .h(layout.group_height())
            .w_full()
            .flex()
            .flex_col()
            .justify_end()
            // Sets the device and its apps apart from those above.
            .child(div().flex_none().mx(px(10.0)).h(px(1.0)).bg(color.divider))
            // From here on the same columns as in the app rows.
            .child(
                div()
                    .flex_none()
                    .h(layout.app_row_height())
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .pl(px(10.0))
                    .pr(px(6.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(AppRow::ICON))
                            .flex()
                            .justify_center()
                            .child(icon(self.glyph, metric.text_icon, color.text_secondary)),
                    )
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
                        max: self.max,
                        muted: self.muted,
                    })
                    .child(MuteButton::new(
                        "mute",
                        self.muted,
                        mute_label,
                        self.on_mute,
                    )),
            )
    }
}
