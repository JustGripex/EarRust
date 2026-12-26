//! Buttons: icon-only, the animated mute toggle and small text buttons.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, BoxShadow, Div, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, RenderOnce, Rgba, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::FluentBuilder, px,
};

use super::{OnClick, Tooltip, glyph, icon};
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::{BLACK, WHITE, alpha, luminance, mix};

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
pub(super) fn feedback_fill(theme: &Theme, phase: f32) -> Rgba {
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

/// What a button does that is not enabled.
fn nothing() -> OnClick {
    Rc::new(|_, _| {})
}

/// Edge length of a square button that is meant to be `size` big. Large text
/// has large symbols, which need more.
pub(super) fn square(size: Pixels, theme: &Theme) -> Pixels {
    size.max(theme.metric.text_icon + px(8.0))
}

/// A square button showing one glyph.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    glyph: &'static str,
    label: SharedString,
    size: Pixels,
    /// Usually that of the theme.
    glyph_size: Option<Pixels>,
    focus: Option<FocusHandle>,
    tab_stop: bool,
    enabled: bool,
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
            glyph_size: None,
            focus: None,
            tab_stop: true,
            enabled: true,
            on_click,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// For a symbol that fills its box more than others do.
    pub fn glyph_size(mut self, size: Pixels) -> Self {
        self.glyph_size = Some(size);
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

    /// As for [`TextButton::enabled`].
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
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
            glyph_size,
            focus,
            tab_stop,
            enabled,
            on_click,
        } = self;
        let on_click = if enabled { on_click } else { nothing() };
        let tooltip = label.clone();
        button(
            id,
            label,
            focus,
            on_click,
            window,
            cx,
            move |element, phase, theme| {
                let phase = if enabled { phase } else { 0.0 };
                let color = if enabled {
                    mix(
                        theme.color.text_secondary,
                        theme.color.on_control_hover,
                        phase.min(1.0),
                    )
                } else {
                    theme.color.state_idle
                };
                element
                    .tab_stop(tab_stop)
                    .size(square(size, theme))
                    .bg(feedback_fill(theme, phase))
                    .tooltip(Tooltip::text(tooltip))
                    .child(icon(
                        glyph,
                        glyph_size.unwrap_or(theme.metric.text_icon),
                        color,
                    ))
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
        let tooltip = window.use_keyed_state((id.clone(), "label"), cx, |_, _| label.clone());
        tooltip.update(cx, |text, _| *text = label.clone());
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
                    .size(square(size, &theme))
                    .bg(feedback_fill(&theme, feedback))
                    .aria_toggled(if muted { Toggled::True } else { Toggled::False })
                    .tooltip(Tooltip::live(tooltip))
                    .child(glyphs)
            },
        )
    }
}

/// Fill, ink and edge of a control filled with the accent, for a point on the
/// feedback scale.
fn accent_look(theme: &Theme, phase: f32) -> (Rgba, Rgba, Rgba) {
    let (accent, on_accent) = (theme.color.accent, theme.color.on_accent);
    if theme.high_contrast {
        // Only the pair itself is allowed, so the pointer turns it around.
        let turned = phase.min(1.0);
        return (
            mix(accent, on_accent, turned),
            mix(on_accent, accent, turned),
            accent,
        );
    }
    // Away from the ink, so that the text only gets easier to read.
    let away = if luminance(on_accent) > luminance(accent) {
        BLACK
    } else {
        WHITE
    };
    let fill = mix(accent, away, 0.11 * phase);
    (fill, on_accent, fill)
}

/// Paints a [`button`] with the accent. The focus ring of the others would
/// not be visible on it, so this one has a ring outside of a gap.
pub(super) fn accent_filled(element: Stateful<Div>, phase: f32, theme: &Theme) -> Stateful<Div> {
    let (fill, ink, edge) = accent_look(theme, phase);
    let color = theme.color;
    element
        .bg(fill)
        .text_color(ink)
        .border_color(edge)
        .focus_visible(move |style| {
            style.border_color(color.surface_solid).shadow(vec![
                BoxShadow::new(px(0.0), px(0.0), color.text.into()).spread_radius(px(2.0)),
            ])
        })
}

/// A small button with text, outlined or filled with the accent.
#[derive(IntoElement)]
pub struct TextButton {
    id: ElementId,
    text: SharedString,
    focus: Option<FocusHandle>,
    primary: bool,
    large: bool,
    enabled: bool,
    description: Option<SharedString>,
    on_click: OnClick,
}

impl TextButton {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, on_click: OnClick) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            focus: None,
            primary: false,
            large: false,
            enabled: true,
            description: None,
            on_click,
        }
    }

    /// Lets the owner focus the button from code.
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Whether it is the one thing to do next, which gets the accent.
    pub fn primary(mut self, primary: bool) -> Self {
        self.primary = primary;
        self
    }

    /// For a window with little else in it.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// How high such a button is.
    pub fn large_height(theme: &Theme) -> Pixels {
        theme.metric.text_body * 1.6 + px(15.0)
    }

    /// What a screen reader says after the name.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A button that is not enabled stays in place and keeps the focus, but
    /// does nothing.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl RenderOnce for TextButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            text,
            focus,
            primary,
            large,
            enabled,
            description,
            on_click,
        } = self;
        let on_click = if enabled { on_click } else { nothing() };
        button(
            id,
            text.clone(),
            focus,
            on_click,
            window,
            cx,
            move |element, phase, theme| {
                let color = theme.color;
                let metric = theme.metric;
                let element = if large {
                    element
                        .h(Self::large_height(theme))
                        .min_w(px(200.0))
                        .px(px(16.0))
                        .text_size(metric.text_body)
                } else {
                    element
                        .h(metric.text_small * 2.0)
                        .px(px(8.0))
                        .text_size(metric.text_small)
                };
                let element = element
                    .when_some(description, |element, description| {
                        element.aria_description(description)
                    })
                    .whitespace_nowrap()
                    .child(text);
                if !enabled {
                    let border = if theme.high_contrast {
                        color.state_idle
                    } else {
                        color.control_border
                    };
                    element.border_color(border).text_color(color.state_idle)
                } else if primary {
                    accent_filled(element, phase, theme)
                } else {
                    element
                        .bg(feedback_fill(theme, phase))
                        .border_color(color.control_border)
                        .text_color(mix(
                            color.text_secondary,
                            color.on_control_hover,
                            phase.min(1.0),
                        ))
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Mode;
    use crate::theme::color::{contrast, hex};
    use crate::theme::input::{Accent, HighContrastColors, ThemeInput};

    #[test]
    fn text_on_the_accent_stays_readable_under_the_pointer() {
        for mode in [Mode::Light, Mode::Dark] {
            for base in [0x0078d4, 0xffb900, 0x4a51a8, 0xe81123, 0x000000, 0xffffff] {
                let theme = Theme::from_input(&ThemeInput {
                    mode,
                    accent: Accent::from_base(hex(base)),
                    ..ThemeInput::default()
                });
                for phase in [0.0, 0.5, 1.0, 2.0] {
                    let (fill, ink, _) = accent_look(&theme, phase);
                    assert!(contrast(ink, fill) >= 4.5, "{mode:?} {base:06x} {phase}");
                }
            }
        }
    }

    #[test]
    fn contrast_themes_only_turn_their_own_pair_around() {
        let palette = HighContrastColors::sample();
        let theme = Theme::from_input(&ThemeInput {
            high_contrast: Some(palette),
            ..ThemeInput::default()
        });
        let (light, dark) = (palette.highlight, palette.highlight_text);
        // Blending is not exact to the last bit.
        let is_close = |a: Rgba, b: Rgba| {
            [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
                .iter()
                .all(|(a, b)| (a - b).abs() < 1e-5)
        };
        for (phase, expected) in [
            (0.0, [light, dark, light]),
            (1.0, [dark, light, light]),
            (2.0, [dark, light, light]),
        ] {
            let (fill, ink, edge) = accent_look(&theme, phase);
            for (color, expected) in [fill, ink, edge].into_iter().zip(expected) {
                assert!(is_close(color, expected), "{phase}: {color:?}");
            }
        }
    }
}
