//! The card of the output in use: which device, how loud, and what it sounds
//! like right now.

use gpui::{
    AnimationExt, AnyElement, App, FocusHandle, IntoElement, ParentElement, RenderOnce, Styled,
    Window, div, px, relative,
};

use super::{
    DeviceTrigger, MuteButton, OnChange, OnClick, Slider, SliderSize, SpectrumBars, Typography,
};
use crate::engine::Target;
use crate::flyout::Layout;
use crate::motion;
use crate::strings::Strings;
use crate::theme::Theme;
use crate::theme::color::mix;

#[derive(IntoElement)]
pub struct OutputCard {
    pub trigger: DeviceTrigger,
    /// The list of devices, unfolding under the trigger.
    pub picker: Option<AnyElement>,
    pub volume: f32,
    pub muted: bool,
    pub spectrum: SpectrumBars,
    pub focus: FocusHandle,
    /// What the card's slider controls.
    pub target: Target,
    pub on_volume: OnChange,
    pub on_mute: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for OutputCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let muted = self.muted;
        let label = format!("{} – {}", self.strings.volume, self.trigger.name);

        // Puts the unit on the numeral's baseline: text is centered in its line,
        // with the baseline 0.414 em below the center in Segoe UI.
        let unit_line_height =
            layout.numeral_height() - (metric.text_numeral - metric.text_unit) * 0.828;
        let numeral = div().flex_none().w(relative(0.34)).with_spring(
            "numeral",
            motion::value(self.volume),
            move |element, volume| {
                element.child(div().with_spring(
                    "numeral-mute",
                    motion::value(muted),
                    move |element, mute| {
                        let ink = mix(color.text, color.text_muted, mute.0);
                        element
                            .flex()
                            .items_end()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .display_font()
                                    .text_size(metric.text_numeral)
                                    .line_height(layout.numeral_height())
                                    .text_color(ink)
                                    .child(format!("{}", (volume.clamp(0.0, 1.0) * 100.0).round())),
                            )
                            .child(
                                div()
                                    .text_size(metric.text_unit)
                                    .line_height(unit_line_height)
                                    .text_color(color.text_muted)
                                    .child("%"),
                            )
                    },
                ))
            },
        );
        let loudness = div()
            .flex_none()
            .h(layout.numeral_height())
            .px(px(8.0))
            .flex()
            .items_center()
            .child(numeral)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(relative(0.78))
                    .child(self.spectrum),
            );

        let mute_label = if muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let controls = div()
            .flex_none()
            .h(Layout::MASTER_CONTROLS)
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(MuteButton::new(
                "device-mute",
                muted,
                mute_label,
                self.on_mute,
            ))
            .child(
                div().flex_1().min_w_0().child(
                    Slider::new(
                        "device-volume",
                        SliderSize::Master,
                        self.volume,
                        self.focus,
                        label,
                        self.target,
                        self.on_volume,
                    )
                    .muted(muted),
                ),
            );

        div()
            .p(Layout::CARD_PADDING)
            .flex()
            .flex_col()
            .child(self.trigger)
            .children(self.picker)
            .child(loudness)
            .child(controls)
    }
}
