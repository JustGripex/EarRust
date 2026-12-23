//! The card of the input in use: a strip with the microphone's switch and
//! volume. Its level shows only while an app is recording; EarRust itself
//! never listens.

use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{
    Avatar, DeviceTrigger, MuteButton, OnChange, OnClick, Percent, Slider, SliderSize, StateDot,
    Tooltip, glyph, icon,
};
use crate::engine::{Level, Target};
use crate::flyout::Layout;
use crate::strings::Strings;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct InputCard {
    pub trigger: DeviceTrigger,
    /// The list of devices, unfolding under the trigger.
    pub picker: Option<AnyElement>,
    pub volume: f32,
    pub muted: bool,
    pub level: Level,
    pub focus: FocusHandle,
    /// What the card's slider controls.
    pub target: Target,
    pub on_volume: OnChange,
    pub on_mute: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for InputCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mute_label = if self.muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let label = format!("{} – {}", self.strings.volume, self.trigger.name);
        let controls = div()
            .flex_none()
            .h(Layout::ROW_CONTROLS)
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(MuteButton::new("input-mute", self.muted, mute_label, self.on_mute).microphone())
            .child(
                div().flex_1().min_w_0().child(
                    Slider::new(
                        "input-volume",
                        SliderSize::Row,
                        self.volume,
                        self.focus,
                        label,
                        self.target,
                        self.on_volume,
                    )
                    .muted(self.muted)
                    .level(self.level),
                ),
            )
            .child(Percent {
                volume: self.volume,
                muted: self.muted,
            });
        div()
            .p(Layout::CARD_PADDING)
            .flex()
            .flex_col()
            .child(self.trigger)
            .children(self.picker)
            .child(controls)
    }
}

/// The apps that are recording right now, as small icons with a live dot.
#[derive(IntoElement)]
pub struct Recorders {
    pub apps: Vec<Avatar>,
    pub strings: &'static Strings,
}

impl Recorders {
    /// Edge length of the icons.
    pub const ICON: f32 = 16.0;
    /// More icons than this would push the device name away.
    const SHOWN: usize = 3;
}

impl RenderOnce for Recorders {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let names: Vec<&str> = self.apps.iter().map(|app| app.name.as_ref()).collect();
        let text = format!("{} {}", names.join(", "), self.strings.recording);
        let icons = self
            .apps
            .into_iter()
            .take(Self::SHOWN)
            .map(|app| div().id(app.key.clone()).child(app));
        div()
            .id("recorders")
            .aria_label(text.clone())
            .tooltip(Tooltip::text(text))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(StateDot::new("recording", true))
            .children(icons)
    }
}

/// Takes the place of the card while there is no input at all.
#[derive(IntoElement)]
pub struct NoInput {
    pub strings: &'static Strings,
}

impl RenderOnce for NoInput {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .h(Layout::new(theme).device_row_height() + Layout::CARD_PADDING * 2.0)
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(18.0))
            .text_color(theme.color.text_muted)
            .child(icon(
                glyph::MICROPHONE,
                theme.metric.text_icon,
                theme.color.text_muted,
            ))
            .child(SharedString::from(self.strings.no_input))
    }
}
