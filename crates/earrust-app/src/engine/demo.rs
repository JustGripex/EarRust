//! An in-memory audio source for development (`--demo`): plausible devices and
//! apps with moving meters, without touching the real audio devices.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use earrust_core::volume::MAX_BOOST;
use earrust_core::{
    AppInfo, AppPeak, DeviceInfo, DevicePeak, Flow, FormFactor, SessionState, Snapshot,
};

use super::bridge::{Backend, Command, Failure};
use super::route::{AppRef, Route};

/// Seconds the visiting app stays, and stays away.
const VISIT: u64 = 4;

const VISITOR: &str = "Media Player";

/// How long what does not happen at once takes.
const PAUSE: Duration = Duration::from_millis(1500);

/// Windows has no process with this number; the made-up apps must not be taken
/// for a real one.
const NO_PROCESS: u32 = u32::MAX - 3;

/// Where most of the apps are at the beginning.
const MAIN_DEVICE: &str = "Speakers (USB Audio Device)";

/// Nothing ever plays here, to see the visualizer at rest.
const SILENT_DEVICE: &str = "Monitor (HDMI Audio)";

/// The second half of a move that comes in two.
struct Rest {
    due: Instant,
    device: String,
    /// The app that is going to appear on the device, or `None` if it is going
    /// to disappear from there.
    arrives: Option<AppInfo>,
    key: String,
}

pub struct DemoMixer {
    /// To be woken up when something is due.
    commands: Sender<Command>,
    /// Outputs and inputs alike.
    devices: Vec<DeviceInfo>,
    moving: Vec<Rest>,
    /// When Windows is going to refuse to send the visiting app somewhere.
    refusal: Option<Instant>,
    /// Apps, by key, that do not go along with the default output.
    pins: HashMap<String, String>,
    /// Whether outputs and the apps on them may be louder than 1.0.
    boost: bool,
    started: Instant,
}

impl DemoMixer {
    pub fn new(commands: Sender<Command>) -> Self {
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
            "Headphones (Wireless Headset)",
            FormFactor::Headset,
            0.27,
            vec![
                app("System Sounds", "", 1.0, false, false),
                app("Steam", "steam.exe", 0.5, false, true),
            ],
        );
        headset.is_default_communications = true;
        // Exists as output and input under the same name, like the real one.
        let mirror = "Desk Microphone (USB Audio Device)";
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
                "Headset Microphone (Wireless Headset)",
                FormFactor::Microphone,
                0.55,
                Vec::new(),
            ),
        ];
        // An app that is not on the default output has been sent away from it.
        let pins = HashMap::from([("steam".to_owned(), devices[2].id.clone())]);
        Self {
            devices,
            pins,
            ..Self::empty(commands)
        }
    }

    pub fn empty(commands: Sender<Command>) -> Self {
        Self {
            commands,
            devices: Vec::new(),
            moving: Vec::new(),
            refusal: None,
            pins: HashMap::new(),
            boost: false,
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

    /// The loudest a device or an app on it can be: a microphone never has
    /// more than Windows gives it.
    fn loudest(&self, device: &str) -> f32 {
        let is_output = (self.devices.iter()).any(|d| d.id == device && d.flow == Flow::Output);
        if self.boost && is_output {
            MAX_BOOST
        } else {
            1.0
        }
    }

    /// Like the engine: without the boost nothing stays above 1.0.
    fn set_boost(&mut self, enabled: bool) {
        self.boost = enabled;
        if enabled {
            return;
        }
        for device in &mut self.devices {
            device.volume = device.volume.min(1.0);
            for app in &mut device.apps {
                app.volume = app.volume.min(1.0);
            }
        }
    }

    /// Has the worker execute a command after a pause.
    fn later(&self, command: Command) {
        let commands = self.commands.clone();
        // Without the thread it stays undone, which is all right for a demo.
        let _ = std::thread::Builder::new()
            .name("earrust-demo".into())
            .spawn(move || {
                std::thread::sleep(PAUSE);
                let _ = commands.send(command);
            });
    }

    /// Sends an app to another device, where it joins itself if it is there
    /// already. As with Windows, the two halves of that need not come together:
    /// Spotify appears on the new device before it leaves the old one, and Edge
    /// the other way around. The visiting app shows what a failure looks like,
    /// which takes its time as well.
    fn route_app(&mut self, app: &AppRef, route: &Route) -> Option<()> {
        if app.app == VISITOR.to_lowercase() {
            let now = Instant::now();
            if self.refusal.is_some_and(|due| due <= now) {
                self.refusal = None;
                return None;
            }
            if self.refusal.is_none() {
                self.refusal = Some(now + PAUSE);
                self.later(Command::RouteApp {
                    app: app.clone(),
                    route: route.clone(),
                });
            }
            return Some(());
        }
        let mut outputs = self.devices.iter().filter(|d| d.flow == Flow::Output);
        let target = match route {
            Route::Default => outputs.find(|d| d.is_default)?.id.clone(),
            Route::Device(id) => outputs.find(|d| d.id == *id)?.id.clone(),
        };
        let apps = &mut self.device_mut(&app.device)?.apps;
        let index = apps
            .iter()
            .position(|a| a.key == app.app && !a.is_system_sounds)?;
        let moved = (app.device != target).then(|| match app.app.as_str() {
            "spotify" => apps[index].clone(),
            _ => apps.remove(index),
        });
        match route {
            Route::Default => self.pins.remove(&app.app),
            Route::Device(_) => self.pins.insert(app.app.clone(), target.clone()),
        };
        // What was left to do for an earlier move no longer matters.
        self.moving.retain(|rest| rest.key != app.app);
        let Some(moved) = moved else {
            return Some(());
        };
        let rest = match app.app.as_str() {
            "spotify" => {
                self.arrive(&target, moved);
                Some((app.device.clone(), None))
            }
            "microsoft edge" => Some((target, Some(moved))),
            _ => {
                self.arrive(&target, moved);
                None
            }
        };
        if let Some((device, arrives)) = rest {
            self.moving.push(Rest {
                due: Instant::now() + PAUSE,
                device,
                arrives,
                key: app.app.clone(),
            });
            self.later(Command::Changed);
        }
        Some(())
    }

    fn arrive(&mut self, device: &str, app: AppInfo) {
        if let Some(device) = self.device_mut(device)
            && !device.apps.iter().any(|a| a.key == app.key)
        {
            device.apps.push(app);
        }
    }

    fn finish_moves(&mut self, now: Instant) {
        let (due, moving) = std::mem::take(&mut self.moving)
            .into_iter()
            .partition(|rest| rest.due <= now);
        self.moving = moving;
        for rest in due {
            if let Some(app) = rest.arrives {
                self.arrive(&rest.device, app);
            } else if let Some(device) = self.device_mut(&rest.device) {
                device.apps.retain(|app| app.key != rest.key);
            }
        }
    }
}

impl Backend for DemoMixer {
    fn snapshot(&mut self) -> Result<Snapshot, Failure> {
        self.finish_moves(Instant::now());
        let mut devices = self.of_flow(Flow::Output);
        // One app comes and goes, to see rows appear and disappear.
        if (self.started.elapsed().as_secs() / VISIT) % 2 == 1
            && let Some(device) = devices
                .iter_mut()
                .find(|device| device.id == id(Flow::Output, MAIN_DEVICE))
        {
            device
                .apps
                .insert(2, app(VISITOR, "player.exe", 0.5, false, true));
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

    fn route(&mut self, app: &AppRef) -> Result<Option<Route>, Failure> {
        self.app_mut(&app.device, &app.app)
            .ok_or(Failure::Rejected)?;
        Ok(Some(self.pins.get(&app.app).cloned().into()))
    }

    fn execute(&mut self, command: &Command) -> Result<(), Failure> {
        match command {
            Command::SetDeviceVolume { device, volume } => {
                let loudest = self.loudest(device);
                self.device_mut(device)
                    .map(|d| d.volume = volume.clamp(0.0, loudest))
            }
            Command::SetDeviceMute { device, muted } => {
                self.device_mut(device).map(|d| d.muted = *muted)
            }
            Command::SetAppVolume {
                device,
                app,
                volume,
            } => {
                let loudest = self.loudest(device);
                self.app_mut(device, app)
                    .map(|a| a.volume = volume.clamp(0.0, loudest))
            }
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
            Command::SetBoost(enabled) => {
                self.set_boost(*enabled);
                Some(())
            }
            Command::RouteApp { app, route } => self.route_app(app, route),
            Command::PollPeaks { .. }
            | Command::QueryRoute { .. }
            | Command::Refresh
            | Command::Changed
            | Command::Quit => Some(()),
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
        pids: vec![if exe.is_empty() { 0 } else { NO_PROCESS }],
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
    use std::sync::mpsc;

    use super::*;

    fn demo() -> DemoMixer {
        DemoMixer::new(mpsc::channel().0)
    }

    /// The devices an app is on.
    fn homes(mixer: &mut DemoMixer, key: &str) -> Vec<String> {
        let snapshot = mixer.snapshot().expect("never fails");
        (snapshot.devices.iter())
            .filter(|device| device.apps.iter().any(|a| a.key == key))
            .map(|device| device.id.clone())
            .collect()
    }

    #[test]
    fn an_app_moves_to_the_device_it_is_sent_to_and_back() {
        let mut mixer = demo();
        let output = |name| id(Flow::Output, name);
        let (main, silent) = (output(MAIN_DEVICE), output(SILENT_DEVICE));
        let app = |device: &str, app: &str| AppRef {
            device: device.into(),
            app: app.into(),
        };
        let mut send = |app: AppRef, route: Route| {
            let result = mixer.execute(&Command::RouteApp {
                app: app.clone(),
                route,
            });
            let homes = homes(&mut mixer, &app.app);
            let routes = homes.first().map(|home| {
                mixer.route(&AppRef {
                    device: home.clone(),
                    ..app.clone()
                })
            });
            (result, homes, routes)
        };

        let to = |device: &str| Route::Device(device.into());
        assert_eq!(
            send(app(&main, "discord"), to(&silent)),
            (Ok(()), vec![silent.clone()], Some(Ok(Some(to(&silent)))))
        );
        assert_eq!(
            send(app(&silent, "discord"), Route::Default),
            (Ok(()), vec![main.clone()], Some(Ok(Some(Route::Default))))
        );
        // Being on a device is not the same as being bound to it.
        assert_eq!(
            send(app(&main, "discord"), to(&main)),
            (Ok(()), vec![main.clone()], Some(Ok(Some(to(&main)))))
        );
        // Nothing gets lost on the way to nowhere.
        assert_eq!(
            send(app(&main, "discord"), to("missing")),
            (
                Err(Failure::Rejected),
                vec![main.clone()],
                Some(Ok(Some(to(&main))))
            )
        );
        let sounds = send(app(&main, "system sounds"), to(&silent));
        assert_eq!(sounds.0, Err(Failure::Rejected));
    }

    #[test]
    fn a_move_can_come_in_two_halves_of_either_order() {
        let (main, silent) = (
            id(Flow::Output, MAIN_DEVICE),
            id(Flow::Output, SILENT_DEVICE),
        );
        let both = vec![main.clone(), silent.clone()];
        for (key, between) in [("spotify", both), ("microsoft edge", Vec::new())] {
            let mut mixer = demo();
            let command = Command::RouteApp {
                app: AppRef {
                    device: main.clone(),
                    app: key.into(),
                },
                route: Route::Device(silent.clone()),
            };
            assert_eq!(mixer.execute(&command), Ok(()));
            assert_eq!(homes(&mut mixer, key), between, "{key}");
            mixer.finish_moves(Instant::now() + PAUSE);
            assert_eq!(
                homes(&mut mixer, key),
                *std::slice::from_ref(&silent),
                "{key}"
            );
        }
    }

    #[test]
    fn the_visitor_is_refused_after_a_while() {
        let mut mixer = demo();
        let command = Command::RouteApp {
            app: AppRef {
                device: id(Flow::Output, MAIN_DEVICE),
                app: VISITOR.to_lowercase(),
            },
            route: Route::Default,
        };
        assert_eq!(mixer.execute(&command), Ok(()));
        assert_eq!(mixer.execute(&command), Ok(()), "still at it");
        mixer.refusal = Some(Instant::now());
        assert_eq!(mixer.execute(&command), Err(Failure::Rejected));
        assert_eq!(mixer.refusal, None);
    }

    /// Volume of a device, and of an app on it.
    fn volumes(mixer: &mut DemoMixer, device: &str, app: &str) -> (f32, f32) {
        let on_device = mixer.device_mut(device).expect("exists").volume;
        (
            on_device,
            mixer.app_mut(device, app).expect("exists").volume,
        )
    }

    fn set(mixer: &mut DemoMixer, device: &str, app: &str, volume: f32) {
        let device = device.to_owned();
        let on_device = Command::SetDeviceVolume {
            device: device.clone(),
            volume,
        };
        let app = app.to_owned();
        let on_app = Command::SetAppVolume {
            device,
            app,
            volume,
        };
        assert_eq!(mixer.execute(&on_device), Ok(()));
        assert_eq!(mixer.execute(&on_app), Ok(()));
    }

    #[test]
    fn nothing_is_louder_than_windows_allows_without_the_boost() {
        let mut mixer = demo();
        let main = id(Flow::Output, MAIN_DEVICE);
        set(&mut mixer, &main, "spotify", 1.7);
        assert_eq!(volumes(&mut mixer, &main, "spotify"), (1.0, 1.0));
        set(&mut mixer, &main, "spotify", -1.0);
        assert_eq!(volumes(&mut mixer, &main, "spotify"), (0.0, 0.0));
    }

    #[test]
    fn the_boost_lets_outputs_and_their_apps_go_up_to_twice_as_loud() {
        let mut mixer = demo();
        let main = id(Flow::Output, MAIN_DEVICE);
        let microphone = id(Flow::Input, "Desk Microphone (USB Audio Device)");
        assert_eq!(mixer.execute(&Command::SetBoost(true)), Ok(()));
        set(&mut mixer, &main, "spotify", 1.7);
        assert_eq!(volumes(&mut mixer, &main, "spotify"), (1.7, 1.7));
        set(&mut mixer, &main, "spotify", 2.6);
        assert_eq!(
            volumes(&mut mixer, &main, "spotify"),
            (MAX_BOOST, MAX_BOOST)
        );
        // A microphone stays what it is.
        set(&mut mixer, &microphone, "discord", 1.7);
        assert_eq!(volumes(&mut mixer, &microphone, "discord"), (1.0, 1.0));
    }

    #[test]
    fn turning_the_boost_off_brings_everything_back_to_full() {
        let mut mixer = demo();
        let main = id(Flow::Output, MAIN_DEVICE);
        let headset = id(Flow::Output, "Headphones (Wireless Headset)");
        assert_eq!(mixer.execute(&Command::SetBoost(true)), Ok(()));
        set(&mut mixer, &main, "spotify", 1.7);
        set(&mut mixer, &headset, "steam", 0.3);
        assert_eq!(mixer.execute(&Command::SetBoost(false)), Ok(()));
        assert_eq!(volumes(&mut mixer, &main, "spotify"), (1.0, 1.0));
        assert_eq!(volumes(&mut mixer, &headset, "steam"), (0.3, 0.3));
        // And nothing gets above it again.
        set(&mut mixer, &main, "spotify", 1.7);
        assert_eq!(volumes(&mut mixer, &main, "spotify"), (1.0, 1.0));
        let snapshot = mixer.snapshot().expect("never fails");
        let devices = snapshot.devices.iter().chain(&snapshot.inputs);
        for device in devices {
            assert!(device.volume <= 1.0, "{}", device.name);
            assert!(device.apps.iter().all(|app| app.volume <= 1.0));
        }
    }

    /// The visiting app must not depend on which device is the default.
    #[test]
    fn every_device_can_become_the_default_at_any_time() {
        let mut mixer = demo();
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
