//! The card of the input in use: a strip with the microphone's switch and
//! volume. Its level shows only while an app is recording; EarRust itself
//! never listens.

use std::rc::Rc;

use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{
    Avatar, LiveSpot, MuteButton, OnChange, OnClick, Percent, Slider, SliderSize, StateDot,
    Tooltip, glyph, icon,
};
use crate::engine::Target;
use crate::flyout::Layout;
use crate::strings::{Strings, fill};
use crate::theme::Theme;

/// Arranges the parts of the card, which are drawn independently.
#[derive(IntoElement)]
pub struct InputCard {
    pub trigger: AnyElement,
    /// The list of devices, unfolding under the trigger.
    pub picker: Option<AnyElement>,
    pub controls: AnyElement,
}

impl RenderOnce for InputCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .p(Layout::CARD_PADDING)
            .flex()
            .flex_col()
            .child(self.trigger)
            .children(self.picker)
            .child(self.controls)
    }
}

/// Mute button, slider and volume of the card.
#[derive(IntoElement)]
pub struct InputControls {
    /// Of the device, without its adapter.
    pub name: SharedString,
    pub volume: f32,
    pub muted: bool,
    pub live: Rc<LiveSpot>,
    pub focus: FocusHandle,
    /// What the slider controls.
    pub target: Target,
    pub on_volume: OnChange,
    pub on_mute: OnClick,
    pub strings: &'static Strings,
}

impl RenderOnce for InputControls {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mute_label = if self.muted {
            self.strings.unmute
        } else {
            self.strings.mute
        };
        let label = format!("{} – {}", self.strings.volume, self.name);
        div()
            .flex_none()
            .w_full()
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
                    .live(self.live),
                ),
            )
            .child(Percent {
                volume: self.volume,
                // A microphone is never boosted, so its slider is not told
                // about any other end either.
                max: 1.0,
                muted: self.muted,
            })
    }
}

/// The apps that are recording right now, as small icons with a live dot.
#[derive(IntoElement)]
pub struct Recorders {
    pub apps: Vec<Avatar>,
    pub live: Rc<LiveSpot>,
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
        let text = fill(self.strings.recording, &names.join(", "));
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
            .child(StateDot::new(true, self.live))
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
