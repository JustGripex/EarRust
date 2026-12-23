//! State of a list of devices that opens in place: what is highlighted, which
//! row shows its options, and whether a click is meant for a row at all.
//!
//! Choosing a row changes the default device of the whole system, so an
//! accidental click must not get through. The flyout grows upward when a list
//! opens, which puts a row right under a pointer that has just clicked the
//! button. Hence a row only responds to a pointer that has moved since.

use std::time::{Duration, Instant};

use crate::motion::{Easing, Tween};

/// A position on the screen in physical pixels. Positions in the window are of
/// no use here, since the window moves while the list opens.
pub type ScreenPoint = (i32, i32);

/// Until then the list is still moving and nobody can aim at a row.
const SETTLE: Duration = Duration::from_millis(250);
/// Longer than any sensible double-click. A click later than that at the
/// very same spot is meant for the button that used to be there.
const DOUBLE_CLICK: Duration = Duration::from_millis(600);
/// Less than this is a trembling hand rather than a move.
const MOVED: i32 = 5;

/// What to do about a click on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Choose,
    /// The user clicked the button once more to close the list.
    Close,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
    First,
    Last,
}

pub struct Picker {
    reveal: Tween,
    highlighted: Option<String>,
    /// Rows that show their options, or are just folding them away.
    details: Vec<(String, Tween)>,
    opened: Instant,
    /// Where the pointer was when it opened the list, until it moves away.
    anchor: Option<ScreenPoint>,
    pressed: Option<(String, Verdict)>,
}

impl Picker {
    pub fn new(now: Instant) -> Self {
        Self {
            reveal: Tween::at(0.0, now),
            highlighted: None,
            details: Vec::new(),
            opened: now,
            anchor: None,
            pressed: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.reveal.target() == 1.0
    }

    /// 0 closed, 1 fully open.
    pub fn openness(&self, now: Instant) -> f32 {
        self.reveal.value(now)
    }

    /// Opens with the `current` device highlighted. `pointer` is where the
    /// mouse is if it did this.
    pub fn open(
        &mut self,
        current: Option<&str>,
        pointer: Option<ScreenPoint>,
        duration: Duration,
        now: Instant,
    ) {
        self.reveal.animate_to(1.0, duration, Easing::Out, now);
        self.highlighted = current.map(str::to_owned);
        self.details.clear();
        self.opened = now;
        self.anchor = pointer;
        self.pressed = None;
    }

    pub fn close(&mut self, duration: Duration, now: Instant) {
        if self.is_open() {
            self.reveal.animate_to(0.0, duration, Easing::Out, now);
            self.pressed = None;
        }
    }

    pub fn highlighted(&self) -> Option<&str> {
        self.highlighted.as_deref()
    }

    /// Moves the highlight through `devices`, the ids in display order.
    pub fn step(&mut self, devices: &[&str], step: Step) {
        let Some(last) = devices.len().checked_sub(1) else {
            return;
        };
        let current = devices
            .iter()
            .position(|id| Some(*id) == self.highlighted());
        let index = match (step, current) {
            (Step::First, _) | (Step::Next | Step::Previous, None) => 0,
            (Step::Last, _) => last,
            (Step::Next, Some(index)) => (index + 1).min(last),
            (Step::Previous, Some(index)) => index.saturating_sub(1),
        };
        self.highlighted = Some(devices[index].to_owned());
    }

    /// Forgets devices that are gone.
    pub fn retain(&mut self, devices: &[&str]) {
        self.details
            .retain(|(id, _)| devices.contains(&id.as_str()));
        if self
            .highlighted()
            .is_some_and(|highlighted| !devices.contains(&highlighted))
        {
            self.highlighted = devices.first().map(|id| (*id).to_owned());
        }
    }

    pub fn has_details(&self, device: &str) -> bool {
        self.details
            .iter()
            .any(|(id, shown)| id == device && shown.target() == 1.0)
    }

    /// Shows or hides the options of a row; only one row shows them at a time.
    pub fn show_details(&mut self, device: &str, show: bool, duration: Duration, now: Instant) {
        for (id, shown) in &mut self.details {
            if (id != device || !show) && shown.target() == 1.0 {
                shown.animate_to(0.0, duration, Easing::Out, now);
            }
        }
        if show && !self.has_details(device) {
            let position = self.details.iter().position(|(id, _)| id == device);
            let mut shown =
                position.map_or(Tween::at(0.0, now), |index| self.details.remove(index).1);
            shown.animate_to(1.0, duration, Easing::Out, now);
            self.details.push((device.to_owned(), shown));
        }
    }

    /// How far the options of a row are unfolded, 0–1.
    pub fn details(&self, device: &str, now: Instant) -> f32 {
        self.details
            .iter()
            .find(|(id, _)| id == device)
            .map_or(0.0, |(_, shown)| shown.value(now))
    }

    /// Combined height of all options in units of one.
    pub fn details_extent(&self, now: Instant) -> f32 {
        self.details.iter().map(|(_, shown)| shown.value(now)).sum()
    }

    /// Returns whether anything is moving.
    pub fn settle(&mut self, now: Instant) -> bool {
        self.details
            .retain(|(_, shown)| shown.target() == 1.0 || shown.is_running(now));
        self.reveal.is_running(now) || self.details.iter().any(|(_, shown)| shown.is_running(now))
    }

    /// The pointer moved over a row; highlights it if it really did.
    pub fn hover(&mut self, device: &str, pointer: ScreenPoint, now: Instant) -> bool {
        if !self.has_moved(pointer, now) || self.highlighted() == Some(device) {
            return false;
        }
        self.highlighted = Some(device.to_owned());
        true
    }

    /// The button went down on a row.
    pub fn press(&mut self, device: &str, pointer: ScreenPoint, now: Instant) {
        let age = now.saturating_duration_since(self.opened);
        let verdict = if !self.is_open() || age < SETTLE {
            Verdict::Ignore
        } else if self.has_moved(pointer, now) {
            Verdict::Choose
        } else if age < DOUBLE_CLICK {
            Verdict::Ignore
        } else {
            Verdict::Close
        };
        self.pressed = Some((device.to_owned(), verdict));
    }

    /// The button went up on a row. Counts only if it went down there too.
    pub fn click(&mut self, device: &str) -> Verdict {
        match self.pressed.take() {
            Some((id, verdict)) if id == device && self.is_open() => verdict,
            _ => Verdict::Ignore,
        }
    }

    fn has_moved(&mut self, pointer: ScreenPoint, now: Instant) -> bool {
        if now.saturating_duration_since(self.opened) < SETTLE {
            // The window is moving; positions are not reliable yet.
            return false;
        }
        if let Some(anchor) = self.anchor {
            let far = |a: i32, b: i32| a.abs_diff(b) >= MOVED.unsigned_abs();
            if !far(anchor.0, pointer.0) && !far(anchor.1, pointer.1) {
                return false;
            }
            self.anchor = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESIZE: Duration = Duration::from_millis(200);
    const HERE: ScreenPoint = (1000, 700);
    const THERE: ScreenPoint = (1010, 740);

    /// Milliseconds after the list was opened by a click at `HERE`.
    fn opened() -> (Picker, impl Fn(u64) -> Instant) {
        let start = Instant::now();
        let mut picker = Picker::new(start);
        picker.open(Some("a"), Some(HERE), RESIZE, start);
        (picker, move |ms| start + Duration::from_millis(ms))
    }

    fn click(picker: &mut Picker, device: &str, pointer: ScreenPoint, now: Instant) -> Verdict {
        picker.press(device, pointer, now);
        picker.click(device)
    }

    #[test]
    fn the_second_click_of_a_double_click_does_nothing() {
        for ms in [0, 80, 249, 250, 400, 599] {
            let (mut picker, at) = opened();
            let trembling = (HERE.0 + 3, HERE.1 - 2);
            assert_eq!(
                click(&mut picker, "b", trembling, at(ms)),
                Verdict::Ignore,
                "after {ms} ms"
            );
            assert!(picker.is_open());
        }
    }

    #[test]
    fn another_click_on_the_spot_closes_instead_of_choosing() {
        let (mut picker, at) = opened();
        assert!(!picker.hover("b", HERE, at(900)), "nor does it highlight");
        assert_eq!(click(&mut picker, "b", HERE, at(1000)), Verdict::Close);
    }

    #[test]
    fn a_pointer_that_has_moved_chooses() {
        let (mut picker, at) = opened();
        assert!(picker.hover("b", THERE, at(300)));
        assert_eq!(picker.highlighted(), Some("b"));
        assert_eq!(click(&mut picker, "b", THERE, at(310)), Verdict::Choose);
        // Coming back to where it all began is a move as well.
        assert_eq!(click(&mut picker, "b", HERE, at(400)), Verdict::Choose);
    }

    /// While the list opens, positions are off by however far the window has
    /// moved since the message was sent.
    #[test]
    fn positions_do_not_count_while_the_list_opens() {
        let (mut picker, at) = opened();
        assert!(!picker.hover("b", THERE, at(100)));
        assert_eq!(click(&mut picker, "b", THERE, at(200)), Verdict::Ignore);
        assert_eq!(click(&mut picker, "b", HERE, at(300)), Verdict::Ignore);
    }

    #[test]
    fn down_and_up_have_to_be_on_the_same_row() {
        let (mut picker, at) = opened();
        // Pressed before the list was there.
        assert_eq!(picker.click("b"), Verdict::Ignore);
        picker.press("b", THERE, at(400));
        assert_eq!(picker.click("c"), Verdict::Ignore);
        assert_eq!(picker.click("b"), Verdict::Ignore, "used up");
        // Pressed, but the list closed before the release.
        picker.press("b", THERE, at(500));
        picker.close(RESIZE, at(510));
        assert_eq!(picker.click("b"), Verdict::Ignore);
        assert_eq!(click(&mut picker, "b", THERE, at(520)), Verdict::Ignore);
        // Pressed while an earlier list was open.
        let mut picker = opened().0;
        picker.press("b", THERE, at(600));
        picker.open(None, None, RESIZE, at(610));
        assert_eq!(picker.click("b"), Verdict::Ignore);
    }

    #[test]
    fn opened_by_keyboard_the_mouse_can_choose_anywhere() {
        let start = Instant::now();
        let mut picker = Picker::new(start);
        picker.open(Some("a"), None, RESIZE, start);
        assert_eq!(
            click(&mut picker, "b", HERE, start + Duration::from_millis(100)),
            Verdict::Ignore
        );
        assert_eq!(
            click(&mut picker, "b", HERE, start + SETTLE),
            Verdict::Choose
        );
    }

    #[test]
    fn keys_move_the_highlight() {
        let (mut picker, _) = opened();
        let devices = ["a", "b", "c"];
        for (step, expected) in [
            (Step::Previous, "a"),
            (Step::Next, "b"),
            (Step::Next, "c"),
            (Step::Next, "c"),
            (Step::First, "a"),
            (Step::Last, "c"),
            (Step::Previous, "b"),
        ] {
            picker.step(&devices, step);
            assert_eq!(picker.highlighted(), Some(expected), "{step:?}");
        }
        picker.retain(&["a", "c"]);
        assert_eq!(picker.highlighted(), Some("a"), "b is gone");
        picker.retain(&[]);
        picker.step(&[], Step::Next);
        assert_eq!(picker.highlighted(), None);
        picker.step(&devices, Step::Next);
        assert_eq!(picker.highlighted(), Some("a"));
    }

    #[test]
    fn one_row_at_a_time_shows_its_options() {
        let (mut picker, at) = opened();
        picker.show_details("a", true, RESIZE, at(300));
        assert!(picker.has_details("a"));
        assert_eq!(picker.details_extent(at(500)), 1.0);
        picker.show_details("b", true, RESIZE, at(500));
        assert!(picker.has_details("b") && !picker.has_details("a"));
        assert!(picker.settle(at(600)));
        assert!(picker.details("a", at(600)) > 0.0, "folds away visibly");
        assert!(!picker.settle(at(700)));
        assert_eq!(picker.details("a", at(700)), 0.0);
        picker.show_details("b", false, Duration::ZERO, at(800));
        assert_eq!(picker.details_extent(at(800)), 0.0);
        // Opening again starts without any.
        picker.show_details("b", true, RESIZE, at(900));
        picker.open(None, None, RESIZE, at(1000));
        assert!(!picker.has_details("b"));
    }
}
