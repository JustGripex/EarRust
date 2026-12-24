//! The parts the mixer page is drawn in. Meters move many times a second, and
//! gpui draws a view as a whole; so whatever has a rhythm of its own is a view
//! of its own, and everything else is taken over from the last frame.
//!
//! The state stays in [`FlyoutView`]. When that is notified all parts are
//! drawn again, as if there were none. Only what is known to concern a single
//! part, such as a level, may notify that part alone.

use std::time::Instant;

use earrust_core::Flow;
use gpui::{
    AnyElement, App, AppContext, Context, Empty, Entity, EntityId, IntoElement, ParentElement,
    Pixels, Render, StyleRefinement, Styled, WeakEntity, Window, div,
};

use super::FlyoutView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// The device on a card, i.e. what opens the list of devices.
    Trigger(Flow),
    Picker(Flow),
    /// Slider and mute button of a card.
    Controls(Flow),
    Numeral,
    Spectrum,
    /// What moves with the sound in the rows and the input card.
    Live,
    Section,
    /// The row of the app list that owns the pane.
    Row,
    /// What is unfolded under the row that owns the pane.
    Routes,
    Footer,
}

pub(super) struct Pane {
    view: WeakEntity<FlyoutView>,
    part: Part,
}

impl Pane {
    pub(super) fn new(part: Part, cx: &mut Context<FlyoutView>) -> Entity<Self> {
        let view = cx.weak_entity();
        cx.new(|_| Self { view, part })
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (part, pane) = (self.part, cx.entity_id());
        self.view
            .update(cx, |view, cx| view.part(part, pane, window, cx))
            .ok()
            .flatten()
            .unwrap_or_else(|| Empty.into_any_element())
    }
}

/// The parts that are always there. Rows have their own.
pub(super) struct Panes {
    pub(super) triggers: [Entity<Pane>; 2],
    pub(super) pickers: [Entity<Pane>; 2],
    pub(super) controls: [Entity<Pane>; 2],
    pub(super) numeral: Entity<Pane>,
    pub(super) spectrum: Entity<Pane>,
    pub(super) live: Entity<Pane>,
    pub(super) section: Entity<Pane>,
    pub(super) footer: Entity<Pane>,
}

impl Panes {
    pub(super) fn new(cx: &mut Context<FlyoutView>) -> Self {
        let mut both = |part: fn(Flow) -> Part| {
            [Flow::Output, Flow::Input].map(|flow| Pane::new(part(flow), cx))
        };
        Self {
            triggers: both(Part::Trigger),
            pickers: both(Part::Picker),
            controls: both(Part::Controls),
            numeral: Pane::new(Part::Numeral, cx),
            spectrum: Pane::new(Part::Spectrum, cx),
            live: Pane::new(Part::Live, cx),
            section: Pane::new(Part::Section, cx),
            footer: Pane::new(Part::Footer, cx),
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Entity<Pane>> {
        let pairs = [&self.triggers, &self.pickers, &self.controls];
        let singles = [
            &self.numeral,
            &self.spectrum,
            &self.live,
            &self.section,
            &self.footer,
        ];
        pairs.into_iter().flatten().chain(singles)
    }
}

/// Which of the two panes of a pair belongs to `flow`.
pub(super) fn of(panes: &[Entity<Pane>; 2], flow: Flow) -> &Entity<Pane> {
    let [output, input] = panes;
    match flow {
        Flow::Output => output,
        Flow::Input => input,
    }
}

/// Draws a part anew with the next frame.
pub(super) fn redraw(pane: &Entity<Pane>, cx: &mut App) {
    pane.update(cx, |_, cx| cx.notify());
}

/// A part that is as wide as there is space. Its content is laid out on its
/// own, and so has to ask for the full width itself.
pub(super) fn place(pane: &Entity<Pane>, height: Pixels, window: &Window) -> AnyElement {
    let style = StyleRefinement::default().flex_none().w_full().h(height);
    place_as(pane, style, window)
}

/// A part in a place of this style, which has to say how large it is.
pub(super) fn place_as(pane: &Entity<Pane>, style: StyleRefinement, window: &Window) -> AnyElement {
    if window.is_a11y_active() {
        // What gpui takes over from the last frame is missing in the tree that
        // screen readers get, so for them everything is always drawn.
        let mut frame = div();
        *frame.style() = style;
        return frame.child(pane.clone()).into_any_element();
    }
    pane.clone().cached(style).into_any_element()
}

impl FlyoutView {
    /// Content of a part; `None` if there is nothing to show any more.
    fn part(
        &self,
        part: Part,
        pane: EntityId,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        match part {
            Part::Trigger(flow) => self.trigger(flow, now, window, cx),
            Part::Picker(flow) => self.picker(flow, now, cx),
            Part::Controls(Flow::Output) => self.output_controls(cx),
            Part::Controls(Flow::Input) => self.input_controls(cx),
            Part::Numeral => self.numeral(cx),
            Part::Spectrum => self.spectrum(cx),
            Part::Live => Some(self.live(now, cx)),
            Part::Section => Some(self.section(cx).into_any_element()),
            Part::Row => self.row_content(pane, window, cx),
            Part::Routes => self.routes(pane, now, window, cx),
            Part::Footer => Some(self.footer(cx).into_any_element()),
        }
    }
}
