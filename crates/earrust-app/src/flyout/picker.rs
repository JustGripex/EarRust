//! State of a list of devices that opens in place: what is highlighted, which
//! row shows its options, and whether a click is meant for a row at all.
//!
//! Choosing a row changes the default device of the whole system, so an
//! accidental click must not get through; see [`super::pointer_guard`].

use std::time::{Duration, Instant};

use super::pointer_guard::Pointer;
use crate::motion::{Easing, Tween};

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

impl Step {
    pub fn for_key(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Previous),
            "down" => Some(Self::Next),
            "home" => Some(Self::First),
            "end" => Some(Self::Last),
            _ => None,
        }
    }
}

/// Closes whichever of these lists is open; there should never be more than
/// one. Returns whether there was any.
pub fn close_all<'a>(
    pickers: impl IntoIterator<Item = &'a mut Picker>,
    duration: Duration,
    now: Instant,
) -> bool {
    let mut any = false;
    for picker in pickers {
        any |= picker.is_open();
        picker.close(duration, now);
    }
    any
}

pub struct Picker {
    reveal: Tween,
    /// The ids in display order. Fixed when the list opens: rows trading
    /// places, because another device became the default, would do so right
    /// under the pointer.
    order: Vec<String>,
    highlighted: Option<String>,
    /// Rows that show their options, or are just folding them away.
    details: Vec<(String, Tween)>,
    pressed: Option<(String, Verdict)>,
}

impl Picker {
    pub fn new(now: Instant) -> Self {
        Self {
            reveal: Tween::at(0.0, now),
            order: Vec::new(),
            highlighted: None,
            details: Vec::new(),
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

    /// Opens a list of `devices` with the `current` one highlighted.
    pub fn open(
        &mut self,
        devices: &[&str],
        current: Option<&str>,
        duration: Duration,
        now: Instant,
    ) {
        self.order = devices.iter().map(|id| (*id).to_owned()).collect();
        self.reveal.animate_to(1.0, duration, Easing::Out, now);
        self.highlighted = current.map(str::to_owned);
        self.details.clear();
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

    /// Highlights a row unless the user has already gone to another one.
    pub fn suggest(&mut self, device: &str) {
        if self.highlighted.is_none() && self.order.iter().any(|id| id == device) {
            self.highlighted = Some(device.to_owned());
        }
    }

    /// The devices in the list, from top to bottom.
    pub fn order(&self) -> &[String] {
        &self.order
    }

    /// Moves the highlight; returns the index of the row it is on now.
    pub fn step(&mut self, step: Step) -> Option<usize> {
        let last = self.order.len().checked_sub(1)?;
        let current = self
            .order
            .iter()
            .position(|id| Some(id.as_str()) == self.highlighted());
        let index = match (step, current) {
            (Step::First, _) | (Step::Next | Step::Previous, None) => 0,
            (Step::Last, _) => last,
            (Step::Next, Some(index)) => (index + 1).min(last),
            (Step::Previous, Some(index)) => index.saturating_sub(1),
        };
        self.highlighted = Some(self.order[index].clone());
        Some(index)
    }

    /// Adopts the devices there are now: forgets those that are gone and adds
    /// new ones at the end.
    pub fn sync(&mut self, devices: &[&str]) {
        self.order.retain(|id| devices.contains(&id.as_str()));
        for id in devices {
            if !self.order.iter().any(|known| known == id) {
                self.order.push((*id).to_owned());
            }
        }
        self.details
            .retain(|(id, _)| devices.contains(&id.as_str()));
        if self
            .highlighted()
            .is_some_and(|highlighted| !devices.contains(&highlighted))
        {
            self.highlighted = self.order.first().cloned();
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

    /// The mouse is over a row; highlights it if it was moved there. Returns
    /// whether that changed anything.
    pub fn hover(&mut self, device: &str, pointer: Pointer) -> bool {
        if pointer != Pointer::Moved || self.highlighted() == Some(device) {
            return false;
        }
        self.highlighted = Some(device.to_owned());
        true
    }

    /// The button went down on a row.
    pub fn press(&mut self, device: &str, pointer: Pointer) {
        let verdict = match pointer {
            _ if !self.is_open() => Verdict::Ignore,
            Pointer::Stray => Verdict::Ignore,
            Pointer::Resting => Verdict::Close,
            Pointer::Moved => Verdict::Choose,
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
}

#[cfg(test)]
mod tests {
    use super::super::pointer_guard::{PointerGuard, ScreenPoint};
    use super::*;

    const RESIZE: Duration = Duration::from_millis(200);
    const DEVICES: [&str; 3] = ["a", "b", "c"];
    const HERE: ScreenPoint = (1000, 700);
    const THERE: ScreenPoint = (1010, 740);

    /// A list together with the guard that watches the mouse over it.
    struct Opened {
        picker: Picker,
        guard: PointerGuard,
        start: Instant,
    }

    impl Opened {
        /// Opened by a click at this position, or by keyboard.
        fn by(pointer: Option<ScreenPoint>) -> Self {
            let start = Instant::now();
            let mut picker = Picker::new(start);
            picker.open(&DEVICES, Some("a"), RESIZE, start);
            Self {
                picker,
                guard: PointerGuard::new(pointer, start),
                start,
            }
        }

        fn at(&self, ms: u64) -> Instant {
            self.start + Duration::from_millis(ms)
        }

        fn press(&mut self, device: &str, at: ScreenPoint, ms: u64) {
            let pointer = self.guard.judge(at, self.at(ms));
            self.picker.press(device, pointer);
        }

        fn click(&mut self, device: &str, at: ScreenPoint, ms: u64) -> Verdict {
            self.press(device, at, ms);
            self.picker.click(device)
        }

        fn hover(&mut self, device: &str, at: ScreenPoint, ms: u64) -> bool {
            let pointer = self.guard.judge(at, self.at(ms));
            self.picker.hover(device, pointer)
        }
    }

    #[test]
    fn the_second_click_of_a_double_click_does_nothing() {
        for ms in [0, 80, 249, 250, 400, 599] {
            let mut list = Opened::by(Some(HERE));
            let trembling = (HERE.0 + 3, HERE.1 - 2);
            assert_eq!(
                list.click("b", trembling, ms),
                Verdict::Ignore,
                "after {ms} ms"
            );
            assert!(list.picker.is_open());
        }
    }

    #[test]
    fn another_click_on_the_spot_closes_instead_of_choosing() {
        let mut list = Opened::by(Some(HERE));
        assert!(!list.hover("b", HERE, 900), "nor does it highlight");
        assert_eq!(list.click("b", HERE, 1000), Verdict::Close);
    }

    #[test]
    fn a_pointer_that_has_moved_chooses() {
        let mut list = Opened::by(Some(HERE));
        assert!(list.hover("b", THERE, 300));
        assert_eq!(list.picker.highlighted(), Some("b"));
        assert_eq!(list.click("b", THERE, 310), Verdict::Choose);
        assert_eq!(list.click("b", HERE, 400), Verdict::Choose);
    }

    #[test]
    fn nothing_can_be_chosen_while_the_list_opens() {
        let mut list = Opened::by(Some(HERE));
        assert!(!list.hover("b", THERE, 100));
        assert_eq!(list.click("b", THERE, 200), Verdict::Ignore);
        assert_eq!(list.click("b", HERE, 300), Verdict::Ignore);
    }

    #[test]
    fn down_and_up_have_to_be_on_the_same_row() {
        let mut list = Opened::by(Some(HERE));
        // Pressed before the list was there.
        assert_eq!(list.picker.click("b"), Verdict::Ignore);
        list.press("b", THERE, 400);
        assert_eq!(list.picker.click("c"), Verdict::Ignore);
        assert_eq!(list.picker.click("b"), Verdict::Ignore, "used up");
        // Pressed, but the list closed before the release.
        list.press("b", THERE, 500);
        let now = list.at(510);
        list.picker.close(RESIZE, now);
        assert_eq!(list.picker.click("b"), Verdict::Ignore);
        assert_eq!(list.click("b", THERE, 520), Verdict::Ignore);
        // Pressed while an earlier list was open.
        let mut list = Opened::by(Some(HERE));
        list.press("b", THERE, 600);
        let now = list.at(610);
        list.picker.open(&DEVICES, None, RESIZE, now);
        assert_eq!(list.picker.click("b"), Verdict::Ignore);
    }

    #[test]
    fn opened_by_keyboard_the_mouse_can_choose_anywhere() {
        let mut list = Opened::by(None);
        assert_eq!(list.click("b", HERE, 100), Verdict::Ignore);
        assert_eq!(list.click("b", HERE, 250), Verdict::Choose);
    }

    #[test]
    fn keys_move_the_highlight() {
        let mut picker = Opened::by(None).picker;
        for (step, expected) in [
            (Step::Previous, "a"),
            (Step::Next, "b"),
            (Step::Next, "c"),
            (Step::Next, "c"),
            (Step::First, "a"),
            (Step::Last, "c"),
            (Step::Previous, "b"),
        ] {
            let index = picker.step(step);
            assert_eq!(picker.highlighted(), Some(expected), "{step:?}");
            assert_eq!(index.map(|index| DEVICES[index]), Some(expected));
        }
        picker.sync(&["a", "c"]);
        assert_eq!(picker.highlighted(), Some("a"), "b is gone");
        picker.sync(&[]);
        assert_eq!(picker.step(Step::Next), None);
        assert_eq!(picker.highlighted(), None);
        picker.sync(&DEVICES);
        picker.step(Step::Next);
        assert_eq!(picker.highlighted(), Some("a"));
    }

    #[test]
    fn a_late_suggestion_does_not_take_the_highlight_away() {
        let mut picker = Picker::new(Instant::now());
        picker.open(&DEVICES, None, RESIZE, Instant::now());
        assert_eq!(picker.highlighted(), None);
        picker.suggest("missing");
        assert_eq!(picker.highlighted(), None);
        picker.suggest("b");
        assert_eq!(picker.highlighted(), Some("b"));
        picker.step(Step::Last);
        picker.suggest("b");
        assert_eq!(picker.highlighted(), Some("c"));
    }

    #[test]
    fn opening_one_list_after_closing_all_leaves_one_open() {
        let start = Instant::now();
        let mut pickers: Vec<_> = (0..3).map(|_| Picker::new(start)).collect();
        assert!(!close_all(&mut pickers, RESIZE, start), "none was open");
        for (index, was_open) in [(1, false), (0, true), (2, true)] {
            assert_eq!(close_all(&mut pickers, RESIZE, start), was_open);
            pickers[index].open(&DEVICES, None, RESIZE, start);
            let open: Vec<_> = pickers.iter().map(Picker::is_open).collect();
            assert_eq!(open.iter().filter(|open| **open).count(), 1);
            assert!(open[index]);
        }
        // The others fold away visibly, at the same pace.
        let middle = start + RESIZE / 2;
        close_all(&mut pickers, RESIZE, start + RESIZE);
        assert!(pickers[2].openness(start + RESIZE + RESIZE / 4) > 0.0);
        assert!(pickers[2].openness(middle) > 0.0);
        assert_eq!(pickers[2].openness(start + RESIZE * 2), 0.0);
    }

    #[test]
    fn rows_stay_where_they_are_until_the_list_opens_again() {
        let mut picker = Opened::by(None).picker;
        // Another default comes first from now on, and a new device appears.
        picker.sync(&["c", "a", "aa", "b"]);
        assert_eq!(picker.order(), ["a", "b", "c", "aa"]);
        picker.sync(&["c", "aa", "b"]);
        assert_eq!(picker.order(), ["b", "c", "aa"]);
        picker.open(&["c", "aa", "b"], Some("c"), RESIZE, Instant::now());
        assert_eq!(picker.order(), ["c", "aa", "b"]);
    }

    #[test]
    fn one_row_at_a_time_shows_its_options() {
        let Opened {
            mut picker, start, ..
        } = Opened::by(None);
        let at = |ms| start + Duration::from_millis(ms);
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
        picker.open(&DEVICES, None, RESIZE, at(1000));
        assert!(!picker.has_details("b"));
    }
}
