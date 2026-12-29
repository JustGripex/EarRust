//! The card of the output in use: which device, how loud, and what it sounds
//! like right now.

use gpui::{
    AnimationExt, AnyElement, App, FocusHandle, IntoElement, ParentElement, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, div, px, relative,
};

use super::{MuteButton, OnChange, OnClick, OnCommit, Slider, SliderSize, Typography};
use crate::engine::Target;
use crate::flyout::Layout;
use crate::motion;
use crate::preferences::ActiveLanguage;
use crate::strings::Strings;
use crate::theme::Theme;
use crate::theme::color::mix;

/// Arranges the parts of the card, which are drawn independently.
#[derive(IntoElement)]
pub struct OutputCard {
    pub trigger: AnyElement,
    /// The list of devices, unfolding under the trigger.
    pub picker: Option<AnyElement>,
    pub numeral: AnyElement,
    pub spectrum: AnyElement,
    pub controls: AnyElement,
}

impl RenderOnce for OutputCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let layout = Layout::new(cx.global::<Theme>());
        let loudness = div()
            .flex_none()
            .h(layout.numeral_height())
            .px(px(8.0))
            .flex()
            .items_center()
            .child(self.numeral)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(relative(0.78))
                    .child(self.spectrum),
            );
        div()
            .p(Layout::CARD_PADDING)
            .flex()
            .flex_col()
            .child(self.trigger)
            .children(self.picker)
            .child(loudness)
            .child(self.controls)
    }
}

/// The volume in large digits that count along when it changes.
#[derive(IntoElement)]
pub struct Numeral {
    pub volume: f32,
    /// The loudest it can be. On its way there the number never passes it.
    pub max: f32,
    pub muted: bool,
}

impl Numeral {
    /// Size within the card.
    pub fn place() -> StyleRefinement {
        StyleRefinement::default()
            .flex_none()
            .w(relative(0.34))
            .h_full()
    }
}

impl RenderOnce for Numeral {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let (color, metric) = (theme.color, theme.metric);
        let (muted, max) = (self.muted, self.max);
        let font = ActiveLanguage::get(cx).font;

        // Puts the unit on the numeral's baseline: text is centered in its line,
        // with the baseline 0.414 em below the center in Segoe UI.
        let unit_line_height =
            layout.numeral_height() - (metric.text_numeral - metric.text_unit) * 0.828;
        div().size_full().with_spring(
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
                                    .display_font(font)
                                    .text_size(metric.text_numeral)
                                    .line_height(layout.numeral_height())
                                    .text_color(ink)
                                    .child(format!("{}", (volume.clamp(0.0, max) * 100.0).round())),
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
        )
    }
}

/// Slider and mute button of the card.
#[derive(IntoElement)]
pub struct OutputControls {
    /// Of the device, without its adapter.
    pub name: SharedString,
    pub volume: f32,
    /// Where the slider ends.
    pub max: f32,
    pub muted: bool,
    pub focus: FocusHandle,
    /// What the slider controls.
    pub target: Target,
    pub on_volume: OnChange,
    /// Told once the user has changed the volume.
    pub on_commit: OnCommit,
    pub on_mute: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for OutputControls {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let muted = self.muted;
        let label = format!("{} – {}", self.strings.volume, self.name);
        let mute_label = if muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        div()
            .flex_none()
            .w_full()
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
                    .max(self.max)
                    .on_commit(self.on_commit)
                    .muted(muted),
                ),
            )
    }
}
