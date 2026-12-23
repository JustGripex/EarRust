//! App icon with a letter as placeholder.

use std::sync::Arc;

use gpui::{
    AnimationExt, App, FontWeight, IntoElement, ParentElement, Pixels, RenderImage, RenderOnce,
    SharedString, Styled, StyledImage, Window, div, img, prelude::FluentBuilder,
};

use super::{glyph, icon};
use crate::icons::initial;
use crate::motion;
use crate::theme::Theme;

#[derive(IntoElement)]
pub struct Avatar {
    /// Its first letter is the placeholder.
    pub name: SharedString,
    /// Identifies the app and picks the placeholder's color.
    pub key: SharedString,
    /// Shows a generic symbol instead of a letter or an image.
    pub is_system: bool,
    /// Fades in over the placeholder once it is known.
    pub image: Option<Arc<RenderImage>>,
    pub size: Pixels,
}

impl RenderOnce for Avatar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let size = self.size;
        let layer = move || {
            div()
                .absolute()
                .size(size)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.metric.radius_control)
        };
        let frame = div().relative().flex_none().size(size);
        if self.is_system {
            return frame
                .child(
                    layer()
                        .bg(theme.color.chip)
                        .border_1()
                        .border_color(theme.color.chip_border)
                        .child(icon(
                            glyph::SPEAKERS,
                            size * 0.55,
                            theme.color.text_secondary,
                        )),
                )
                .into_any_element();
        }

        let (fill, ink) = theme.avatar(&self.key);
        let letter = SharedString::from(initial(&self.name));
        let image = self.image;
        frame
            .with_spring(
                "icon",
                motion::value(image.is_some()),
                move |frame, shown| {
                    let shown = shown.0.clamp(0.0, 1.0);
                    frame
                        .when(shown < 1.0, |frame| {
                            frame.child(
                                layer()
                                    .opacity(1.0 - shown)
                                    .bg(fill)
                                    .when(theme.high_contrast, |e| {
                                        e.border_1().border_color(theme.color.card_border)
                                    })
                                    .text_size(size * 0.48)
                                    .line_height(size * 0.6)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink)
                                    .child(letter),
                            )
                        })
                        .when_some(image, |frame, image| {
                            frame.child(
                                layer().opacity(shown).child(
                                    img(image).size_full().object_fit(gpui::ObjectFit::Contain),
                                ),
                            )
                        })
                },
            )
            .into_any_element()
    }
}
