//! Volume math. The engine always works with a linear scalar: 0.0–1.0, or up
//! to [`MAX_BOOST`] where boost is on. The conversions here are meant for the
//! UI layer.

/// The loudest a playback device or an app on it can be set with boost on.
/// Windows itself stops at 1.0; what lies above is amplified by the engine.
pub const MAX_BOOST: f32 = 2.0;

/// Same curve factor as EarTrumpet; gives the slider a logarithmic feel.
const CURVE_FACTOR: f32 = 5.757;

/// Converts a scalar level to a whole percentage (halves round up): 0–100, or
/// up to 200 for a boosted level.
pub fn to_percent(scalar: f32) -> u8 {
    (scalar.clamp(0.0, MAX_BOOST) * 100.0).round() as u8
}

/// Converts a whole percentage, at most 200, to a scalar level.
pub fn from_percent(percent: u8) -> f32 {
    f32::from(percent.min(200)) / 100.0
}

/// Maps a slider position (0–1) to the real scalar level through the log curve.
pub fn slider_to_scalar(slider: f32) -> f32 {
    let slider = slider.clamp(0.0, 1.0);
    if slider == 0.0 {
        return 0.0;
    }
    ((CURVE_FACTOR * slider).exp() / CURVE_FACTOR.exp()).clamp(0.0, 1.0)
}

/// Maps a real scalar level back to the logarithmic slider position (0–1).
pub fn scalar_to_slider(scalar: f32) -> f32 {
    let scalar = scalar.clamp(0.0, 1.0);
    if scalar == 0.0 {
        return 0.0;
    }
    ((scalar * CURVE_FACTOR.exp()).ln() / CURVE_FACTOR).clamp(0.0, 1.0)
}

/// New levels for a group of sessions so that the loudest lands exactly on
/// `target` and the others keep their balance to it. No result ever exceeds
/// `target`, so lowering a group cannot raise a quiet member. A group that is
/// entirely at zero has no balance to keep; all of it goes to `target`.
///
/// `target` is clamped to 0.0–1.0; `None` when it is not a finite number.
fn scale_group(levels: &[f32], target: f32) -> Option<Vec<f32>> {
    if !target.is_finite() {
        return None;
    }
    let target = target.clamp(0.0, 1.0);
    let loudest = levels.iter().copied().fold(0.0, f32::max);
    let scale = |&level: &f32| {
        // Skipping the division for the loudest avoids rounding away from `target`.
        if loudest <= 0.0 || level >= loudest { target } else { (level / loudest * target).clamp(0.0, target) }
    };
    Some(levels.iter().map(scale).collect())
}

/// The level of one session, with a memory of its place in the app's balance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SessionLevel {
    volume: f32,
    /// Level relative to the loudest session (0.0–1.0) when we last changed an
    /// audible group. `None` if we never did, or someone else set the level since.
    share: Option<f32>,
}

impl SessionLevel {
    pub(crate) fn volume(self) -> f32 {
        self.volume
    }

    /// Takes in the level Windows reports; returns whether it is news. If so,
    /// it was set by someone else and the remembered share no longer applies.
    pub(crate) fn observe(&mut self, volume: f32) -> bool {
        let changed = volume != self.volume;
        if changed {
            *self = Self { volume, share: None };
        }
        changed
    }
}

/// Moves a group to `target` like [`scale_group`], but a group at zero comes
/// back with the balance it had before it was turned down. Sessions without a
/// remembered share count as the loudest.
pub(crate) fn move_group(levels: &[SessionLevel], target: f32) -> Option<Vec<SessionLevel>> {
    let loudest = levels.iter().map(|l| l.volume).fold(0.0, f32::max);
    let shares: Vec<Option<f32>> =
        levels.iter().map(|l| if loudest > 0.0 { Some(l.volume / loudest) } else { l.share }).collect();
    let basis: Vec<f32> = if loudest > 0.0 {
        levels.iter().map(|l| l.volume).collect()
    } else {
        shares.iter().map(|share| share.unwrap_or(1.0)).collect()
    };
    let volumes = scale_group(&basis, target)?;
    Some(volumes.into_iter().zip(shares).map(|(volume, share)| SessionLevel { volume, share }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_levels_all_land_on_the_target() {
        assert_eq!(scale_group(&[0.8, 0.8, 0.8], 0.77), Some(vec![0.77; 3]));
        assert_eq!(scale_group(&[0.5], 0.6), Some(vec![0.6]));
        assert_eq!(scale_group(&[], 0.6), Some(vec![]));
    }

    #[test]
    fn stepping_down_never_raises_the_quiet_member() {
        let scaled = scale_group(&[0.8, 0.1], 0.78).unwrap();
        assert_eq!(scaled[0], 0.78);
        assert!((scaled[1] - 0.0975).abs() < 1e-6);
        assert!(scaled[1] < 0.1);
        // Order must not matter.
        assert_eq!(scale_group(&[0.1, 0.8], 0.78).unwrap(), [scaled[1], scaled[0]]);
    }

    #[test]
    fn stepping_up_keeps_the_balance() {
        let scaled = scale_group(&[0.8, 0.1], 0.82).unwrap();
        assert_eq!(scaled[0], 0.82);
        assert!((scaled[1] - 0.1025).abs() < 1e-6);
    }

    #[test]
    fn a_silent_group_goes_to_the_target_together() {
        assert_eq!(scale_group(&[0.0, 0.0], 0.3), Some(vec![0.3, 0.3]));
        assert_eq!(scale_group(&[0.4, 0.0], 0.3), Some(vec![0.3, 0.0]));
    }

    #[test]
    fn repeated_steps_do_not_drift() {
        let mut levels = vec![0.8f32, 0.1];
        for _ in 0..1000 {
            for target in [0.78, 0.5, 0.02, 0.33, 0.8] {
                levels = scale_group(&levels, target).unwrap();
                assert_eq!(levels[0], target);
                assert!(levels[1] <= target);
            }
        }
        assert!((levels[1] - 0.1).abs() < 1e-3, "drifted to {}", levels[1]);
    }

    #[test]
    fn target_is_clamped_and_must_be_finite() {
        assert_eq!(scale_group(&[0.8, 0.4], 1.5), Some(vec![1.0, 0.5]));
        assert_eq!(scale_group(&[0.8, 0.4], -1.0), Some(vec![0.0, 0.0]));
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(scale_group(&[0.8, 0.4], bad), None);
        }
    }

    #[test]
    fn percent_round_trips() {
        for p in 0..=200u8 {
            assert_eq!(to_percent(from_percent(p)), p);
        }
    }

    #[test]
    fn percent_clamps_out_of_range() {
        assert_eq!(to_percent(-0.5), 0);
        assert_eq!(to_percent(1.7), 170);
        assert_eq!(to_percent(2.6), 200);
        assert_eq!(from_percent(250), MAX_BOOST);
    }

    #[test]
    fn log_curve_endpoints() {
        assert_eq!(slider_to_scalar(0.0), 0.0);
        assert!((slider_to_scalar(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(scalar_to_slider(0.0), 0.0);
        assert!((scalar_to_slider(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn log_curve_round_trips() {
        for i in 1..=100 {
            let slider = i as f32 / 100.0;
            let back = scalar_to_slider(slider_to_scalar(slider));
            assert!((back - slider).abs() < 1e-4, "{slider} -> {back}");
        }
    }

    #[test]
    fn log_curve_is_below_linear_in_the_middle() {
        // The point of the curve: the middle of the slider should sound like
        // "half volume" to the ear, which is far below a linear 0.5.
        assert!(slider_to_scalar(0.5) < 0.1);
    }

    fn group(volumes: &[f32]) -> Vec<SessionLevel> {
        volumes.iter().map(|&volume| SessionLevel { volume, share: None }).collect()
    }

    fn volumes(levels: &[SessionLevel]) -> Vec<f32> {
        levels.iter().map(|l| l.volume()).collect()
    }

    #[test]
    fn balance_survives_a_trip_through_zero() {
        let mut levels = group(&[0.8, 0.1]);
        // Staying at zero for several sets must not wear the memory out.
        for _ in 0..3 {
            levels = move_group(&levels, 0.0).unwrap();
            assert_eq!(volumes(&levels), [0.0, 0.0]);
        }
        assert_eq!(volumes(&move_group(&levels, 0.5).unwrap()), [0.5, 0.0625]);
    }

    #[test]
    fn a_group_that_was_always_at_zero_goes_to_the_target() {
        let levels = move_group(&group(&[0.0, 0.0]), 0.0).unwrap();
        assert_eq!(volumes(&move_group(&levels, 0.5).unwrap()), [0.5, 0.5]);
    }

    #[test]
    fn an_external_change_resets_the_memory() {
        let mut levels = move_group(&group(&[0.8, 0.1]), 0.0).unwrap();
        // Hearing the known level again is not a change.
        assert!(!levels[1].observe(0.0));
        assert_eq!(volumes(&move_group(&levels, 0.5).unwrap()), [0.5, 0.0625]);

        // Someone else moves the quiet session and puts it back to zero.
        assert!(levels[1].observe(0.3));
        assert!(levels[1].observe(0.0));
        assert_eq!(volumes(&move_group(&levels, 0.5).unwrap()), [0.5, 0.5]);
    }

    #[test]
    fn an_external_level_becomes_the_new_balance() {
        let mut levels = move_group(&group(&[0.8, 0.1]), 0.0).unwrap();
        levels[0].observe(0.2);
        levels[1].observe(0.4);
        let levels = move_group(&levels, 0.0).unwrap();
        assert_eq!(volumes(&move_group(&levels, 0.6).unwrap()), [0.3, 0.6]);
    }

    #[test]
    fn the_loudest_survivor_lands_on_the_target() {
        // The loud session closed while the group was at zero.
        let levels = move_group(&group(&[0.8, 0.1, 0.05]), 0.0).unwrap();
        assert_eq!(volumes(&move_group(&levels[1..], 0.5).unwrap()), [0.5, 0.25]);
    }

    #[test]
    fn moving_a_group_never_exceeds_the_target() {
        let targets = [0.0, 0.3, 0.0, 1.0, 0.07, 0.0, 0.003, 0.0, 0.9];
        for start in [[0.8, 0.1, 0.33], [0.0, 0.7, 0.0], [0.0; 3], [1.0, 1.0, 0.999]] {
            let mut levels = group(&start);
            for target in targets {
                levels = move_group(&levels, target).unwrap();
                assert!(levels.iter().all(|l| l.volume() <= target), "{start:?} -> {target}: {levels:?}");
                assert!(levels.iter().any(|l| l.volume() == target), "{start:?} -> {target}: {levels:?}");
            }
        }
        assert_eq!(move_group(&group(&[0.0, 0.0]), f32::NAN), None);
    }
}
