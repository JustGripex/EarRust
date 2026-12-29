//! The volume slider. Its track doubles as a stereo peak meter: the filled
//! part lights up with the live level, left channel above right.
//!
//! It ends at 100 %, or wherever [`Slider::max`] says: with the boost the
//! track goes on to 200 %, evenly, and a mark shows where 100 % is.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnimationExt, App, Bounds, DispatchPhase, ElementId, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, RenderOnce, Role, ScrollEvent, SharedString, SpringPlayback,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px, size,
};

use super::OnChange;
use super::live::{Lit, LiveSpot, Thumb};
use crate::engine::{Adjustment, Change, Target};
use crate::motion;
use crate::platform;
use crate::theme::Theme;
use crate::theme::color::{alpha, mix};
use crate::wheel::{self, ListScroll, WheelSteps};

/// Volume change per arrow key press.
const STEP: f32 = 0.02;
/// Change per Page Up/Down press.
const LARGE_STEP: f32 = 0.10;

/// The mark at 100 % on a track that goes on beyond it: how wide it is, and
/// how far it reaches above and below the track.
const MARK_WIDTH: Pixels = px(2.0);
const MARK_REACH: Pixels = px(3.0);

/// Handler for a volume that the user has changed, and not merely touched.
pub type OnCommit = Rc<dyn Fn(Adjustment, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderSize {
    /// The device volume.
    Master,
    /// One app in the list.
    Row,
}

impl SliderSize {
    fn height(self) -> Pixels {
        match self {
            Self::Master => px(28.0),
            Self::Row => px(20.0),
        }
    }

    fn thumb(self) -> Pixels {
        match self {
            Self::Master => px(20.0),
            Self::Row => px(14.0),
        }
    }
}

/// Interaction state kept between frames.
struct SliderState {
    /// What the slider controls. The device card keeps its slider when it
    /// switches to another device, but nothing begun on one may go on there.
    target: Target,
    /// Written while painting, read by event handlers.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    hovered: bool,
    drag: Option<Drag>,
    /// Whether the drag has changed the value so far.
    changed: bool,
    key: Option<HeldKey>,
    wheel: WheelSteps,
}

/// The key that changes the value and is down.
#[derive(Debug, PartialEq)]
struct HeldKey {
    name: String,
    /// Whether it has changed the value so far.
    changed: bool,
}

impl SliderState {
    fn new(target: Target) -> Self {
        Self {
            target,
            bounds: Rc::default(),
            hovered: false,
            drag: None,
            changed: false,
            key: None,
            wheel: WheelSteps::default(),
        }
    }

    fn grab(&mut self, drag: Drag) {
        self.drag = Some(drag);
        self.changed = false;
        self.key = None;
    }

    /// Lets go of the thumb. Returns whether the value was changed by the drag,
    /// or `None` if there was none.
    fn release(&mut self) -> Option<bool> {
        self.drag.take().map(|_| self.changed)
    }

    /// A key went down, or repeats itself. If there is another one already, it
    /// takes over from that, as the repeating does.
    fn press_key(&mut self, name: &str, repeats: bool, changed: bool) {
        // The same one cannot go down twice: that it came up went unseen.
        let before = (self.key.take()).filter(|key| repeats || key.name != name);
        self.key = Some(HeldKey {
            name: name.to_owned(),
            changed: changed || before.is_some_and(|key| key.changed),
        });
    }

    /// A key came up. Returns whether that ends a change of the value.
    fn release_key(&mut self, name: &str) -> bool {
        (self.key.take_if(|key| key.name == name)).is_some_and(|key| key.changed)
    }

    /// Without the keyboard nobody tells when the key comes up.
    fn follow_focus(&mut self, has_keyboard: bool) {
        if !has_keyboard {
            self.key = None;
        }
    }

    /// Ends whatever was going on if the slider now controls something else.
    fn retarget(&mut self, target: &Target) {
        if self.target != *target {
            self.target = target.clone();
            self.drag = None;
            self.key = None;
            self.wheel = WheelSteps::default();
        }
    }
}

/// The thumb in the user's hand.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    /// Where the pointer went down.
    start: Pixels,
    /// How far from the center of the thumb it holds it.
    grip: Pixels,
    /// The value the drag began with.
    origin: f32,
}

impl Drag {
    /// Grabbing the thumb anywhere leaves the value alone; pressing the track
    /// returns the value to jump to.
    fn begin(
        area: Bounds<Pixels>,
        scale: Scale,
        value: f32,
        pointer: Point<Pixels>,
    ) -> (Self, Option<f32>) {
        let grip = pointer.x - scale.thumb_center(area, value);
        let grabbed = grip.abs() <= scale.size.thumb() / 2.0;
        let origin = if grabbed {
            value
        } else {
            scale.value_at(area, pointer.x)
        };
        let drag = Self {
            start: pointer.x,
            grip: if grabbed { grip } else { px(0.0) },
            origin,
        };
        (drag, (!grabbed).then_some(origin))
    }

    fn value(&self, area: Bounds<Pixels>, scale: Scale, pointer: Point<Pixels>) -> f32 {
        if pointer.x == self.start {
            // Not moved sideways, so not even rounded.
            self.origin
        } else {
            scale.value_at(area, pointer.x - self.grip)
        }
    }
}

/// How values lie on the track: evenly, from nothing at the left end to `max`
/// at the right one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    size: SliderSize,
    /// The value at the right end: 1.0, or more where the boost allows it.
    max: f32,
}

impl Scale {
    /// A track without length would have no place for any value, so it
    /// reaches at least as far as 100 %.
    fn new(size: SliderSize, max: f32) -> Self {
        let max = if max.is_finite() { max.max(1.0) } else { 1.0 };
        Self { size, max }
    }

    fn thumb_center(self, area: Bounds<Pixels>, value: f32) -> Pixels {
        let thumb = self.size.thumb();
        let part = (value / self.max).clamp(0.0, 1.0);
        area.left() + thumb / 2.0 + (area.size.width - thumb) * part
    }

    /// Slider value for a horizontal position, in whole percents.
    fn value_at(self, area: Bounds<Pixels>, x: Pixels) -> f32 {
        let thumb = self.size.thumb();
        let travel = area.size.width - thumb;
        if travel <= px(0.0) {
            return 0.0;
        }
        let part = (x - area.left() - thumb / 2.0) / travel;
        ((part.clamp(0.0, 1.0) * self.max) * 100.0).round() / 100.0
    }

    /// Where 100 % is, if the track goes on beyond it.
    fn full_mark(self, area: Bounds<Pixels>) -> Option<Pixels> {
        (self.max > 1.0).then(|| self.thumb_center(area, 1.0))
    }
}

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    size: SliderSize,
    value: f32,
    max: f32,
    muted: bool,
    live: Option<Rc<LiveSpot>>,
    label: SharedString,
    focus: FocusHandle,
    target: Target,
    list: Option<Rc<ListScroll>>,
    on_change: OnChange,
    on_commit: Option<OnCommit>,
}

impl Slider {
    pub fn new(
        id: impl Into<ElementId>,
        size: SliderSize,
        value: f32,
        focus: FocusHandle,
        label: impl Into<SharedString>,
        target: Target,
        on_change: OnChange,
    ) -> Self {
        Self {
            id: id.into(),
            size,
            value,
            max: 1.0,
            muted: false,
            live: None,
            label: label.into(),
            focus,
            target,
            list: None,
            on_change,
            on_commit: None,
        }
    }

    /// To be told of every change that is complete: when the button is up again,
    /// and as a step, which others may follow, when a key is or after a notch of
    /// the wheel.
    pub fn on_commit(mut self, on_commit: OnCommit) -> Self {
        self.on_commit = Some(on_commit);
        self
    }

    /// The value at the right end of the track, 1.0 unless told otherwise.
    /// Whoever takes the changes has to stop there as well.
    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    /// Leaves the wheel to the surrounding list while that is scrolling.
    pub fn in_list(mut self, list: Rc<ListScroll>) -> Self {
        self.list = Some(list);
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Leaves everything from the light upwards to [`super::Live`], which finds
    /// the place in `spot`.
    pub fn live(mut self, spot: Rc<LiveSpot>) -> Self {
        self.live = Some(spot);
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            size,
            value,
            max,
            muted,
            live,
            label,
            focus,
            target,
            list,
            on_change,
            on_commit,
        } = self;
        let scale = Scale::new(size, max);
        let max = scale.max;
        let theme = *cx.global::<Theme>();
        let state = window.use_keyed_state(id.clone(), cx, |_, _| SliderState::new(target.clone()));
        let has_keyboard = focus.is_focused(window) && window.is_window_active();
        let (bounds, hovered, drag) = state.update(cx, |state, _| {
            state.retarget(&target);
            state.follow_focus(has_keyboard);
            (state.bounds.clone(), state.hovered, state.drag)
        });
        let dragging = drag.is_some();
        let focused = focus.is_focused(window) && window.last_input_was_keyboard();
        // Like the WinUI slider, the inner dot grows on hover and shrinks under the pointer.
        let dot = if dragging {
            0.82
        } else if hovered {
            1.18
        } else {
            1.0
        };

        let press = {
            let (state, bounds, on_change) = (state.clone(), bounds.clone(), on_change.clone());
            move |event: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
                let (drag, jump) = Drag::begin(bounds.get(), scale, value, event.position);
                state.update(cx, |state, cx| {
                    state.grab(drag);
                    cx.notify();
                });
                if let Some(value) = jump
                    && on_change(Change::To(value), window, cx)
                {
                    state.update(cx, |state, _| state.changed = true);
                }
            }
        };
        let wheel = {
            let (state, on_change, on_commit) =
                (state.clone(), on_change.clone(), on_commit.clone());
            move |event: &ScrollEvent, window: &mut Window, cx: &mut App| {
                if list
                    .as_ref()
                    .is_some_and(|list| list.owns(Instant::now(), event.position))
                {
                    return;
                }
                // The list underneath must not scroll at the same time.
                cx.stop_propagation();
                let notches = wheel::notches(event.delta, platform::wheel_lines());
                let step = state.update(cx, |state, _| {
                    // The hand on the thumb decides.
                    state.drag.is_none().then(|| state.wheel.push(notches))?
                });
                if let Some(delta) = step
                    && on_change(Change::By(delta), window, cx)
                    && let Some(on_commit) = &on_commit
                {
                    on_commit(Adjustment::Step, window, cx);
                }
            }
        };
        let key = {
            let (state, on_change) = (state.clone(), on_change.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let name = &event.keystroke.key;
                if let Some(change) = change_for_key(name, max) {
                    cx.stop_propagation();
                    let changed = on_change(change, window, cx);
                    state.update(cx, |state, _| {
                        state.press_key(name, event.is_held, changed);
                    });
                }
            }
        };
        // Whatever modifiers there are by now.
        let key_up = {
            let (state, on_commit) = (state.clone(), on_commit.clone());
            move |event: &KeyUpEvent, window: &mut Window, cx: &mut App| {
                if state.update(cx, |state, _| state.release_key(&event.keystroke.key))
                    && let Some(on_commit) = &on_commit
                {
                    on_commit(Adjustment::Step, window, cx);
                }
            }
        };
        // A tap can be over before the pointer is tracked, with the next frame.
        let tap = let_go(state.clone(), on_commit.clone());
        let hover = state.clone();
        let playback = if dragging {
            SpringPlayback::Completed
        } else {
            SpringPlayback::Running
        };

        div()
            .id(id)
            .role(Role::Slider)
            .aria_label(label)
            .aria_numeric_value(f64::from(value * 100.0).round())
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(f64::from(max * 100.0).round())
            .aria_numeric_value_step(f64::from(STEP * 100.0))
            .track_focus(&focus)
            .w_full()
            .h(size.height())
            .on_hover(move |hovered, _, cx| {
                hover.update(cx, |state, cx| {
                    state.hovered = *hovered;
                    cx.notify();
                });
            })
            .on_mouse_down(MouseButton::Left, press)
            .on_mouse_up(MouseButton::Left, move |_, window, cx| tap(window, cx))
            .on_scroll(wheel)
            .on_key_down(key)
            .on_key_up(key_up)
            .child(div().size_full().with_spring(
                "value",
                motion::value(value).playback(playback),
                move |element, value| {
                    element.child(div().size_full().with_spring(
                        "dot",
                        motion::feedback(dot),
                        move |element, dot| {
                            element.child(div().size_full().with_spring(
                                "mute",
                                motion::value(muted),
                                move |element, mute| {
                                    let look = Look {
                                        scale,
                                        value,
                                        dot,
                                        mute: mute.0.clamp(0.0, 1.0),
                                        focused,
                                    };
                                    element.child(track(
                                        look,
                                        theme,
                                        drag,
                                        bounds,
                                        live,
                                        state,
                                        Callbacks {
                                            on_change,
                                            on_commit,
                                        },
                                    ))
                                },
                            ))
                        },
                    ))
                },
            ))
    }
}

/// Everything the drawing depends on, after animation.
#[derive(Clone, Copy)]
struct Look {
    scale: Scale,
    value: f32,
    dot: f32,
    mute: f32,
    focused: bool,
}

struct Callbacks {
    on_change: OnChange,
    on_commit: Option<OnCommit>,
}

fn track(
    look: Look,
    theme: Theme,
    drag: Option<Drag>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    live: Option<Rc<LiveSpot>>,
    state: gpui::Entity<SliderState>,
    callbacks: Callbacks,
) -> impl IntoElement {
    canvas(
        move |area, _, _| bounds.set(area),
        move |area, (), window, _| {
            paint(area, &look, &theme, live.as_deref(), window);
            if let Some(drag) = drag {
                follow_pointer(area, look.scale, drag, state, callbacks, window);
            }
        },
    )
    .size_full()
}

/// Ends the drag, if there is one.
fn let_go(
    state: gpui::Entity<SliderState>,
    on_commit: Option<OnCommit>,
) -> impl Fn(&mut Window, &mut App) {
    move |window, cx| {
        let changed = state.update(cx, |state, cx| state.release().inspect(|_| cx.notify()));
        if changed == Some(true)
            && let Some(on_commit) = &on_commit
        {
            on_commit(Adjustment::Release, window, cx);
        }
    }
}

/// While dragging, the pointer is tracked wherever it goes.
fn follow_pointer(
    area: Bounds<Pixels>,
    scale: Scale,
    drag: Drag,
    state: gpui::Entity<SliderState>,
    callbacks: Callbacks,
    window: &mut Window,
) {
    let Callbacks {
        on_change,
        on_commit,
    } = callbacks;
    let release = Rc::new(let_go(state.clone(), on_commit));
    let lost = release.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        if event.pressed_button == Some(MouseButton::Left) {
            let value = drag.value(area, scale, event.position);
            if on_change(Change::To(value), window, cx) {
                state.update(cx, |state, _| state.changed = true);
            }
        } else {
            // The button was released where we could not see it.
            lost(window, cx);
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            release(window, cx);
        }
    });
}

fn paint(
    area: Bounds<Pixels>,
    look: &Look,
    theme: &Theme,
    live: Option<&LiveSpot>,
    window: &mut Window,
) {
    let color = &theme.color;
    let thickness = px(4.0);
    let radius = thickness / 2.0;
    let middle = window.pixel_snap(area.center().y);
    let top = middle - radius;
    let kind = look.scale.size;
    let thumb_x = look.scale.thumb_center(area, look.value);
    let bar = |left: Pixels, right: Pixels, top: Pixels, height: Pixels| {
        Bounds::new(point(left, top), size((right - left).max(px(0.0)), height))
    };

    window.paint_quad(
        fill(
            bar(area.left(), area.right(), top, thickness),
            color.slider_track,
        )
        .corner_radii(radius),
    );

    if let Some(full) = look.scale.full_mark(area) {
        // Two short pieces of track, above and below it, so that the fill and
        // the light pass between them. Under the thumb they are out of sight.
        let left = window.pixel_snap(full - MARK_WIDTH / 2.0);
        for mark_top in [top - MARK_REACH, top + thickness] {
            let mark = Bounds::new(point(left, mark_top), size(MARK_WIDTH, MARK_REACH));
            window.paint_quad(fill(mark, color.slider_track));
        }
    }

    // The master slider is plain accent; rows rest dimmed and light up with sound.
    let resting = match kind {
        SliderSize::Master => color.accent,
        SliderSize::Row => color.slider_fill,
    };
    let filled = bar(area.left(), thumb_x, top, thickness);
    window.paint_quad(
        fill(filled, mix(resting, color.slider_fill_muted, look.mute)).corner_radii(radius),
    );

    let thumb = Thumb {
        center: point(thumb_x, middle),
        diameter: kind.thumb(),
        border: color.slider_thumb_border,
        dot: kind.thumb() * 0.56 * look.dot,
        color: mix(color.slider_thumb, color.slider_fill_muted, look.mute),
    };
    match live {
        Some(live) => {
            let lit = Lit {
                origin: point(area.left(), top),
                thumb,
                mute: look.mute,
            };
            live.note_slider(lit, window);
        }
        None => thumb.paint(window),
    }

    if look.focused {
        // Tight above and below, where other content is close.
        let ring = Bounds::new(
            point(area.left() - px(4.0), area.top() + px(1.0)),
            size(area.size.width + px(8.0), area.size.height - px(2.0)),
        );
        window.paint_quad(gpui::quad(
            ring,
            px(5.0),
            alpha(color.focus_ring, 0.0),
            px(2.0),
            color.focus_ring,
            gpui::BorderStyle::Solid,
        ));
    }
}

/// `max` is the value at the right end of the track.
fn change_for_key(key: &str, max: f32) -> Option<Change> {
    Some(match key {
        "right" | "up" => Change::By(STEP),
        "left" | "down" => Change::By(-STEP),
        "pageup" => Change::By(LARGE_STEP),
        "pagedown" => Change::By(-LARGE_STEP),
        "home" => Change::To(0.0),
        "end" => Change::To(max),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Bounds<Pixels> {
        Bounds::new(point(px(10.0), px(0.0)), size(px(214.0), px(20.0)))
    }

    /// Ends at 100 %, as every slider does without the boost.
    const ROW: Scale = Scale {
        size: SliderSize::Row,
        max: 1.0,
    };
    const MASTER: Scale = Scale {
        size: SliderSize::Master,
        max: 1.0,
    };
    /// Goes on to 200 %.
    const BOOSTED: Scale = Scale {
        size: SliderSize::Row,
        max: 2.0,
    };

    #[test]
    fn pointer_positions_map_to_values() {
        let at = |x: f32| ROW.value_at(area(), px(x));
        assert_eq!(at(17.0), 0.0); // Center of the thumb at the left end.
        assert_eq!(at(117.0), 0.5);
        assert_eq!(at(217.0), 1.0);
        assert_eq!(at(-500.0), 0.0);
        assert_eq!(at(5000.0), 1.0);
    }

    #[test]
    fn a_boosted_track_is_even_from_nothing_to_twice_as_loud() {
        let at = |x: f32| BOOSTED.value_at(area(), px(x));
        assert_eq!(at(17.0), 0.0);
        assert_eq!(at(67.0), 0.5);
        assert_eq!(at(117.0), 1.0, "100 % is in the middle");
        assert_eq!(at(118.0), 1.01, "a pixel is a percent here");
        assert_eq!(at(167.0), 1.5);
        assert_eq!(at(217.0), 2.0);
        assert_eq!(at(-500.0), 0.0);
        assert_eq!(at(5000.0), 2.0);
        // And the thumb is where the pointer has put it.
        for (value, x) in [(0.0, 17.0), (0.5, 67.0), (1.0, 117.0), (2.0, 217.0)] {
            assert_eq!(BOOSTED.thumb_center(area(), value), px(x), "{value}");
        }
        assert_eq!(BOOSTED.thumb_center(area(), 2.6), px(217.0));
        assert_eq!(ROW.thumb_center(area(), 1.6), px(217.0), "never beyond");
    }

    #[test]
    fn only_a_track_that_goes_beyond_full_has_a_mark_there() {
        assert_eq!(ROW.full_mark(area()), None);
        assert_eq!(MASTER.full_mark(area()), None);
        assert_eq!(BOOSTED.full_mark(area()), Some(px(117.0)));
        let master = Scale {
            size: SliderSize::Master,
            max: 2.0,
        };
        // Where the middle of the thumb is at 100 %.
        assert_eq!(master.full_mark(area()), Some(px(117.0)));
        assert_eq!(
            master.full_mark(area()),
            Some(master.thumb_center(area(), 1.0))
        );
    }

    #[test]
    fn a_collapsed_slider_does_not_divide_by_zero() {
        let empty = Bounds::new(point(px(0.0), px(0.0)), size(px(0.0), px(20.0)));
        assert_eq!(MASTER.value_at(empty, px(5.0)), 0.0);
        assert_eq!(BOOSTED.value_at(empty, px(5.0)), 0.0);
    }

    #[test]
    fn keys_step_or_jump() {
        assert_eq!(change_for_key("right", 1.0), Some(Change::By(0.02)));
        assert_eq!(change_for_key("pagedown", 1.0), Some(Change::By(-0.10)));
        assert_eq!(change_for_key("home", 1.0), Some(Change::To(0.0)));
        assert_eq!(change_for_key("end", 1.0), Some(Change::To(1.0)));
        assert_eq!(change_for_key("a", 1.0), None);
        // Only the end is somewhere else with the boost.
        assert_eq!(change_for_key("end", 2.0), Some(Change::To(2.0)));
        assert_eq!(change_for_key("home", 2.0), Some(Change::To(0.0)));
        assert_eq!(change_for_key("right", 2.0), Some(Change::By(0.02)));
    }

    #[test]
    fn the_end_of_the_track_is_never_before_full() {
        let end = |max| Scale::new(SliderSize::Row, max).max;
        assert_eq!(end(1.0), 1.0);
        assert_eq!(end(2.0), 2.0);
        for nonsense in [0.0, -1.0, 0.5, f32::NAN, f32::INFINITY] {
            assert_eq!(end(nonsense), 1.0, "{nonsense}");
        }
    }

    #[test]
    fn a_drag_on_a_boosted_track_follows_the_pointer_too() {
        // The thumb of 100 % spans 110 to 124 there.
        let at = |x: f32| point(px(x), px(10.0));
        let (drag, jump) = Drag::begin(area(), BOOSTED, 1.003, at(121.0));
        assert_eq!(jump, None);
        assert_eq!(drag.value(area(), BOOSTED, at(121.0)), 1.003);
        assert_eq!(drag.value(area(), BOOSTED, at(141.0)), 1.2);
        assert_eq!(drag.value(area(), BOOSTED, at(101.0)), 0.8);
        assert_eq!(drag.value(area(), BOOSTED, at(900.0)), 2.0);
        // A press on the track beyond the mark jumps above 100 %.
        let (_, jump) = Drag::begin(area(), BOOSTED, 0.5, at(167.0));
        assert_eq!(jump, Some(1.5));
    }

    #[test]
    fn grabbing_the_thumb_off_center_changes_nothing() {
        // The thumb of 50 % spans 110 to 124.
        let at = |x: f32| point(px(x), px(10.0));
        for x in [111.0, 117.0, 123.0] {
            let (drag, jump) = Drag::begin(area(), ROW, 0.503, at(x));
            assert_eq!(jump, None);
            assert_eq!(drag.value(area(), ROW, at(x)), 0.503);
            // The thumb then follows by exactly as much as the pointer moves.
            assert_eq!(drag.value(area(), ROW, at(x + 20.0)), 0.6);
            assert_eq!(drag.value(area(), ROW, at(x - 20.0)), 0.4);
        }
    }

    #[test]
    fn pressing_the_track_jumps_there() {
        let press = point(px(157.0), px(10.0));
        let (drag, jump) = Drag::begin(area(), ROW, 0.5, press);
        assert_eq!(jump, Some(0.7));
        assert_eq!(drag.value(area(), ROW, press), 0.7);
    }

    #[test]
    fn a_release_says_whether_the_drag_has_changed_anything() {
        let target = Target::Device { device: "a".into() };
        let mut state = SliderState::new(target);
        assert_eq!(state.release(), None, "nothing was held");
        let drag = Drag::begin(area(), MASTER, 0.5, point(px(117.0), px(10.0))).0;
        state.grab(drag);
        assert_eq!(state.release(), Some(false), "a click on the thumb");
        state.grab(drag);
        state.changed = true;
        assert_eq!(state.release(), Some(true));
        assert_eq!(state.release(), None, "only once");
        state.grab(drag);
        assert_eq!(state.release(), Some(false), "each drag starts over");
    }

    fn slider() -> SliderState {
        SliderState::new(Target::Device { device: "a".into() })
    }

    #[test]
    fn a_held_key_is_reported_once_when_it_comes_up() {
        // Windows waits before it repeats a key, by half a second or so.
        let repeats = (0..40).map(|index| 500 + index * 33);
        let mut state = slider();
        let mut reported = Vec::new();
        for ms in 0..2500 {
            if ms == 0 || repeats.clone().any(|at| at == ms) {
                // At the end of the track there is nothing left to change.
                state.press_key("right", ms > 0, ms < 1000);
            }
            if ms == 2000 && state.release_key("right") {
                reported.push(ms);
            }
        }
        assert_eq!(reported, [2000]);
        assert!(!state.release_key("right"), "only once");
    }

    #[test]
    fn a_key_that_changes_nothing_is_silent() {
        let mut state = slider();
        for name in ["right", "end", "pageup"] {
            state.press_key(name, false, false);
            state.press_key(name, true, false);
            assert!(!state.release_key(name), "{name}");
        }
        assert!(!state.release_key("left"), "it went down somewhere else");
    }

    #[test]
    fn of_several_keys_the_last_one_counts() {
        let mut state = slider();
        state.press_key("right", false, true);
        state.press_key("end", false, false);
        assert!(!state.release_key("right"), "the other one is still down");
        assert!(state.release_key("end"), "about both");
        assert_eq!(state.key, None);
    }

    #[test]
    fn a_key_whose_end_goes_unseen_leaves_nothing_behind() {
        let mut state = slider();
        state.press_key("right", false, true);
        state.follow_focus(true);
        assert!(state.key.is_some(), "it is still there");
        // The focus moves on, and the key comes up elsewhere.
        state.follow_focus(false);
        assert_eq!(state.key, None);
        state.follow_focus(true);
        assert!(!state.release_key("right"));

        // Nor does another device or the mouse take it over.
        state.press_key("right", false, true);
        state.retarget(&Target::Device { device: "b".into() });
        assert!(!state.release_key("right"));
        state.press_key("right", false, true);
        state.grab(Drag::begin(area(), MASTER, 0.5, point(px(117.0), px(10.0))).0);
        assert!(!state.release_key("right"));

        // Pressed again, it starts over.
        state.press_key("right", false, true);
        state.press_key("right", false, false);
        assert!(!state.release_key("right"));
    }

    #[test]
    fn a_drag_ends_when_the_target_changes() {
        let device = |id: &str| Target::Device { device: id.into() };
        let mut state = SliderState::new(device("a"));
        let press = point(px(157.0), px(10.0));
        state.drag = Some(Drag::begin(area(), MASTER, 0.5, press).0);
        state.wheel.push(0.3);
        state.retarget(&device("a"));
        assert!(state.drag.is_some(), "the same device goes on");
        state.retarget(&device("b"));
        assert_eq!(state.drag, None);
        assert_eq!(state.wheel, WheelSteps::default());
        state.retarget(&device("a"));
        assert_eq!(state.drag, None, "coming back does not resume it");
    }
}
