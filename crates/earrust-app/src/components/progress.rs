//! A thin bar that fills with the accent.

use gpui::{
    AnimationExt, Div, ElementId, InteractiveElement, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative,
};

use crate::motion;
use crate::theme::Theme;

/// How much of something is `done`, from 0 to 1. As wide as the caller says;
/// `label` is what a screen reader calls it.
pub(crate) fn progress_bar(
    theme: &Theme,
    id: impl Into<ElementId>,
    done: f32,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let color = theme.color;
    let done = done.clamp(0.0, 1.0);
    div()
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .aria_numeric_value(f64::from((done * 100.0).round()))
        .aria_min_numeric_value(0.0)
        .aria_max_numeric_value(100.0)
        .rounded_full()
        .map(|bar| {
            if theme.high_contrast {
                // The system's gray is too close to the accent of some themes.
                bar.h(px(6.0)).border_1().border_color(color.text)
            } else {
                bar.h(px(4.0)).bg(color.slider_track)
            }
        })
        .child(div().h_full().rounded_full().bg(color.accent).with_spring(
            "done",
            motion::value(done),
            |bar, done| bar.w(relative(done.clamp(0.0, 1.0))),
        ))
}
