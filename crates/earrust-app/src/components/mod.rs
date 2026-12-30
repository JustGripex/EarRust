//! Building blocks of the flyout. Each one takes plain data and callbacks and
//! reads its looks from the [`Theme`](crate::theme::Theme) global.

mod app_row;
mod avatar;
mod button;
mod device_trigger;
mod footer;
mod group_header;
mod input_card;
mod live;
mod logo_mark;
mod notice;
mod option_picker;
mod output_card;
mod percent;
mod picker_row;
mod progress;
mod route_button;
mod settings_page;
mod slider;
mod spectrum;
mod state_dot;
mod switch;
mod tooltip;
mod update_card;
mod update_face;
mod update_pill;

use std::rc::Rc;

use gpui::{
    AnimationExt, App, Font, FontFallbacks, FontFeatures, FontWeight, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Rgba, SharedString, Styled, TextRun, Window, WindowTextSystem, div,
    font,
};

use crate::engine::Change;
use crate::motion;

pub use app_row::AppRow;
pub use avatar::Avatar;
pub use button::{IconButton, MuteButton, TextButton};
pub use device_trigger::{DeviceChip, DeviceTrigger, OnKey, OnTrigger};
pub use footer::Footer;
pub(crate) use footer::version_chip;
pub use group_header::GroupHeader;
pub use input_card::{InputCard, InputControls, NoInput, Recorders};
pub use live::{Live, LiveSpot};
pub use logo_mark::{LogoMark, LogoMotion, LogoPose};
pub use notice::Notice;
pub use option_picker::{OptionRow, OptionTrigger};
pub use output_card::{Numeral, OutputCard, OutputControls};
pub use percent::Percent;
pub use picker_row::{OnPointer, PickerDetails, PickerRow};
pub(crate) use progress::progress_bar;
pub use route_button::RouteButton;
pub use settings_page::{SettingsPage, SettingsScroll};
pub(crate) use settings_page::{card, hint, title};
pub use slider::{OnCommit, Slider, SliderSize};
pub use spectrum::SpectrumBars;
pub use state_dot::StateDot;
pub use switch::Switch;
pub use tooltip::Tooltip;
pub use update_card::UpdateCard;
pub use update_face::{LinkTarget, UpdateAction, UpdateFace, UpdateInfo, pill_text};
pub use update_pill::UpdatePill;

/// Icon font of Windows 11.
pub const ICON_FONT: &str = "Segoe Fluent Icons";
/// Its Windows 10 predecessor, with the same code points.
const ICON_FONT_FALLBACK: &str = "Segoe MDL2 Assets";
const TEXT_FONT: &str = "Segoe UI Variable Text";
const DISPLAY_FONT: &str = "Segoe UI Variable Display";
/// Comes before the font of the language, so that Latin letters and digits look
/// the same in all of them.
const FONT_FALLBACK: &str = "Segoe UI";

/// Glyphs of [`ICON_FONT`].
pub mod glyph {
    use earrust_core::FormFactor;

    pub const VOLUME: &str = "\u{E767}";
    pub const MUTED: &str = "\u{E74F}";
    pub const MICROPHONE: &str = "\u{E720}";
    pub const MICROPHONE_MUTED: &str = "\u{F781}";
    pub const CHECK: &str = "\u{E73E}";
    pub const ADJUST: &str = "\u{E9E9}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const CHEVRON_UP: &str = "\u{E70E}";
    /// Follows whatever something else is set to.
    pub const LINK: &str = "\u{E71B}";
    pub const SPEAKERS: &str = "\u{E7F5}";
    pub const MUSIC: &str = "\u{E8D6}";
    pub const BACK: &str = "\u{E72B}";
    pub const MOTION: &str = "\u{E945}";
    pub const SPECTRUM: &str = "\u{E9D9}";
    pub const RINGER: &str = "\u{EA8F}";
    pub const BOOST: &str = "\u{E789}";
    pub const STARTUP: &str = "\u{E7E8}";
    pub const KEYBOARD: &str = "\u{E765}";
    pub const LANGUAGE: &str = "\u{E774}";
    pub const OPEN: &str = "\u{E8A7}";
    pub const FOLDER: &str = "\u{E838}";
    pub const UPDATE: &str = "\u{E895}";
    pub const CLOCK: &str = "\u{E823}";
    pub const INFO: &str = "\u{E946}";
    pub const STAR: &str = "\u{E734}";
    pub const CLOSE: &str = "\u{E8BB}";
    /// From something to what it becomes.
    pub const FORWARD: &str = "\u{E72A}";

    const HEADPHONES: &str = "\u{E7F6}";
    const HEADSET: &str = "\u{E95B}";
    const PHONE: &str = "\u{E717}";
    const MONITOR: &str = "\u{E7F4}";

    /// The symbol for a kind of audio device.
    pub fn for_device(kind: FormFactor) -> &'static str {
        match kind {
            FormFactor::Headphones => HEADPHONES,
            FormFactor::Headset => HEADSET,
            FormFactor::Handset => PHONE,
            FormFactor::Monitor => MONITOR,
            FormFactor::Microphone => MICROPHONE,
            FormFactor::Speakers
            | FormFactor::LineLevel
            | FormFactor::Spdif
            | FormFactor::Other
            | FormFactor::Unknown => SPEAKERS,
        }
    }
}

/// Handler for a plain activation.
pub type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;
/// Lets the M key do the same as a mute button.
pub fn on_mute_key(on_mute: OnClick) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        let key = &event.keystroke;
        if key.key == "m" && !key.modifiers.modified() && !event.is_held {
            cx.stop_propagation();
            on_mute(window, cx);
        }
    }
}

/// Handler for a volume change. Returns whether the volume is another one now.
pub type OnChange = Rc<dyn Fn(Change, &mut Window, &mut App) -> bool>;

/// For what the font itself does not have, in this order.
fn fallbacks<'a>(names: impl IntoIterator<Item = &'a str>) -> FontFallbacks {
    FontFallbacks::from_fonts(names.into_iter().map(str::to_owned).collect())
}

fn text_fallbacks(language_font: Option<&str>) -> FontFallbacks {
    fallbacks(std::iter::once(FONT_FALLBACK).chain(language_font))
}

/// One icon, centered in a box of its own size.
pub fn icon(glyph: &'static str, size: Pixels, color: Rgba) -> impl IntoElement + Styled {
    let mut element = div()
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .text_size(size)
        .line_height(size);
    element.text_style().font_family = Some(ICON_FONT.into());
    element.text_style().font_fallbacks = Some(fallbacks([ICON_FONT_FALLBACK]));
    element.text_color(color).child(SharedString::from(glyph))
}

/// An arrow that turns when `expanded` flips. The text system cannot rotate
/// glyphs, so it folds flat and opens the other way.
fn chevron(expanded: bool, size: Pixels, color: Rgba) -> impl IntoElement {
    div()
        .flex_none()
        .with_spring("chevron", motion::value(expanded), move |element, phase| {
            let glyph = if phase.0 < 0.5 {
                glyph::CHEVRON_DOWN
            } else {
                glyph::CHEVRON_UP
            };
            let openness = (phase.0.clamp(0.0, 1.0) - 0.5).abs() * 2.0;
            element
                .opacity(0.35 + 0.65 * openness)
                .child(icon(glyph, size, color))
        })
}

/// Typography shared by whole views. `language_font` is that of the
/// [`Translation`](crate::strings::Translation) that the text is written in.
pub trait Typography: Styled + Sized {
    fn text_font(mut self, language_font: Option<&str>) -> Self {
        self.text_style().font_family = Some(TEXT_FONT.into());
        self.text_style().font_fallbacks = Some(text_fallbacks(language_font));
        self
    }

    /// Large light numerals.
    fn display_font(mut self, language_font: Option<&str>) -> Self {
        self.text_style().font_family = Some(DISPLAY_FONT.into());
        self.text_style().font_fallbacks = Some(text_fallbacks(language_font));
        self.font_weight(FontWeight::LIGHT).tabular()
    }

    /// Digits of equal width, so changing numbers do not wobble.
    fn tabular(self) -> Self {
        self.font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
    }
}

impl<T: Styled> Typography for T {}

/// How wide a line of [`Typography::text_font`] gets.
pub fn text_width(
    text: &SharedString,
    size: Pixels,
    language_font: Option<&str>,
    system: &WindowTextSystem,
) -> Pixels {
    let run = TextRun {
        len: text.len(),
        font: Font {
            fallbacks: Some(text_fallbacks(language_font)),
            ..font(TEXT_FONT)
        },
        ..Default::default()
    };
    system.shape_line(text.clone(), size, &[run], None).width
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_of_the_language_comes_after_segoe_ui() {
        assert_eq!(text_fallbacks(None).fallback_list(), ["Segoe UI"]);
        assert_eq!(
            text_fallbacks(Some("Malgun Gothic")).fallback_list(),
            ["Segoe UI", "Malgun Gothic"]
        );
    }
}
