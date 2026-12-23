//! One choice out of a few, side by side; the marker slides to the new one.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ElementId, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::flyout::Layout;
use crate::motion;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};

/// Handler for the index of the newly picked option.
pub type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    label: SharedString,
    options: Vec<SharedString>,
    picked: usize,
    on_pick: OnPick,
}

impl Segmented {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = &'static str>,
        picked: usize,
        on_pick: OnPick,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: options.into_iter().map(SharedString::from).collect(),
            picked,
            on_pick,
        }
    }
}

/// The option an arrow key leads to.
fn step(key: &str, picked: usize, count: usize) -> Option<usize> {
    match key {
        "left" | "up" => picked.checked_sub(1),
        "right" | "down" => Some(picked + 1).filter(|next| *next < count),
        "home" => Some(0),
        "end" => count.checked_sub(1),
        _ => None,
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (color, metric) = (theme.color, theme.metric);
        let width = Layout::new(&theme).segment_width();
        let (picked, count) = (self.picked, self.options.len());
        let hovered = window.use_keyed_state(self.id.clone(), cx, |_, _| None::<usize>);
        let hovered_index = *hovered.read(cx);

        let marker = div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(width)
            .rounded(metric.radius_control - px(2.0))
            .bg(color.selection)
            .border_1()
            .border_color(color.control_border)
            .with_spring("marker", motion::value(picked as f32), move |marker, at| {
                marker.left(width * at)
            });
        let segments = self.options.into_iter().enumerate().map(|(index, option)| {
            let (on_pick, hovered) = (self.on_pick.clone(), hovered.clone());
            let is_hovered = hovered_index == Some(index);
            div()
                .id(index)
                .role(Role::RadioButton)
                .aria_label(option.clone())
                .aria_selected(index == picked)
                .relative()
                .w(width)
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .on_hover(move |is_over, _, cx| {
                    let is_over = *is_over;
                    hovered.update(cx, |state, cx| {
                        if is_over {
                            *state = Some(index);
                        } else if *state == Some(index) {
                            *state = None;
                        }
                        cx.notify();
                    });
                })
                .on_click(move |_, window, cx| on_pick(index, window, cx))
                .child(option)
                .with_spring(
                    // Not nested in the segment's own id, so it needs one too.
                    ("ink", index),
                    motion::feedback(match (index == picked, is_hovered) {
                        (true, _) => 1.0,
                        (false, true) => 0.6,
                        (false, false) => 0.0,
                    }),
                    move |segment, strength| {
                        // Partly picked while the marker passes; settles on
                        // colors that belong to the background behind them.
                        segment.text_color(mix(color.text_muted, color.on_selection, strength))
                    },
                )
        });

        let on_pick = self.on_pick.clone();
        div()
            .id(self.id)
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .tab_index(0)
            .flex_none()
            .h(metric.text_small + px(16.0))
            .p(px(2.0))
            .rounded(metric.radius_control)
            .bg(color.chip)
            .border_1()
            .border_color(color.control_border)
            .focus_visible(move |style| style.border_color(alpha(color.focus_ring, 1.0)))
            .text_size(metric.text_small)
            .whitespace_nowrap()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if let Some(next) = step(&event.keystroke.key, picked, count) {
                    cx.stop_propagation();
                    on_pick(next, window, cx);
                }
            })
            .child(
                div()
                    .relative()
                    .h_full()
                    .flex()
                    .child(marker)
                    .children(segments),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_stop_at_the_ends() {
        assert_eq!(step("right", 0, 3), Some(1));
        assert_eq!(step("right", 2, 3), None);
        assert_eq!(step("left", 0, 3), None);
        assert_eq!(step("left", 2, 3), Some(1));
        assert_eq!(step("end", 0, 3), Some(2));
        assert_eq!(step("x", 0, 3), None);
    }
}
