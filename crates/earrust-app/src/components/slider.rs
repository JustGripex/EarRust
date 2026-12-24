//! The volume slider. Its track doubles as a stereo peak meter: the filled
//! part lights up with the live level, left channel above right.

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
        size: SliderSize,
        value: f32,
        pointer: Point<Pixels>,
    ) -> (Self, Option<f32>) {
        let grip = pointer.x - thumb_center(area, size, value);
        let grabbed = grip.abs() <= size.thumb() / 2.0;
        let origin = if grabbed {
            value
        } else {
            value_at(area, size, pointer.x)
        };
        let drag = Self {
            start: pointer.x,
            grip: if grabbed { grip } else { px(0.0) },
            origin,
        };
        (drag, (!grabbed).then_some(origin))
    }

    fn value(&self, area: Bounds<Pixels>, size: SliderSize, pointer: Point<Pixels>) -> f32 {
        if pointer.x == self.start {
            // Not moved sideways, so not even rounded.
            self.origin
        } else {
            value_at(area, size, pointer.x - self.grip)
        }
    }
}

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    size: SliderSize,
    value: f32,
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
            muted,
            live,
            label,
            focus,
            target,
            list,
            on_change,
            on_commit,
        } = self;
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
                let (drag, jump) = Drag::begin(bounds.get(), size, value, event.position);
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
                if let Some(change) = change_for_key(name) {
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
            .aria_max_numeric_value(100.0)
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
                                        size,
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
    size: SliderSize,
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
                follow_pointer(area, look.size, drag, state, callbacks, window);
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
    size: SliderSize,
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
            let value = drag.value(area, size, event.position);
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
    let thumb_x = thumb_center(area, look.size, look.value);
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

    // The master slider is plain accent; rows rest dimmed and light up with sound.
    let resting = match look.size {
        SliderSize::Master => color.accent,
        SliderSize::Row => color.slider_fill,
    };
    let filled = bar(area.left(), thumb_x, top, thickness);
    window.paint_quad(
        fill(filled, mix(resting, color.slider_fill_muted, look.mute)).corner_radii(radius),
    );

    let thumb = Thumb {
        center: point(thumb_x, middle),
        diameter: look.size.thumb(),
        border: color.slider_thumb_border,
        dot: look.size.thumb() * 0.56 * look.dot,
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

fn thumb_center(area: Bounds<Pixels>, size: SliderSize, value: f32) -> Pixels {
    let thumb = size.thumb();
    area.left() + thumb / 2.0 + (area.size.width - thumb) * value.clamp(0.0, 1.0)
}

/// Slider value for a horizontal position, in whole percents.
fn value_at(area: Bounds<Pixels>, size: SliderSize, x: Pixels) -> f32 {
    let thumb = size.thumb();
    let travel = area.size.width - thumb;
    if travel <= px(0.0) {
        return 0.0;
    }
    whole_percent((x - area.left() - thumb / 2.0) / travel)
}

fn whole_percent(value: f32) -> f32 {
    (value.clamp(0.0, 1.0) * 100.0).round() / 100.0
}

fn change_for_key(key: &str) -> Option<Change> {
    Some(match key {
        "right" | "up" => Change::By(STEP),
        "left" | "down" => Change::By(-STEP),
        "pageup" => Change::By(LARGE_STEP),
        "pagedown" => Change::By(-LARGE_STEP),
        "home" => Change::To(0.0),
        "end" => Change::To(1.0),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Bounds<Pixels> {
        Bounds::new(point(px(10.0), px(0.0)), size(px(214.0), px(20.0)))
    }

    #[test]
    fn pointer_positions_map_to_values() {
        let at = |x: f32| value_at(area(), SliderSize::Row, px(x));
        assert_eq!(at(17.0), 0.0); // Center of the thumb at the left end.
        assert_eq!(at(117.0), 0.5);
        assert_eq!(at(217.0), 1.0);
        assert_eq!(at(-500.0), 0.0);
        assert_eq!(at(5000.0), 1.0);
    }

    #[test]
    fn a_collapsed_slider_does_not_divide_by_zero() {
        let empty = Bounds::new(point(px(0.0), px(0.0)), size(px(0.0), px(20.0)));
        assert_eq!(value_at(empty, SliderSize::Master, px(5.0)), 0.0);
    }

    #[test]
    fn keys_step_or_jump() {
        assert_eq!(change_for_key("right"), Some(Change::By(0.02)));
        assert_eq!(change_for_key("pagedown"), Some(Change::By(-0.10)));
        assert_eq!(change_for_key("home"), Some(Change::To(0.0)));
        assert_eq!(change_for_key("a"), None);
    }

    #[test]
    fn grabbing_the_thumb_off_center_changes_nothing() {
        // The thumb of 50 % spans 110 to 124.
        let at = |x: f32| point(px(x), px(10.0));
        for x in [111.0, 117.0, 123.0] {
            let (drag, jump) = Drag::begin(area(), SliderSize::Row, 0.503, at(x));
            assert_eq!(jump, None);
            assert_eq!(drag.value(area(), SliderSize::Row, at(x)), 0.503);
            // The thumb then follows by exactly as much as the pointer moves.
            assert_eq!(drag.value(area(), SliderSize::Row, at(x + 20.0)), 0.6);
            assert_eq!(drag.value(area(), SliderSize::Row, at(x - 20.0)), 0.4);
        }
    }

    #[test]
    fn pressing_the_track_jumps_there() {
        let press = point(px(157.0), px(10.0));
        let (drag, jump) = Drag::begin(area(), SliderSize::Row, 0.5, press);
        assert_eq!(jump, Some(0.7));
        assert_eq!(drag.value(area(), SliderSize::Row, press), 0.7);
    }

    #[test]
    fn a_release_says_whether_the_drag_has_changed_anything() {
        let target = Target::Device { device: "a".into() };
        let mut state = SliderState::new(target);
        assert_eq!(state.release(), None, "nothing was held");
        let drag = Drag::begin(area(), SliderSize::Master, 0.5, point(px(117.0), px(10.0))).0;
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
        state.grab(Drag::begin(area(), SliderSize::Master, 0.5, point(px(117.0), px(10.0))).0);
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
        state.drag = Some(Drag::begin(area(), SliderSize::Master, 0.5, press).0);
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
