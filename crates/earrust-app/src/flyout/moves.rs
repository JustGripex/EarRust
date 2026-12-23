//! Follows apps from one output to another. Windows does not move a row: one
//! goes away and another appears, in either order and possibly seconds apart.

use std::time::{Duration, Instant};

use crate::engine::AppRef;

/// How long the other half of a move is waited for. Some apps only notice
/// after a while that their sound goes elsewhere now.
const PATIENCE: Duration = Duration::from_secs(10);

fn is_over(since: Instant, now: Instant) -> bool {
    now.saturating_duration_since(since) > PATIENCE
}

/// An app that the user has sent to an output.
pub struct Sent {
    from: AppRef,
    to: AppRef,
    /// Whether some of its sound went there already.
    was_there: bool,
    /// Whether there is nothing to show the user any more.
    is_done: bool,
    at: Instant,
}

impl Sent {
    /// `apps` are those on screen.
    pub fn new(from: AppRef, device: String, apps: &[AppRef], now: Instant) -> Self {
        let to = AppRef {
            device,
            app: from.app.clone(),
        };
        Self {
            was_there: apps.contains(&to),
            from,
            to,
            is_done: false,
            at: now,
        }
    }

    pub fn is_of(&self, app: &AppRef) -> bool {
        self.from.app == app.app
    }

    /// The user does not want to be taken to it any more.
    pub fn leave_alone(&mut self) {
        self.is_done = true;
    }

    pub fn is_over(&self, now: Instant) -> bool {
        is_over(self.at, now)
    }

    /// The app on its new output, once, as soon as there is something new to
    /// see.
    pub fn arrival(&mut self, apps: &[AppRef]) -> Option<AppRef> {
        let is_new = !self.was_there || !apps.contains(&self.from);
        if self.is_done || !is_new || !apps.contains(&self.to) {
            return None;
        }
        self.is_done = true;
        Some(self.to.clone())
    }
}

/// What can have the focus in the row of an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Volume,
    Route,
}

/// Where the focus is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    /// In the row of an app, even if that is just going away.
    App(AppRef, Stop),
    /// Its element has gone.
    Lost,
    /// The user has put it somewhere else.
    Elsewhere,
}

/// Passes the focus on to the row an app gets on its new output. Other apps
/// never get it: the next arrow key would change their volume.
#[derive(Default)]
pub struct FocusRelay {
    /// The row that had the focus when it went away, and when that was.
    waiting: Option<(AppRef, Stop, Instant)>,
}

impl FocusRelay {
    /// Called with every change of the `apps` on screen; `focus` is from just
    /// before. Returns where the focus belongs, if that is in one of them.
    pub fn next(
        &mut self,
        focus: Focus,
        apps: &[AppRef],
        sent: Option<&Sent>,
        now: Instant,
    ) -> Option<(AppRef, Stop)> {
        match focus {
            Focus::Elsewhere => self.waiting = None,
            Focus::Lost => {}
            Focus::App(app, stop) => {
                let since = match &self.waiting {
                    Some((waiting, _, since)) if *waiting == app => *since,
                    _ => now,
                };
                self.waiting = Some((app, stop, since));
            }
        }
        let (app, stop, since) = self.waiting.take()?;
        if is_over(since, now) {
            return None;
        }
        match successor(&app, apps, sent.filter(|sent| !sent.is_over(now))) {
            Some(next) => Some((next.clone(), stop)),
            None => {
                self.waiting = Some((app, stop, since));
                None
            }
        }
    }
}

/// The row that stands for `app` now.
fn successor<'a>(app: &AppRef, apps: &'a [AppRef], sent: Option<&Sent>) -> Option<&'a AppRef> {
    if let Some(same) = apps.iter().find(|other| *other == app) {
        return Some(same);
    }
    // If it is known where the app is going, it may still be on its way there
    // while other rows of it have nothing to do with that.
    let heading = sent
        .map(|sent| &sent.to)
        .filter(|to| to.app == app.app && *to != app);
    apps.iter()
        .find(|other| other.app == app.app && heading.is_none_or(|to| *other == to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(device: &str, app: &str) -> AppRef {
        AppRef {
            device: device.into(),
            app: app.into(),
        }
    }

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    const TOO_LONG: u64 = 10_001;

    #[test]
    fn an_app_arrives_with_the_first_sign_of_it_on_its_new_output() {
        let now = Instant::now();
        let (a, b, other) = (on("a", "steam"), on("b", "steam"), on("b", "edge"));
        let sent = |apps: &[AppRef]| Sent::new(a.clone(), "b".into(), apps, now);

        let before = [a.clone(), other.clone()];
        let mut fresh = sent(&before);
        assert_eq!(fresh.arrival(&before), None);
        assert_eq!(fresh.arrival(std::slice::from_ref(&other)), None, "gone");
        assert_eq!(fresh.arrival(&[a.clone(), b.clone()]), Some(b.clone()));
        assert_eq!(fresh.arrival(&[other, b.clone()]), None, "only once");

        // Where it has been all along it only arrives by leaving the old one.
        let mut joining = sent(&[a.clone(), b.clone()]);
        assert_eq!(joining.arrival(&[a.clone(), b.clone()]), None);
        assert_eq!(joining.arrival(std::slice::from_ref(&b)), Some(b.clone()));

        let mut unwanted = sent(&before);
        unwanted.leave_alone();
        assert_eq!(unwanted.arrival(std::slice::from_ref(&b)), None);

        // Bound to the output it is on: nothing moves.
        let mut staying = Sent::new(a.clone(), "a".into(), std::slice::from_ref(&a), now);
        assert_eq!(staying.arrival(std::slice::from_ref(&a)), None);

        assert!(!fresh.is_over(at(now, 9_999)));
        assert!(fresh.is_over(at(now, TOO_LONG)));
    }

    /// Runs through snapshots that begin with "steam" on "a" having the focus.
    /// Each is the time and what is on screen from then on. As in the real
    /// thing the focus is lost once its row has gone.
    fn run(snapshots: &[(u64, &[AppRef])], sent: Option<&Sent>) -> Vec<Option<AppRef>> {
        let start = Instant::now();
        let mut relay = FocusRelay::default();
        let mut focus = Focus::App(on("a", "steam"), Stop::Route);
        (snapshots.iter())
            .map(|(ms, apps)| {
                let next = relay.next(focus.clone(), apps, sent, at(start, *ms));
                focus = match &next {
                    Some((app, stop)) => Focus::App(app.clone(), *stop),
                    None => Focus::Lost,
                };
                next.map(|(app, stop)| {
                    assert_eq!(stop, Stop::Route);
                    app
                })
            })
            .collect()
    }

    #[test]
    fn the_focus_moves_along_in_whatever_order_a_move_arrives() {
        let (a, b, edge) = (on("a", "steam"), on("b", "steam"), on("a", "edge"));
        let (before, between) = (vec![a.clone(), edge.clone()], vec![edge.clone()]);
        let both = vec![a.clone(), edge.clone(), b.clone()];
        let after = vec![edge, b.clone()];
        let sent = Sent::new(a.clone(), "b".into(), &before, Instant::now());
        for sent in [None, Some(&sent)] {
            let at_once: [(u64, &[AppRef]); 2] = [(0, &before), (50, &after)];
            assert_eq!(run(&at_once, sent), [Some(a.clone()), Some(b.clone())]);
            // Gone first, and seconds later there again.
            let gap: [(u64, &[AppRef]); 4] = [
                (0, &before),
                (50, &between),
                (3000, &between),
                (6000, &after),
            ];
            assert_eq!(
                run(&gap, sent),
                [Some(a.clone()), None, None, Some(b.clone())]
            );
            // In both places for a while: it stays where it is until it cannot.
            let overlap: [(u64, &[AppRef]); 3] = [(0, &before), (50, &both), (6000, &after)];
            assert_eq!(
                run(&overlap, sent),
                [Some(a.clone()), Some(a.clone()), Some(b.clone())]
            );
        }
    }

    #[test]
    fn no_other_app_ever_gets_the_focus() {
        let (a, edge) = (on("a", "steam"), on("b", "edge"));
        let newcomers = [edge.clone(), on("c", "edge"), on("a", "edge")];
        let snapshots: [(u64, &[AppRef]); 3] = [
            (0, std::slice::from_ref(&a)),
            (50, &newcomers),
            (100, &newcomers),
        ];
        assert_eq!(run(&snapshots, None), [Some(a.clone()), None, None]);
        // One of the same app that is on another output for its own reasons is
        // not what the user has moved.
        let sent = Sent::new(a.clone(), "b".into(), &[], Instant::now());
        let (elsewhere, there) = ([on("c", "steam")], [on("c", "steam"), on("b", "steam")]);
        let snapshots: [(u64, &[AppRef]); 2] = [(0, &elsewhere), (50, &there)];
        assert_eq!(run(&snapshots, Some(&sent)), [None, Some(on("b", "steam"))]);
    }

    #[test]
    fn the_focus_is_not_taken_from_where_the_user_has_put_it() {
        let start = Instant::now();
        let (a, b) = (on("a", "steam"), on("b", "steam"));
        let mut relay = FocusRelay::default();
        let mut next = |focus, apps: &[AppRef], ms| relay.next(focus, apps, None, at(start, ms));
        let own = || Focus::App(a.clone(), Stop::Volume);
        assert_eq!(next(own(), &[], 0), None);
        assert_eq!(next(Focus::Elsewhere, &[], 100), None);
        assert_eq!(next(Focus::Lost, std::slice::from_ref(&b), 200), None);
        // Nor does it return after a long time. The row may take a moment to
        // go away, during which it still has the focus.
        assert_eq!(next(own(), &[], 1000), None);
        assert_eq!(next(own(), &[], 1200), None);
        let late = 1000 + TOO_LONG;
        assert_eq!(next(Focus::Lost, std::slice::from_ref(&b), late), None);
        // Next to it, nothing has been waiting.
        assert_eq!(next(Focus::Lost, &[a, b], late), None);
    }
}
