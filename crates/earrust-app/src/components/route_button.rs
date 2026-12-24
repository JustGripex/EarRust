//! Opens the list of outputs an app can be sent to. Sits at the end of the
//! app's name, above its slider.
//!
//! Hardly anybody needs it often, and one on every row would be noise. So it
//! appears where the pointer or the keyboard is, and while its list is open.

use gpui::{
    AnimationExt, App, FocusHandle, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::button::{button, feedback_fill};
use super::{OnClick, OnKey, Tooltip, glyph, icon};
use crate::flyout::Layout;
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::mix;

#[derive(IntoElement)]
pub struct RouteButton {
    /// What it is for, including the name of the app.
    pub label: SharedString,
    pub open: bool,
    pub shown: bool,
    pub focus: FocusHandle,
    pub on_click: OnClick,
    pub on_key: OnKey,
    /// For a click with the right button anywhere on the row.
    pub on_menu: OnClick,
}

impl RouteButton {
    pub fn width(theme: &Theme) -> Pixels {
        theme.metric.text_small + px(16.0)
    }

    /// Whether somebody is near enough to need it.
    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }

    /// What is left of it while nobody sees it: the Tab key still gets there,
    /// which makes it appear.
    fn tab_stop(self) -> impl IntoElement {
        div()
            .id("route")
            .role(Role::Button)
            .aria_label(self.label)
            .track_focus(&self.focus)
            .size_full()
    }
}

impl RenderOnce for RouteButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let layout = Layout::new(&theme);
        let shown = self.shown || self.open;
        // Screen readers press buttons without coming near them.
        let is_idle = !shown && !window.is_a11y_active();
        // Higher than the line it is in, to be easy to hit.
        div()
            .absolute()
            .top(px(-4.0))
            .right_0()
            .w(Self::width(&theme))
            .h(layout.row_title_height() + px(6.0))
            .with_spring(
                "route-shown",
                motion::feedback(shown),
                move |element, phase| {
                    let opacity = if theme.high_contrast {
                        // Contrast themes have no colors in between.
                        f32::from(u8::from(shown))
                    } else {
                        phase.0.clamp(0.0, 1.0)
                    };
                    if is_idle && opacity == 0.0 {
                        // Most rows do not show the button when they are drawn,
                        // so it is not even built for them.
                        element.child(self.tab_stop())
                    } else {
                        element.opacity(opacity).child(Face(self))
                    }
                },
            )
    }
}

/// The button as such.
#[derive(IntoElement)]
struct Face(RouteButton);

impl RenderOnce for Face {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let RouteButton {
            label,
            open,
            shown: _,
            focus,
            on_click,
            on_key,
            on_menu: _,
        } = self.0;
        let tooltip = label.clone();
        button(
            "route".into(),
            label,
            Some(focus),
            on_click,
            window,
            cx,
            move |element, phase, theme| {
                // Stays lit as long as its list is open.
                let phase = if open { phase.max(1.0) } else { phase };
                let color = mix(
                    theme.color.text_secondary,
                    theme.color.on_control_hover,
                    phase.min(1.0),
                );
                element
                    .size_full()
                    .bg(feedback_fill(theme, phase))
                    .aria_expanded(open)
                    .on_key_down(move |event, window, cx| on_key(event, window, cx))
                    .tooltip(Tooltip::text(tooltip))
                    .child(icon(glyph::SPEAKERS, theme.metric.text_small, color))
            },
        )
    }
}
