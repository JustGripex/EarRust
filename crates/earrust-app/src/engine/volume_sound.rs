//! The sound that tells how loud the output is now, as the volume slider of
//! Windows makes it. It comes once the user is done, so that what is heard is
//! the volume that stays.

use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, Global};

use super::bridge::Source;
use crate::platform;
use crate::preferences::Preferences;

/// Notches of a wheel and taps on a key follow each other faster than this,
/// unless they are meant one by one.
const PAUSE: Duration = Duration::from_millis(200);

/// How the user has changed a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjustment {
    /// By a notch of the wheel, or with a key that is up again now. More may
    /// follow, and nothing tells the last. Each sound would cut off the one
    /// before.
    Step,
    /// With the button of the mouse, which is up again now.
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Play,
    /// Look again after this time.
    Wait(Duration),
    /// There is nothing left to do.
    Rest,
}

/// When the sound is due.
#[derive(Debug, Default)]
struct Settle {
    due: Option<Instant>,
}

impl Settle {
    /// Whatever was still to be played is replaced: only the last volume counts.
    fn adjusted(&mut self, adjustment: Adjustment, now: Instant) {
        self.due = Some(match adjustment {
            Adjustment::Step => now + PAUSE,
            Adjustment::Release => now,
        });
    }

    fn next(&mut self, now: Instant) -> Next {
        match self.due {
            None => Next::Rest,
            Some(due) if now < due => Next::Wait(due - now),
            Some(_) => {
                self.due = None;
                Next::Play
            }
        }
    }
}

/// What makes the sound, if there is to be one. Never while only trying things
/// out: those devices are not there, or were not changed.
fn player(source: Source, is_wanted: bool) -> Option<fn()> {
    (is_wanted && source == Source::System).then_some(platform::play_volume_feedback)
}

pub struct VolumeSound {
    source: Source,
    preferences: Entity<Preferences>,
    settle: Settle,
    /// Whether a timer is running. One is enough, however many steps there are.
    is_waiting: bool,
}

/// Makes the entity reachable from the tray icon and from the flyout.
pub struct VolumeSoundHandle(pub Entity<VolumeSound>);

impl Global for VolumeSoundHandle {}

impl VolumeSound {
    pub fn new(source: Source, preferences: Entity<Preferences>) -> Self {
        Self {
            source,
            preferences,
            settle: Settle::default(),
            is_waiting: false,
        }
    }

    /// To be called when the user has changed the volume of the output, and
    /// only if it is another one now.
    pub fn follow(adjustment: Adjustment, cx: &mut App) {
        let sound = cx.global::<VolumeSoundHandle>().0.clone();
        sound.update(cx, |sound, cx| sound.adjusted(adjustment, cx));
    }

    fn player(&self, cx: &App) -> Option<fn()> {
        let settings = self.preferences.read(cx).settings();
        player(self.source, settings.volume_sound)
    }

    fn adjusted(&mut self, adjustment: Adjustment, cx: &mut Context<Self>) {
        if self.player(cx).is_none() {
            return;
        }
        self.settle.adjusted(adjustment, Instant::now());
        let Some(mut pause) = self.proceed(cx) else {
            return;
        };
        if std::mem::replace(&mut self.is_waiting, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(pause).await;
                let next = this.update(cx, |this, cx| {
                    let next = this.proceed(cx);
                    this.is_waiting = next.is_some();
                    next
                });
                match next {
                    Ok(Some(next)) => pause = next,
                    _ => return,
                }
            }
        })
        .detach();
    }

    /// Plays the sound if it is due. Returns how long to wait if it is not yet.
    fn proceed(&mut self, cx: &App) -> Option<Duration> {
        match self.settle.next(Instant::now()) {
            Next::Wait(pause) => Some(pause),
            Next::Rest => None,
            Next::Play => {
                // The setting may have been changed in the meantime.
                if let Some(play) = self.player(cx) {
                    // Looks up and opens a file before it returns.
                    cx.background_executor()
                        .spawn(async move { play() })
                        .detach();
                }
                None
            }
        }
    }
}

/// None of these tests may call a player: it would be heard.
#[cfg(test)]
mod tests {
    use super::Adjustment::{Release, Step};
    use super::*;

    /// Makes the adjustments (after so many milliseconds) and looks as often as
    /// the timer does. Returns when the sound was played.
    fn played(adjustments: &[(u64, Adjustment)]) -> Vec<u64> {
        let start = Instant::now();
        let mut settle = Settle::default();
        let mut played = Vec::new();
        let mut wake = None;
        for ms in 0..5000 {
            let now = start + Duration::from_millis(ms);
            let adjusted = adjustments.iter().filter(|(at, _)| *at == ms);
            let mut look = wake.is_some_and(|wake| wake <= now);
            for (_, adjustment) in adjusted {
                settle.adjusted(*adjustment, now);
                look = true;
            }
            if look {
                wake = match settle.next(now) {
                    Next::Wait(pause) => Some(now + pause),
                    Next::Rest => None,
                    Next::Play => {
                        played.push(ms);
                        None
                    }
                };
            }
        }
        assert_eq!(wake, None, "the timer goes on");
        assert_eq!(settle.next(start), Next::Rest);
        played
    }

    #[test]
    fn a_release_is_heard_at_once() {
        assert_eq!(played(&[(10, Release)]), [10]);
        assert_eq!(played(&[(10, Release), (60, Release)]), [10, 60]);
    }

    #[test]
    fn steps_are_heard_once_and_after_the_last() {
        assert_eq!(played(&[(10, Step)]), [210]);
        let long: Vec<_> = (0..60).map(|index| (500 + index * 33, Step)).collect();
        assert_eq!(played(&long), [500 + 59 * 33 + 200]);
        // With a break in between.
        assert_eq!(played(&[(0, Step), (150, Step), (900, Step)]), [350, 1100]);
    }

    /// The slider reports a key when it comes up, however long it was held.
    #[test]
    fn keys_are_heard_once_after_the_last_came_up() {
        assert_eq!(played(&[(80, Step)]), [280], "a single tap");
        assert_eq!(played(&[(2000, Step)]), [2200], "held for two seconds");
        let taps = [80, 180, 280, 380, 480].map(|up| (up, Step));
        assert_eq!(played(&taps), [680]);
    }

    #[test]
    fn a_release_replaces_the_steps_before_it() {
        assert_eq!(played(&[(0, Step), (100, Release)]), [100]);
        assert_eq!(played(&[(0, Release), (100, Step)]), [0, 300]);
    }

    #[test]
    fn nothing_changed_means_nothing_to_wait_for() {
        assert!(played(&[]).is_empty());
        assert_eq!(Settle::default().next(Instant::now()), Next::Rest);
    }

    #[test]
    fn only_real_changes_are_heard_and_only_if_wanted() {
        assert!(player(Source::System, true).is_some());
        assert!(player(Source::System, false).is_none());
        for source in [Source::SystemReadOnly, Source::Demo, Source::DemoEmpty] {
            assert!(player(source, true).is_none(), "{source:?}");
        }
    }
}
