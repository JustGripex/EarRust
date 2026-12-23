//! An in-memory audio source for development (`--demo`): plausible devices and
//! apps with moving meters, without touching the real audio devices.

use std::path::PathBuf;
use std::time::Instant;

use earrust_core::{
    AppInfo, AppPeak, DeviceInfo, DevicePeak, Flow, FormFactor, SessionState, Snapshot,
};

use super::bridge::{Backend, Command, Failure};

/// Seconds the visiting app stays, and stays away.
const VISIT: u64 = 4;

/// Where most of the apps are at the beginning.
const MAIN_DEVICE: &str = "SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)";

/// Nothing ever plays here, to see the visualizer at rest.
const SILENT_DEVICE: &str = "C24F390 (NVIDIA High Definition Audio)";

pub struct DemoMixer {
    /// Outputs and inputs alike.
    devices: Vec<DeviceInfo>,
    started: Instant,
}

impl DemoMixer {
    pub fn new() -> Self {
        let apps = vec![
            app("System Sounds", "", 0.6, false, false),
            app("Discord", "discord.exe", 0.82, false, true),
            app("Microsoft Edge", "msedge.exe", 0.45, false, false),
            app("Spotify", "spotify.exe", 0.64, false, true),
            app(
                "Visual Studio Code - Insiders Preview Build",
                "code.exe",
                0.3,
                true,
                false,
            ),
        ];
        let mut gaming = device(Flow::Output, MAIN_DEVICE, FormFactor::Speakers, 0.64, apps);
        gaming.is_default = true;
        let mut headset = device(
            Flow::Output,
            "Headphones (2- SteelSeries Arctis 1 Wireless)",
            FormFactor::Headset,
            0.27,
            vec![
                app("System Sounds", "", 1.0, false, false),
                app("Steam", "steam.exe", 0.5, false, true),
            ],
        );
        headset.is_default_communications = true;
        // Exists as output and input under the same name, like the real one.
        let mirror = "SteelSeries Sonar - Microphone (SteelSeries Sonar Virtual Audio Device)";
        let mut microphone = device(
            Flow::Input,
            mirror,
            FormFactor::Microphone,
            0.8,
            vec![app("Discord", "discord.exe", 1.0, false, true)],
        );
        microphone.is_default = true;
        microphone.is_default_communications = true;
        let devices = vec![
            gaming,
            device(
                Flow::Output,
                SILENT_DEVICE,
                FormFactor::Monitor,
                0.4,
                Vec::new(),
            ),
            headset,
            device(Flow::Output, mirror, FormFactor::Speakers, 1.0, Vec::new()),
            microphone,
            device(
                Flow::Input,
                "Mikrofon (2- SteelSeries Arctis 1 Wireless)",
                FormFactor::Microphone,
                0.55,
                Vec::new(),
            ),
        ];
        Self {
            devices,
            started: Instant::now(),
        }
    }

    pub fn empty() -> Self {
        Self {
            devices: Vec::new(),
            started: Instant::now(),
        }
    }

    fn of_flow(&self, flow: Flow) -> Vec<DeviceInfo> {
        let mut devices: Vec<_> = self
            .devices
            .iter()
            .filter(|device| device.flow == flow)
            .cloned()
            .collect();
        devices.sort_by_key(|device| !device.is_default);
        devices
    }

    fn device_mut(&mut self, id: &str) -> Option<&mut DeviceInfo> {
        self.devices.iter_mut().find(|d| d.id == id)
    }

    fn app_mut(&mut self, device: &str, key: &str) -> Option<&mut AppInfo> {
        self.device_mut(device)?
            .apps
            .iter_mut()
            .find(|a| a.key == key)
    }
}

impl Backend for DemoMixer {
    fn snapshot(&mut self) -> Result<Snapshot, Failure> {
        let mut devices = self.of_flow(Flow::Output);
        // One app comes and goes, to see rows appear and disappear.
        if (self.started.elapsed().as_secs() / VISIT) % 2 == 1
            && let Some(device) = devices
                .iter_mut()
                .find(|device| device.id == id(Flow::Output, MAIN_DEVICE))
        {
            device
                .apps
                .insert(2, app("Media Player", "player.exe", 0.5, false, true));
        }
        Ok(Snapshot {
            devices,
            inputs: self.of_flow(Flow::Input),
        })
    }

    fn peaks(&mut self, device: &str) -> Result<DevicePeak, Failure> {
        let time = self.started.elapsed().as_secs_f32();
        let device = self.device_mut(device).ok_or(Failure::Rejected)?;
        let apps: Vec<AppPeak> = device
            .apps
            .iter()
            .enumerate()
            .map(|(index, app)| {
                let audible = app.state == SessionState::Active && !app.muted;
                let level = if audible {
                    beat(time, index as f32)
                } else {
                    0.0
                };
                AppPeak {
                    key: app.key.clone(),
                    left: level,
                    right: level * (0.8 + 0.2 * (time * 3.1).sin()),
                }
            })
            .collect();
        let loudest = |pick: fn(&AppPeak) -> f32| apps.iter().map(pick).fold(0.0, f32::max);
        Ok(DevicePeak {
            device_id: device.id.clone(),
            left: loudest(|a| a.left),
            right: loudest(|a| a.right),
            apps,
        })
    }

    fn execute(&mut self, command: &Command) -> Result<(), Failure> {
        match command {
            Command::SetDeviceVolume { device, volume } => self
                .device_mut(device)
                .map(|d| d.volume = volume.clamp(0.0, 1.0)),
            Command::SetDeviceMute { device, muted } => {
                self.device_mut(device).map(|d| d.muted = *muted)
            }
            Command::SetAppVolume {
                device,
                app,
                volume,
            } => self
                .app_mut(device, app)
                .map(|a| a.volume = volume.clamp(0.0, 1.0)),
            Command::SetAppMute { device, app, muted } => {
                self.app_mut(device, app).map(|a| a.muted = *muted)
            }
            Command::SetDefaultDevice { flow, device } => {
                for candidate in self.devices.iter_mut().filter(|d| d.flow == *flow) {
                    candidate.is_default = candidate.id == *device;
                }
                Some(())
            }
            Command::SetCommunicationsDevice { flow, device } => {
                for candidate in self.devices.iter_mut().filter(|d| d.flow == *flow) {
                    candidate.is_default_communications = candidate.id == *device;
                }
                Some(())
            }
            Command::PollPeaks { .. } | Command::Refresh | Command::Changed => Some(()),
        }
        .ok_or(Failure::Rejected)
    }
}

/// A rhythmic level with some irregularity, roughly like music.
fn beat(time: f32, seed: f32) -> f32 {
    let phase = (time * (1.7 + 0.23 * seed) + seed * 0.37).fract();
    let accent = 0.65 + 0.35 * (time * 0.9 + seed).sin();
    let texture = 0.12 * (time * 31.0 + seed * 7.0).sin().abs();
    ((1.0 - phase).powi(3) * accent + texture).clamp(0.0, 1.0)
}

fn device(
    flow: Flow,
    name: &str,
    form_factor: FormFactor,
    volume: f32,
    apps: Vec<AppInfo>,
) -> DeviceInfo {
    DeviceInfo {
        id: id(flow, name),
        name: name.into(),
        form_factor,
        flow,
        volume,
        muted: false,
        is_default: false,
        is_default_communications: false,
        apps,
    }
}

fn id(flow: Flow, name: &str) -> String {
    format!("demo:{flow:?}:{name}")
}

/// Whether the made-up music plays on a device.
pub fn is_playing(device: &str) -> bool {
    device != id(Flow::Output, SILENT_DEVICE)
}

fn app(name: &str, exe: &str, volume: f32, muted: bool, active: bool) -> AppInfo {
    AppInfo {
        key: name.to_lowercase(),
        display_name: name.into(),
        exe_path: (!exe.is_empty()).then(|| PathBuf::from(exe)),
        pids: vec![0],
        volume,
        muted,
        state: if active {
            SessionState::Active
        } else {
            SessionState::Inactive
        },
        is_system_sounds: exe.is_empty(),
        session_count: 1,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// The visiting app must not depend on which device is the default.
    #[test]
    fn every_device_can_become_the_default_at_any_time() {
        let mut mixer = DemoMixer::new();
        let ids: Vec<_> = (mixer.devices.iter())
            .map(|device| (device.flow, device.id.clone()))
            .collect();
        for (flow, device) in ids {
            for age in [0, VISIT] {
                if let Some(started) = Instant::now().checked_sub(Duration::from_secs(age)) {
                    mixer.started = started;
                }
                let device = device.clone();
                let command = Command::SetDefaultDevice { flow, device };
                assert_eq!(mixer.execute(&command), Ok(()));
                let snapshot = mixer.snapshot().expect("never fails");
                let devices = match flow {
                    Flow::Output => snapshot.devices,
                    Flow::Input => snapshot.inputs,
                };
                assert_eq!(devices.iter().filter(|d| d.is_default).count(), 1);
                assert!(devices[0].is_default, "the default comes first");
            }
        }
    }
}
