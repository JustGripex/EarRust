//! Motion helpers: easing curves, retargetable tweens and the spring presets
//! shared by all components.
//!
//! Structural motion (window, rows appearing) uses [`Tween`], because the
//! window size has to be computed from the same progress values. Hover, press
//! and value changes use gpui springs, which honor `App::reduce_motion`.

use std::time::{Duration, Instant};

use gpui::{SpringAnimation, SpringConfig, SpringTarget};

pub const FLYOUT_OPEN: Duration = Duration::from_millis(230);
pub const FLYOUT_CLOSE: Duration = Duration::from_millis(130);
pub const REVEAL: Duration = Duration::from_millis(240);
/// Delay between two consecutive rows while the list is revealed.
pub const STAGGER: Duration = Duration::from_millis(22);
pub const RESIZE: Duration = Duration::from_millis(200);
/// Turning from the mixer to the settings and back.
pub const PAGE: Duration = Duration::from_millis(260);
pub const SWITCH: Duration = Duration::from_millis(220);

/// Critically damped, settles in roughly 120 ms: hover and press feedback.
const FEEDBACK: SpringConfig = SpringConfig::new(2300.0, 96.0, 1.0);
/// Settles in roughly 220 ms: sliders and toggles reacting to outside changes.
pub const VALUE: SpringConfig = SpringConfig::new(620.0, 46.0, 1.0);

pub fn feedback<T: SpringTarget>(target: T) -> SpringAnimation<T> {
    SpringAnimation::new(FEEDBACK).to(target)
}

pub fn value<T: SpringTarget>(target: T) -> SpringAnimation<T> {
    SpringAnimation::new(VALUE).to(target)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    /// Fast start, long settle; for things that enter or follow the user.
    Out,
    /// Accelerates away; for things that leave.
    In,
}

impl Easing {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Out => 1.0 - (1.0 - t).powi(4),
            Self::In => t * t,
        }
    }
}

/// Progress (0–1, eased) of something that started at `start`.
pub fn progress(start: Instant, now: Instant, duration: Duration, easing: Easing) -> f32 {
    if duration.is_zero() {
        return 1.0;
    }
    easing.apply(now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32())
}

/// A scalar moving toward a target. Retargeting starts from the current
/// value, so interrupted motion never jumps.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
    easing: Easing,
}

impl Tween {
    /// A tween resting at `value`.
    pub fn at(value: f32, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            start: now,
            duration: Duration::ZERO,
            easing: Easing::Out,
        }
    }

    /// Heads for `to` from wherever the value is now. A zero duration jumps.
    pub fn animate_to(&mut self, to: f32, duration: Duration, easing: Easing, now: Instant) {
        *self = Self {
            from: self.value(now),
            to,
            start: now,
            duration,
            easing,
        };
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * progress(self.start, now, self.duration, self.easing)
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_running(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easings_hit_both_ends() {
        for easing in [Easing::Out, Easing::In] {
            assert_eq!(easing.apply(0.0), 0.0);
            assert_eq!(easing.apply(1.0), 1.0);
            assert_eq!(easing.apply(7.0), 1.0);
        }
        assert!(Easing::Out.apply(0.3) > 0.3);
        assert!(Easing::In.apply(0.3) < 0.3);
    }

    #[test]
    fn tween_runs_and_settles() {
        let t0 = Instant::now();
        let mut tween = Tween::at(0.0, t0);
        assert!(!tween.is_running(t0));
        tween.animate_to(10.0, Duration::from_millis(100), Easing::Out, t0);
        assert!(tween.is_running(t0));
        assert_eq!(tween.value(t0), 0.0);
        assert_eq!(tween.value(t0 + Duration::from_millis(100)), 10.0);
        assert!(!tween.is_running(t0 + Duration::from_millis(100)));
    }

    #[test]
    fn retargeting_does_not_jump() {
        let t0 = Instant::now();
        let mut tween = Tween::at(0.0, t0);
        tween.animate_to(1.0, Duration::from_millis(100), Easing::Out, t0);
        let t1 = t0 + Duration::from_millis(40);
        let before = tween.value(t1);
        tween.animate_to(0.0, Duration::from_millis(100), Easing::Out, t1);
        assert!((tween.value(t1) - before).abs() < 1e-6);
        assert_eq!(tween.target(), 0.0);
    }

    #[test]
    fn zero_duration_is_instant() {
        let t0 = Instant::now();
        let mut tween = Tween::at(0.0, t0);
        tween.animate_to(5.0, Duration::ZERO, Easing::Out, t0);
        assert_eq!(tween.value(t0), 5.0);
        assert!(!tween.is_running(t0));
    }
}
