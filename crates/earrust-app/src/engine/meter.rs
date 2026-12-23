//! Peak meter ballistics: raw peaks jump around at poll rate, meters should
//! rise at once and fall smoothly.

use std::collections::HashMap;
use std::time::Duration;

use earrust_core::DevicePeak;

/// Time constant of the rise; practically instant, but free of single-frame spikes.
const ATTACK: f32 = 0.012;
/// Time constant of the fall; 95 % of a drop is done after about 300 ms.
const DECAY: f32 = 0.100;
/// Levels below this are drawn as silence.
const FLOOR: f32 = 0.002;

/// Smoothed stereo level, 0–1, already on the display scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    pub left: f32,
    pub right: f32,
}

impl Level {
    /// Advances toward the raw peaks by `dt`.
    fn step(&mut self, (left, right): (f32, f32), dt: Duration) {
        self.left = smooth(self.left, to_display(left), dt);
        self.right = smooth(self.right, to_display(right), dt);
    }

    /// The louder side on both. A microphone has no left and right.
    pub fn mono(self) -> Self {
        let loudest = self.left.max(self.right);
        Self {
            left: loudest,
            right: loudest,
        }
    }

    pub fn is_silent(self) -> bool {
        self.left == 0.0 && self.right == 0.0
    }
}

/// Peaks are linear amplitude; a mild curve makes quiet passages visible.
fn to_display(peak: f32) -> f32 {
    if peak.is_finite() {
        peak.clamp(0.0, 1.0).powf(0.7)
    } else {
        0.0
    }
}

fn smooth(current: f32, target: f32, dt: Duration) -> f32 {
    let constant = if target > current { ATTACK } else { DECAY };
    let next = current + (target - current) * (1.0 - (-dt.as_secs_f32() / constant).exp());
    if next < FLOOR && target < FLOOR {
        0.0
    } else {
        next
    }
}

/// The meters of one device and its apps.
#[derive(Default)]
struct DeviceMeters {
    device: Level,
    apps: HashMap<String, Level>,
}

impl DeviceMeters {
    fn step(&mut self, peak: Option<&DevicePeak>, dt: Duration) {
        self.device
            .step(peak.map_or((0.0, 0.0), |p| (p.left, p.right)), dt);
        let apps = peak.map_or(&[][..], |p| &p.apps);
        for app in apps {
            if !self.apps.contains_key(&app.key) {
                self.apps.insert(app.key.clone(), Level::default());
            }
        }
        for (key, level) in &mut self.apps {
            let peak = apps.iter().find(|app| app.key == *key);
            level.step(peak.map_or((0.0, 0.0), |app| (app.left, app.right)), dt);
        }
        self.apps
            .retain(|key, level| !level.is_silent() || apps.iter().any(|app| app.key == *key));
    }

    fn is_silent(&self) -> bool {
        self.device.is_silent() && self.apps.values().all(|level| level.is_silent())
    }
}

/// The meters of all devices that are being watched.
#[derive(Default)]
pub struct MeterBank {
    devices: HashMap<String, DeviceMeters>,
}

impl MeterBank {
    pub fn device(&self, device: &str) -> Level {
        self.devices
            .get(device)
            .map(|meters| meters.device)
            .unwrap_or_default()
    }

    pub fn app(&self, device: &str, app: &str) -> Level {
        self.devices
            .get(device)
            .and_then(|meters| meters.apps.get(app))
            .copied()
            .unwrap_or_default()
    }

    /// Advances every meter; returns whether anything visible is moving.
    /// Devices without peaks fall silent and are then forgotten.
    pub fn step(&mut self, peaks: &[DevicePeak], dt: Duration) -> bool {
        let was_silent = self.is_silent();
        for peak in peaks {
            if !self.devices.contains_key(&peak.device_id) {
                self.devices
                    .insert(peak.device_id.clone(), DeviceMeters::default());
            }
        }
        for (id, meters) in &mut self.devices {
            meters.step(peaks.iter().find(|peak| peak.device_id == *id), dt);
        }
        self.devices.retain(|id, meters| {
            !meters.is_silent() || peaks.iter().any(|peak| peak.device_id == *id)
        });
        !(was_silent && self.is_silent())
    }

    fn is_silent(&self) -> bool {
        self.devices.values().all(DeviceMeters::is_silent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use earrust_core::AppPeak;

    const FRAME: Duration = Duration::from_millis(16);

    fn peaks(device: &str, level: f32) -> DevicePeak {
        DevicePeak {
            device_id: device.into(),
            left: level,
            right: level,
            apps: vec![AppPeak {
                key: "a".into(),
                left: level,
                right: level,
            }],
        }
    }

    #[test]
    fn rises_fast_and_falls_slowly() {
        let mut bank = MeterBank::default();
        bank.step(&[peaks("d", 1.0)], FRAME);
        bank.step(&[peaks("d", 1.0)], FRAME);
        let level = bank.device("d").left;
        assert!(level > 0.9, "attack too slow: {level}");
        bank.step(&[peaks("d", 0.0)], FRAME);
        let level = bank.device("d").left;
        assert!(level > 0.7, "decay too fast: {level}");
        for _ in 0..18 {
            bank.step(&[peaks("d", 0.0)], FRAME);
        }
        let level = bank.device("d").left;
        assert!(level < 0.08, "decay too slow: {level}");
    }

    #[test]
    fn decay_does_not_depend_on_the_frame_rate() {
        let run = |frame: Duration, frames: usize| {
            let mut level = Level {
                left: 1.0,
                right: 1.0,
            };
            for _ in 0..frames {
                level.step((0.0, 0.0), frame);
            }
            level.left
        };
        let slow = run(Duration::from_millis(16), 10);
        let fast = run(Duration::from_millis(4), 40);
        assert!((slow - fast).abs() < 1e-3, "{slow} vs {fast}");
    }

    #[test]
    fn silence_reports_no_movement() {
        let mut bank = MeterBank::default();
        assert!(!bank.step(&[peaks("d", 0.0)], FRAME));
        assert!(bank.step(&[peaks("d", 0.5)], FRAME));
        let settled = (0..200).position(|_| !bank.step(&[peaks("d", 0.0)], FRAME));
        assert!(
            settled.is_some(),
            "meters must come to rest so the window can idle"
        );
        assert!(bank.device("d").is_silent());
    }

    #[test]
    fn devices_have_their_own_meters() {
        let mut bank = MeterBank::default();
        bank.step(&[peaks("d", 1.0), peaks("e", 0.0)], FRAME);
        assert!(!bank.app("d", "a").is_silent());
        assert!(bank.app("e", "a").is_silent());
        // One that is no longer watched falls silent instead of freezing.
        for _ in 0..200 {
            bank.step(&[peaks("e", 0.0)], FRAME);
        }
        assert!(bank.device("d").is_silent());
        assert_eq!(bank.devices.len(), 1);
    }

    #[test]
    fn garbage_peaks_are_ignored() {
        let mut bank = MeterBank::default();
        bank.step(&[peaks("d", f32::NAN)], FRAME);
        assert!(bank.device("d").is_silent());
        bank.step(&[peaks("d", 9.0)], Duration::from_secs(1));
        assert!(bank.device("d").left <= 1.0);
    }
}
