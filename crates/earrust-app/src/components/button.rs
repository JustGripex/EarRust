//! Buttons: icon-only, the animated mute toggle and small text buttons.

use gpui::{
    AnimationExt, App, Div, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderOnce, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, Window, div, prelude::FluentBuilder, px,
};

use super::{OnClick, Tooltip, glyph, icon};
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};

/// Pointer state of a button, kept between frames.
#[derive(Clone, Copy, Default)]
struct Feedback {
    hovered: bool,
    pressed: bool,
}

impl Feedback {
    /// Position on the idle (0) – hovered (1) – pressed (2) scale.
    fn target(self) -> f32 {
        match self {
            Self {
                hovered: true,
                pressed: true,
            } => 2.0,
            Self { hovered: true, .. } => 1.0,
            _ => 0.0,
        }
    }
}

/// Background for a point on the feedback scale.
fn feedback_fill(theme: &Theme, phase: f32) -> Rgba {
    let (hover, pressed) = (theme.color.control_hover, theme.color.control_pressed);
    if phase <= 1.0 {
        mix(alpha(hover, 0.0), hover, phase)
    } else {
        mix(hover, pressed, phase - 1.0)
    }
}

/// Common behavior of all buttons: activation by pointer and keyboard, focus
/// ring, and animated feedback handed to `paint` as a point on the scale.
pub(super) fn button(
    id: ElementId,
    label: SharedString,
    focus: Option<FocusHandle>,
    on_click: OnClick,
    window: &mut Window,
    cx: &mut App,
    paint: impl FnOnce(Stateful<Div>, f32, &Theme) -> Stateful<Div> + 'static,
) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    let state = window.use_keyed_state(id.clone(), cx, |_, _| Feedback::default());
    let target = state.read(cx).target();
    let (hover, down, up, up_out) = (state.clone(), state.clone(), state.clone(), state);
    div()
        .id(id.clone())
        .role(Role::Button)
        .aria_label(label)
        .map(|element| match &focus {
            Some(focus) => element.track_focus(focus),
            None => element.tab_index(0),
        })
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.metric.radius_control)
        .border_1()
        .border_color(alpha(theme.color.focus_ring, 0.0))
        .focus_visible(move |style| style.border_color(theme.color.focus_ring))
        .on_hover(move |hovered, _, cx| {
            hover.update(cx, |state, cx| {
                state.hovered = *hovered;
                cx.notify();
            });
        })
        .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| {
            down.update(cx, |state, cx| {
                state.pressed = true;
                cx.notify();
            });
        })
        .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
            up.update(cx, |state, cx| {
                state.pressed = false;
                cx.notify();
            });
        })
        .on_mouse_up_out(gpui::MouseButton::Left, move |_, _, cx| {
            up_out.update(cx, |state, cx| {
                if std::mem::take(&mut state.pressed) {
                    cx.notify();
                }
            });
        })
        .on_click(move |_, window, cx| on_click(window, cx))
        .with_spring(id, motion::feedback(target), move |element, phase| {
            paint(element, phase, &theme)
        })
}

/// A square button showing one glyph.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    glyph: &'static str,
    label: SharedString,
    size: Pixels,
    focus: Option<FocusHandle>,
    tab_stop: bool,
    on_click: OnClick,
}

impl IconButton {
    pub fn new(
        id: impl Into<ElementId>,
        glyph: &'static str,
        label: impl Into<SharedString>,
        on_click: OnClick,
    ) -> Self {
        Self {
            id: id.into(),
            glyph,
            label: label.into(),
            size: px(30.0),
            focus: None,
            tab_stop: true,
            on_click,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// For buttons whose action has a key of its own.
    pub fn skipped_by_tab(mut self) -> Self {
        self.tab_stop = false;
        self
    }

    /// Lets the owner focus the button from code.
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            glyph,
            label,
            size,
            focus,
            tab_stop,
            on_click,
        } = self;
        let tooltip = label.clone();
        button(
            id,
            label,
            focus,
            on_click,
            window,
            cx,
            move |element, phase, theme| {
                let color = mix(
                    theme.color.text_secondary,
                    theme.color.on_control_hover,
                    phase.min(1.0),
                );
                element
                    .tab_stop(tab_stop)
                    .size(size)
                    .bg(feedback_fill(theme, phase))
                    .tooltip(Tooltip::text(tooltip))
                    .child(icon(glyph, theme.metric.text_icon, color))
            },
        )
    }
}

/// Mute toggle: the symbol cross-fades into its crossed-out version.
#[derive(IntoElement)]
pub struct MuteButton {
    id: ElementId,
    muted: bool,
    label: SharedString,
    size: Pixels,
    /// Symbols for on and off.
    glyphs: (&'static str, &'static str),
    on_click: OnClick,
}

impl MuteButton {
    pub fn new(
        id: impl Into<ElementId>,
        muted: bool,
        label: impl Into<SharedString>,
        on_click: OnClick,
    ) -> Self {
        Self {
            id: id.into(),
            muted,
            label: label.into(),
            size: px(30.0),
            glyphs: (glyph::VOLUME, glyph::MUTED),
            on_click,
        }
    }

    /// Switches a microphone instead of a speaker.
    pub fn microphone(mut self) -> Self {
        self.glyphs = (glyph::MICROPHONE, glyph::MICROPHONE_MUTED);
        self
    }
}

impl RenderOnce for MuteButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            muted,
            label,
            size,
            glyphs: (glyph_on, glyph_off),
            on_click,
        } = self;
        let tooltip = label.clone();
        button(
            id,
            label,
            None,
            on_click,
            window,
            cx,
            move |element, feedback, theme| {
                let theme = *theme;
                let glyphs = div().relative().size(theme.metric.text_icon).with_spring(
                    "mute",
                    motion::value(muted),
                    move |element, phase| {
                        let phase = phase.0.clamp(0.0, 1.0);
                        let hover = feedback.min(1.0);
                        let layer = |glyph, color, opacity: f32, scale: f32| {
                            let size = theme.metric.text_icon * scale;
                            let offset = (theme.metric.text_icon - size) / 2.0;
                            div()
                                .absolute()
                                .left(offset)
                                .top(offset)
                                .opacity(opacity)
                                .child(icon(glyph, size, color))
                        };
                        let on = mix(
                            theme.color.text_secondary,
                            theme.color.on_control_hover,
                            hover,
                        );
                        let off = if theme.high_contrast {
                            mix(theme.color.muted_icon, theme.color.on_control_hover, hover)
                        } else {
                            theme.color.muted_icon
                        };
                        element
                            .when(phase < 1.0, |e| {
                                e.child(layer(glyph_on, on, 1.0 - phase, 1.0 - 0.25 * phase))
                            })
                            .when(phase > 0.0, |e| {
                                e.child(layer(glyph_off, off, phase, 0.75 + 0.25 * phase))
                            })
                    },
                );
                element
                    .size(size)
                    .bg(feedback_fill(&theme, feedback))
                    .aria_toggled(if muted { Toggled::True } else { Toggled::False })
                    .tooltip(Tooltip::text(tooltip))
                    .child(glyphs)
            },
        )
    }
}

/// A small outlined button with text.
#[derive(IntoElement)]
pub struct TextButton {
    id: ElementId,
    text: SharedString,
    on_click: OnClick,
}

impl TextButton {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, on_click: OnClick) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            on_click,
        }
    }
}

impl RenderOnce for TextButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = self.text;
        button(
            self.id,
            text.clone(),
            None,
            self.on_click,
            window,
            cx,
            move |element, phase, theme| {
                element
                    .h(theme.metric.text_small * 2.0)
                    .px(px(8.0))
                    .bg(feedback_fill(theme, phase))
                    .border_color(theme.color.control_border)
                    .text_size(theme.metric.text_small)
                    .text_color(mix(
                        theme.color.text_secondary,
                        theme.color.on_control_hover,
                        phase.min(1.0),
                    ))
                    .whitespace_nowrap()
                    .child(text)
            },
        )
    }
}
