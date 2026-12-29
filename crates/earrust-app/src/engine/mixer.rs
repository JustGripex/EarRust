//! The UI's view of the mixer: the latest snapshot plus what the user just
//! changed, and the only place that talks to the [`Bridge`].

use std::collections::HashMap;
use std::time::Duration;

use earrust_core::volume::{MAX_BOOST, to_percent};
use earrust_core::{DeviceInfo, DevicePeak, Flow, SessionState, Snapshot};
use gpui::{Context, Task};

use super::bridge::{Bridge, Command, Source, Update};
use super::route::{AppRef, Route};

/// How long a value set here wins over what the engine reports. Echoes of a
/// drag trail behind it and would make the thumb jitter.
const HOLD: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    Ready,
    /// The audio engine is not available (yet).
    Unavailable,
}

/// Something with a volume and a mute switch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Device { device: String },
    App { device: String, app: String },
}

/// A new volume, or how much it should change from whatever it is by then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    To(f32),
    By(f32),
}

#[derive(Clone, Copy, Debug, Default)]
struct Hold {
    volume: Option<f32>,
    muted: Option<bool>,
}

/// What a device can be the default for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Role {
    /// Everything but calls.
    General,
    Calls,
}

/// The latest question where an app is sent.
struct AskedRoute {
    app: AppRef,
    /// Which question it is. An answer to an earlier one may be from before
    /// the app was sent somewhere else.
    request: u64,
    answer: Option<Route>,
}

pub struct Mixer {
    bridge: Bridge,
    status: Status,
    outputs: Vec<DeviceInfo>,
    inputs: Vec<DeviceInfo>,
    holds: HashMap<Target, Hold>,
    /// Whether outputs and the apps on them may be louder than 1.0.
    boost: bool,
    /// Defaults picked just now, treated like held volumes.
    picks: HashMap<(Flow, Role), String>,
    peaks: Vec<DevicePeak>,
    peaks_requested: bool,
    asked_route: Option<AskedRoute>,
    /// How often a route has been asked for.
    route_requests: u64,
    /// The app that could not be sent elsewhere, until somebody shows it.
    rejected_route: Option<AppRef>,
    /// Pending reconciliation after the last change; replacing it restarts the wait.
    reconcile: Option<Task<()>>,
}

impl Mixer {
    pub fn new(bridge: Bridge) -> Self {
        Self {
            bridge,
            status: Status::Starting,
            outputs: Vec::new(),
            inputs: Vec::new(),
            holds: HashMap::new(),
            boost: false,
            picks: HashMap::new(),
            peaks: Vec::new(),
            peaks_requested: false,
            asked_route: None,
            route_requests: 0,
            rejected_route: None,
            reconcile: None,
        }
    }

    pub fn source(&self) -> Source {
        self.bridge.source()
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn devices(&self, flow: Flow) -> &[DeviceInfo] {
        match flow {
            Flow::Output => &self.outputs,
            Flow::Input => &self.inputs,
        }
    }

    /// The default device, or any if Windows names none.
    pub fn default_device(&self, flow: Flow) -> Option<&DeviceInfo> {
        let devices = self.devices(flow);
        devices.iter().find(|d| d.is_default).or(devices.first())
    }

    fn device(&self, id: &str) -> Option<&DeviceInfo> {
        all(&self.outputs, &self.inputs).find(|d| d.id == id)
    }

    fn lookup(&self, target: &Target) -> Option<(f32, bool)> {
        match target {
            Target::Device { device } => self.device(device).map(|d| (d.volume, d.muted)),
            // Apps have no volume of their own on an input: Windows would
            // change the whole microphone instead.
            Target::App { device, app } => self
                .outputs
                .iter()
                .find(|d| d.id == *device)?
                .apps
                .iter()
                .find(|a| a.key == *app)
                .map(|a| (a.volume, a.muted)),
        }
    }

    /// Allows or forbids volumes above 1.0 for outputs and the apps on them.
    pub fn set_boost(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.apply_boost(enabled) {
            cx.notify();
        }
    }

    /// Returns `false` when there was nothing to change.
    fn apply_boost(&mut self, enabled: bool) -> bool {
        if self.boost == enabled {
            return false;
        }
        self.boost = enabled;
        // An engine that is not there yet is told once it is.
        if self.status == Status::Ready {
            self.bridge.send(Command::SetBoost(enabled));
        }
        if !enabled {
            // The engine takes back what is above 1.0; no need to wait for
            // that, and nothing held from before may come back either.
            for hold in self.holds.values_mut() {
                hold.volume = hold.volume.map(|volume| volume.min(1.0));
            }
            self.overlay();
        }
        true
    }

    /// The loudest something can be set. A microphone never goes beyond what
    /// Windows gives it, and neither does anything while the boost is off.
    pub fn max_volume(&self, target: &Target) -> f32 {
        let (Target::Device { device } | Target::App { device, .. }) = target;
        if self.boost && self.outputs.iter().any(|d| d.id == *device) {
            MAX_BOOST
        } else {
            1.0
        }
    }

    /// Stops the engine and waits for it, see [`Bridge::shut_down`]. Nothing
    /// that is asked of the mixer afterwards has any effect.
    pub fn shut_down(&self) {
        self.bridge.shut_down();
    }

    /// The latest peaks of the devices that are being watched.
    pub fn peaks(&self) -> &[DevicePeak] {
        &self.peaks
    }

    /// Asks for new peaks unless an answer is still outstanding.
    pub fn poll_peaks(&mut self) {
        if self.peaks_requested {
            return;
        }
        let devices = self.watched();
        if devices.is_empty() {
            self.peaks.clear();
        } else {
            self.peaks_requested = true;
            self.bridge.send(Command::PollPeaks { devices });
        }
    }

    /// The devices whose level is on screen and can be anything but silent.
    /// An input has a level only while something records from it.
    fn watched(&self) -> Vec<String> {
        let default = |flow| self.default_device(flow).map(|d| d.id.as_str());
        let (output, input) = (default(Flow::Output), default(Flow::Input));
        let outputs = self
            .outputs
            .iter()
            .filter(|d| Some(d.id.as_str()) == output || is_active(d));
        let inputs = self
            .inputs
            .iter()
            .filter(|d| Some(d.id.as_str()) == input && is_active(d));
        outputs.chain(inputs).map(|d| d.id.clone()).collect()
    }

    /// Makes a device the default of its flow, except for calls.
    pub fn make_default(&mut self, device: &str, cx: &mut Context<Self>) {
        self.pick(device, Role::General, cx);
    }

    /// Makes a device the default of its flow for calls, and only for those.
    pub fn use_for_calls(&mut self, device: &str, cx: &mut Context<Self>) {
        self.pick(device, Role::Calls, cx);
    }

    fn pick(&mut self, device: &str, role: Role, cx: &mut Context<Self>) {
        if self.apply_pick(device, role) {
            self.schedule_reconcile(cx);
            cx.notify();
        }
    }

    /// Returns `false` when there was nothing to change.
    fn apply_pick(&mut self, id: &str, role: Role) -> bool {
        let Some(device) = self.device(id) else {
            return false;
        };
        let (flow, already) = match role {
            Role::General => (device.flow, device.is_default),
            Role::Calls => (device.flow, device.is_default_communications),
        };
        if already {
            return false;
        }
        self.picks.insert((flow, role), id.to_owned());
        self.overlay();
        let device = id.to_owned();
        self.bridge.send(match role {
            Role::General => Command::SetDefaultDevice { flow, device },
            Role::Calls => Command::SetCommunicationsDevice { flow, device },
        });
        true
    }

    /// Finds out where an app is sent. Windows does not tell when that
    /// changes, so it has to be asked for whenever it is about to be shown.
    pub fn ask_route(&mut self, app: AppRef) {
        self.route_requests += 1;
        let request = self.route_requests;
        self.asked_route = Some(AskedRoute {
            app: app.clone(),
            request,
            answer: None,
        });
        self.bridge.send(Command::QueryRoute { app, request });
    }

    /// Where an app is sent, as far as that is certain.
    pub fn route(&self, app: &AppRef) -> Option<&Route> {
        let asked = self.asked_route.as_ref()?;
        asked.answer.as_ref().filter(|_| asked.app == *app)
    }

    /// Sends the sound of an app somewhere else. The app appears there as soon
    /// as Windows has moved it. Even if it seems to go there already: that may
    /// have been changed elsewhere since it was asked for.
    pub fn route_app(&mut self, app: AppRef, route: Route) {
        // Until Windows has confirmed it, neither the old nor the new one is
        // certain.
        self.asked_route = None;
        self.rejected_route = None;
        self.bridge.send(Command::RouteApp { app, route });
    }

    /// The app that could not be sent elsewhere, if that is news.
    pub fn take_rejected_route(&mut self) -> Option<AppRef> {
        self.rejected_route.take()
    }

    /// Returns whether the volume is another one now, in whole percents as they
    /// are shown.
    pub fn change_volume(
        &mut self,
        target: &Target,
        change: Change,
        cx: &mut Context<Self>,
    ) -> bool {
        self.shows_another(target, |mixer| {
            if mixer.apply_change(target, change) {
                mixer.schedule_reconcile(cx);
                cx.notify();
            }
        })
    }

    /// Whether `act` makes a difference to the volume that is shown.
    fn shows_another(&mut self, target: &Target, act: impl FnOnce(&mut Self)) -> bool {
        let shown = |mixer: &Self| mixer.lookup(target).map(|(volume, _)| to_percent(volume));
        let before = shown(self);
        act(self);
        shown(self) != before
    }

    pub fn toggle_mute(&mut self, target: &Target, cx: &mut Context<Self>) {
        if let Some((_, muted)) = self.lookup(target) {
            self.apply_muted(target, !muted);
            self.schedule_reconcile(cx);
            cx.notify();
        }
    }

    /// Returns `false` when there was nothing to change.
    fn apply_change(&mut self, target: &Target, change: Change) -> bool {
        let volume = match change {
            Change::To(volume) => volume,
            Change::By(delta) => match self.lookup(target) {
                // Steps end up on whole percents.
                Some((current, _)) => ((current + delta) * 100.0).round() / 100.0,
                None => return false,
            },
        };
        self.apply_volume(target, volume)
    }

    fn apply_volume(&mut self, target: &Target, volume: f32) -> bool {
        if !volume.is_finite() {
            return false;
        }
        let volume = volume.clamp(0.0, self.max_volume(target));
        let Some((current, muted)) = self.lookup(target) else {
            return false;
        };
        if current == volume {
            return false;
        }
        self.holds.entry(target.clone()).or_default().volume = Some(volume);
        self.overlay();
        self.bridge.send(match target.clone() {
            Target::Device { device } => Command::SetDeviceVolume { device, volume },
            Target::App { device, app } => Command::SetAppVolume {
                device,
                app,
                volume,
            },
        });
        // Like the Windows volume keys: turning something up makes it audible.
        // Only after the new volume, or the old one would be heard first. A
        // muted microphone stays muted until told otherwise.
        let is_input = matches!(target, Target::Device { device }
            if self.inputs.iter().any(|d| d.id == *device));
        if muted && volume > current && !is_input {
            self.apply_muted(target, false);
        }
        true
    }

    fn apply_muted(&mut self, target: &Target, muted: bool) {
        self.holds.entry(target.clone()).or_default().muted = Some(muted);
        self.overlay();
        self.bridge.send(match target.clone() {
            Target::Device { device } => Command::SetDeviceMute { device, muted },
            Target::App { device, app } => Command::SetAppMute { device, app, muted },
        });
    }

    /// Once things have been quiet for a moment, drop the holds and ask for
    /// the engine's truth.
    fn schedule_reconcile(&mut self, cx: &mut Context<Self>) {
        self.reconcile = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |this, _| this.release_holds());
        }));
    }

    fn release_holds(&mut self) {
        self.holds.clear();
        self.picks.clear();
        self.bridge.send(Command::Refresh);
    }

    /// Takes in news from the worker; returns whether views need to redraw.
    pub fn apply(&mut self, update: Update) -> bool {
        match update {
            Update::Snapshot(snapshot) => {
                self.apply_snapshot(snapshot);
                true
            }
            Update::Peaks(peaks) => {
                self.peaks = peaks;
                self.peaks_requested = false;
                false
            }
            Update::Route { request, route } => match &mut self.asked_route {
                Some(asked) if asked.request == request => {
                    asked.answer = route;
                    true
                }
                _ => false,
            },
            Update::RouteRejected(app) => {
                self.rejected_route = Some(app);
                true
            }
            Update::Unavailable => {
                // Showing old values would suggest that they can be changed.
                self.outputs.clear();
                self.inputs.clear();
                self.holds.clear();
                self.picks.clear();
                self.peaks.clear();
                self.asked_route = None;
                self.rejected_route = None;
                std::mem::replace(&mut self.status, Status::Unavailable) != Status::Unavailable
            }
        }
    }

    fn apply_snapshot(&mut self, snapshot: Snapshot) {
        if self.status != Status::Ready {
            // A request made while the engine was away got lost.
            self.peaks_requested = false;
            // An engine has to hear it either way. Until it does, it leaves
            // alone what a boost before it has turned down: it could be the
            // work of another copy that is still running. Told "off", it
            // gives an app back the sound that a crash has left turned down.
            self.bridge.send(Command::SetBoost(self.boost));
        }
        self.status = Status::Ready;
        self.outputs = snapshot.devices;
        self.inputs = snapshot.inputs;
        self.overlay();
    }

    /// Re-applies held values on top of the snapshot.
    fn overlay(&mut self) {
        for ((flow, role), picked) in &self.picks {
            let devices = match flow {
                Flow::Output => &mut self.outputs,
                Flow::Input => &mut self.inputs,
            };
            if !devices.iter().any(|d| d.id == *picked) {
                continue;
            }
            for device in devices {
                let is_picked = device.id == *picked;
                match role {
                    Role::General => device.is_default = is_picked,
                    Role::Calls => device.is_default_communications = is_picked,
                }
            }
        }
        for (target, hold) in &self.holds {
            let (Target::Device { device: id } | Target::App { device: id, .. }) = target;
            let Some(device) = self
                .outputs
                .iter_mut()
                .chain(&mut self.inputs)
                .find(|d| d.id == *id)
            else {
                continue;
            };
            let (volume, muted) = match target {
                Target::Device { .. } => (&mut device.volume, &mut device.muted),
                Target::App { app, .. } => {
                    let Some(app) = device.apps.iter_mut().find(|a| a.key == *app) else {
                        continue;
                    };
                    (&mut app.volume, &mut app.muted)
                }
            };
            if let Some(held) = hold.volume {
                *volume = held;
            }
            if let Some(held) = hold.muted {
                *muted = held;
            }
        }
        if !self.boost {
            // Whatever is still on its way from before the boost was turned
            // off, or held from then: nothing is shown louder than it can be.
            for device in &mut self.outputs {
                device.volume = device.volume.min(1.0);
                for app in &mut device.apps {
                    app.volume = app.volume.min(1.0);
                }
            }
        }
    }
}

fn all<'a>(
    outputs: &'a [DeviceInfo],
    inputs: &'a [DeviceInfo],
) -> impl Iterator<Item = &'a DeviceInfo> {
    outputs.iter().chain(inputs)
}

fn is_active(device: &DeviceInfo) -> bool {
    device
        .apps
        .iter()
        .any(|app| app.state == SessionState::Active)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use earrust_core::{AppInfo, FormFactor};

    use super::*;

    fn app(volume: f32) -> AppInfo {
        AppInfo {
            key: "a".into(),
            display_name: "App".into(),
            exe_path: None,
            pids: vec![1],
            volume,
            muted: false,
            state: SessionState::Inactive,
            is_system_sounds: false,
            session_count: 1,
        }
    }

    fn device(id: &str, volume: f32, is_default: bool) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            name: id.into(),
            form_factor: FormFactor::Speakers,
            flow: Flow::Output,
            volume,
            muted: false,
            is_default,
            is_default_communications: is_default,
            apps: vec![app(0.5)],
        }
    }

    fn input(id: &str, is_default: bool) -> DeviceInfo {
        DeviceInfo {
            flow: Flow::Input,
            form_factor: FormFactor::Microphone,
            ..device(id, 0.5, is_default)
        }
    }

    fn outputs(devices: Vec<DeviceInfo>) -> Update {
        Update::Snapshot(Snapshot {
            devices,
            inputs: Vec::new(),
        })
    }

    /// A mixer that has heard from its engine, with the commands it sends
    /// from now on. What it tells an engine that has just come up is not
    /// among them; `an_engine_that_has_just_started_is_told_about_the_boost`
    /// is about that.
    fn mixer(snapshot: Update) -> (Mixer, Receiver<Command>) {
        let (bridge, commands) = Bridge::detached();
        let mut mixer = Mixer::new(bridge);
        mixer.apply(snapshot);
        commands.try_iter().count();
        (mixer, commands)
    }

    fn device_target(id: &str) -> Target {
        Target::Device { device: id.into() }
    }

    fn output(mixer: &Mixer) -> Option<&DeviceInfo> {
        mixer.default_device(Flow::Output)
    }

    #[test]
    fn stale_echoes_do_not_move_a_held_value() {
        let (mut mixer, _commands) = mixer(outputs(vec![device("d", 0.2, true)]));
        assert!(mixer.apply_volume(&device_target("d"), 0.8));
        mixer.apply(outputs(vec![device("d", 0.5, true)]));
        assert_eq!(output(&mixer).map(|d| d.volume), Some(0.8));
        mixer.release_holds();
        mixer.apply(outputs(vec![device("d", 0.5, true)]));
        assert_eq!(output(&mixer).map(|d| d.volume), Some(0.5));
    }

    #[test]
    fn turning_up_unmutes_but_turning_down_does_not() {
        let mut muted = device("d", 0.5, true);
        muted.muted = true;
        let (mut mixer, commands) = mixer(outputs(vec![muted]));
        mixer.apply_volume(&device_target("d"), 0.4);
        assert_eq!(output(&mixer).map(|d| d.muted), Some(true));
        mixer.apply_volume(&device_target("d"), 0.6);
        assert_eq!(output(&mixer).map(|d| d.muted), Some(false));
        let sent: Vec<_> = commands.try_iter().collect();
        assert_eq!(sent.len(), 3);
        assert!(matches!(sent[1], Command::SetDeviceVolume { .. }));
        assert_eq!(
            sent[2],
            Command::SetDeviceMute {
                device: "d".into(),
                muted: false
            }
        );
    }

    #[test]
    fn turning_up_a_muted_microphone_keeps_it_muted() {
        let mut microphone = input("m", true);
        microphone.muted = true;
        let (mut mixer, commands) = mixer(Update::Snapshot(Snapshot {
            devices: Vec::new(),
            inputs: vec![microphone],
        }));
        assert!(mixer.apply_volume(&device_target("m"), 0.9));
        assert_eq!(mixer.lookup(&device_target("m")), Some((0.9, true)));
        assert_eq!(commands.try_iter().count(), 1);
    }

    #[test]
    fn apps_on_an_input_cannot_be_changed() {
        let (mut mixer, commands) = mixer(Update::Snapshot(Snapshot {
            devices: Vec::new(),
            inputs: vec![input("m", true)],
        }));
        let recorder = Target::App {
            device: "m".into(),
            app: "a".into(),
        };
        assert_eq!(mixer.lookup(&recorder), None);
        assert!(!mixer.apply_change(&recorder, Change::To(0.1)));
        assert_eq!(commands.try_iter().count(), 0);
    }

    #[test]
    fn volume_is_clamped_and_no_ops_are_not_sent() {
        let (mut mixer, commands) = mixer(outputs(vec![device("d", 1.0, true)]));
        assert!(!mixer.apply_volume(&device_target("d"), 1.4));
        assert!(!mixer.apply_volume(&device_target("missing"), 0.4));
        assert_eq!(commands.try_iter().count(), 0);
        let target = Target::App {
            device: "d".into(),
            app: "a".into(),
        };
        assert!(mixer.apply_volume(&target, -1.0));
        assert_eq!(
            commands.try_iter().next(),
            Some(Command::SetAppVolume {
                device: "d".into(),
                app: "a".into(),
                volume: 0.0
            })
        );
    }

    fn app_target(device: &str) -> Target {
        Target::App {
            device: device.into(),
            app: "a".into(),
        }
    }

    fn both(devices: Vec<DeviceInfo>, inputs: Vec<DeviceInfo>) -> Update {
        Update::Snapshot(Snapshot { devices, inputs })
    }

    #[test]
    fn without_the_boost_full_is_as_loud_as_it_gets() {
        let (mut mixer, commands) =
            mixer(both(vec![device("d", 0.9, true)], vec![input("m", true)]));
        for target in [device_target("d"), app_target("d"), device_target("m")] {
            assert_eq!(mixer.max_volume(&target), 1.0, "{target:?}");
            assert!(mixer.apply_change(&target, Change::To(1.7)));
            assert_eq!(mixer.lookup(&target).map(|it| it.0), Some(1.0));
            assert!(!mixer.apply_change(&target, Change::By(0.02)), "{target:?}");
            assert!(!mixer.apply_change(&target, Change::To(2.0)), "{target:?}");
        }
        let louder = |command: &Command| match command {
            Command::SetDeviceVolume { volume, .. } | Command::SetAppVolume { volume, .. } => {
                *volume > 1.0
            }
            other => matches!(other, Command::SetBoost(_)),
        };
        assert!(!commands.try_iter().any(|command| louder(&command)));
    }

    #[test]
    fn the_boost_lets_outputs_and_their_apps_go_up_to_twice_as_loud() {
        let (mut mixer, commands) =
            mixer(both(vec![device("d", 0.9, true)], vec![input("m", true)]));
        assert!(mixer.apply_boost(true));
        assert!(!mixer.apply_boost(true), "it is on already");
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::SetBoost(true)]
        );
        for target in [device_target("d"), app_target("d")] {
            assert_eq!(mixer.max_volume(&target), MAX_BOOST, "{target:?}");
            assert!(mixer.apply_change(&target, Change::To(1.7)));
            assert_eq!(mixer.lookup(&target).map(|it| it.0), Some(1.7));
            assert!(mixer.apply_change(&target, Change::By(0.02)));
            assert_eq!(mixer.lookup(&target).map(|it| it.0), Some(1.72));
            assert!(mixer.apply_change(&target, Change::To(2.6)));
            assert_eq!(mixer.lookup(&target).map(|it| it.0), Some(MAX_BOOST));
            assert!(!mixer.apply_change(&target, Change::By(0.02)), "{target:?}");
        }
        assert_eq!(
            commands.try_iter().last(),
            Some(Command::SetAppVolume {
                device: "d".into(),
                app: "a".into(),
                volume: MAX_BOOST
            })
        );
        // A microphone stays what it is, and so does what nobody knows.
        let microphone = device_target("m");
        assert_eq!(mixer.max_volume(&microphone), 1.0);
        assert!(mixer.apply_change(&microphone, Change::To(1.7)));
        assert_eq!(mixer.lookup(&microphone).map(|it| it.0), Some(1.0));
        assert_eq!(mixer.max_volume(&device_target("missing")), 1.0);
    }

    #[test]
    fn turning_the_boost_off_takes_everything_back_to_full() {
        let boosted = || {
            let mut device = device("d", 1.8, true);
            device.apps[0].volume = 1.3;
            outputs(vec![device, self::device("e", 0.4, false)])
        };
        let (mut mixer, commands) = mixer(outputs(vec![device("d", 0.5, true)]));
        mixer.apply_boost(true);
        mixer.apply(boosted());
        assert!(mixer.apply_volume(&device_target("e"), 1.6), "held as well");
        commands.try_iter().count();

        assert!(mixer.apply_boost(false));
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::SetBoost(false)]
        );
        let shown = |mixer: &Mixer| {
            let targets = [device_target("d"), app_target("d"), device_target("e")];
            targets.map(|target| mixer.lookup(&target).map(|it| it.0))
        };
        assert_eq!(shown(&mixer), [Some(1.0); 3]);
        // Not even with news from before the engine has heard of it.
        mixer.apply(boosted());
        assert_eq!(shown(&mixer), [Some(1.0), Some(1.0), Some(1.0)]);
        // Nor does turning it on again bring anything back.
        mixer.apply_boost(true);
        assert_eq!(shown(&mixer)[2], Some(1.0));
        mixer.release_holds();
        mixer.apply(outputs(vec![
            device("d", 1.0, true),
            device("e", 0.4, false),
        ]));
        assert_eq!(shown(&mixer)[2], Some(0.4));
    }

    #[test]
    fn an_engine_that_has_just_started_is_told_about_the_boost() {
        let (bridge, commands) = Bridge::detached();
        let mut mixer = Mixer::new(bridge);
        assert!(mixer.apply_boost(true));
        assert_eq!(commands.try_iter().count(), 0, "nobody is there yet");
        mixer.apply(outputs(vec![device("d", 0.5, true)]));
        mixer.apply(outputs(vec![device("d", 0.6, true)]));
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::SetBoost(true)]
        );
        // The next one starts without it again.
        mixer.apply(Update::Unavailable);
        mixer.apply(outputs(vec![device("d", 0.5, true)]));
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::SetBoost(true)]
        );
        // "Off" is news to it as well: only then does it repair what a
        // boost that ended badly has left turned down.
        mixer.apply(Update::Unavailable);
        assert!(mixer.apply_boost(false));
        mixer.apply(outputs(vec![device("d", 0.5, true)]));
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::SetBoost(false)]
        );
    }

    #[test]
    fn steps_start_from_the_current_value() {
        let (mut mixer, _commands) = mixer(outputs(vec![device("d", 0.643, true)]));
        let target = device_target("d");
        assert!(mixer.apply_change(&target, Change::By(0.02)));
        assert_eq!(mixer.lookup(&target), Some((0.66, false)));
        assert!(mixer.apply_change(&target, Change::By(0.02)));
        assert_eq!(mixer.lookup(&target), Some((0.68, false)));
        assert!(!mixer.apply_change(&target, Change::By(f32::NAN)));
        assert!(!mixer.apply_change(&target, Change::To(f32::INFINITY)));
        assert_eq!(mixer.lookup(&target), Some((0.68, false)));
    }

    /// Only what comes back as `true` is heard.
    #[test]
    fn a_change_that_shows_nothing_new_is_told_apart() {
        let adjust = |from: f32, change| {
            let (mut mixer, _commands) = mixer(outputs(vec![device("d", from, true)]));
            let target = device_target("d");
            mixer.shows_another(&target, |mixer| {
                mixer.apply_change(&target, change);
            })
        };
        for (from, change) in [
            (1.0, Change::By(0.02)),
            (0.0, Change::By(-0.02)),
            (1.0, Change::To(1.0)),
            (0.5, Change::To(0.5)),
            // What Windows makes of a round number, and back to that.
            (0.999_999, Change::By(0.02)),
            (0.503, Change::To(0.5)),
            (0.5, Change::By(f32::NAN)),
        ] {
            assert!(!adjust(from, change), "{from}: {change:?}");
        }
        for (from, change) in [
            (0.99, Change::By(0.02)),
            (0.01, Change::By(-0.02)),
            (0.5, Change::By(0.01)),
            (0.5, Change::To(0.6)),
        ] {
            assert!(adjust(from, change), "{from}: {change:?}");
        }
        let (mut mixer, _commands) = mixer(outputs(Vec::new()));
        let missing = device_target("d");
        assert!(!mixer.shows_another(&missing, |mixer| {
            mixer.apply_change(&missing, Change::To(0.3));
        }));
    }

    /// The same above 100 %, where the percents go on.
    #[test]
    fn a_change_above_full_is_told_apart_as_well() {
        let adjust = |from: f32, change| {
            let (mut mixer, _commands) = mixer(outputs(Vec::new()));
            mixer.apply_boost(true);
            mixer.apply(outputs(vec![device("d", from, true)]));
            let target = device_target("d");
            mixer.shows_another(&target, |mixer| {
                mixer.apply_change(&target, change);
            })
        };
        for (from, change) in [
            (2.0, Change::By(0.02)),
            (2.0, Change::To(2.0)),
            (2.0, Change::To(3.0)),
            (1.999_999, Change::By(0.02)),
            (1.503, Change::To(1.5)),
        ] {
            assert!(!adjust(from, change), "{from}: {change:?}");
        }
        for (from, change) in [
            (1.0, Change::By(0.02)),
            (1.99, Change::By(0.02)),
            (1.01, Change::By(-0.02)),
            (1.0, Change::To(2.0)),
            (2.0, Change::To(1.0)),
        ] {
            assert!(adjust(from, change), "{from}: {change:?}");
        }
    }

    #[test]
    fn a_lost_engine_leaves_no_stale_devices() {
        let (mut mixer, commands) = mixer(outputs(vec![device("d", 0.5, true)]));
        mixer.poll_peaks();
        assert!(mixer.apply(Update::Unavailable));
        assert!(output(&mixer).is_none());
        assert!(!mixer.apply_volume(&device_target("d"), 0.1));
        assert!(!mixer.apply_pick("d", Role::General));
        mixer.apply(outputs(vec![device("d", 0.5, true)]));
        commands.try_iter().count();
        mixer.poll_peaks();
        assert_eq!(commands.try_iter().count(), 1, "polling must go on");
    }

    #[test]
    fn a_picked_default_shows_at_once_and_survives_stale_news() {
        let before = || outputs(vec![device("a", 0.5, true), device("b", 0.5, false)]);
        let (mut mixer, commands) = mixer(before());
        assert!(!mixer.apply_pick("a", Role::General), "is the default");
        assert!(mixer.apply_pick("b", Role::General));
        assert_eq!(output(&mixer).map(|d| d.id.as_str()), Some("b"));
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::SetDefaultDevice {
                flow: Flow::Output,
                device: "b".into()
            }]
        );
        mixer.apply(before());
        assert_eq!(output(&mixer).map(|d| d.id.as_str()), Some("b"));
        // In the end what counts is what Windows says.
        mixer.release_holds();
        mixer.apply(before());
        assert_eq!(output(&mixer).map(|d| d.id.as_str()), Some("a"));
    }

    /// The names do not matter, only the ids: a virtual device may well exist
    /// as output and input under the same name.
    #[test]
    fn each_flow_and_role_has_its_own_default() {
        let (mut mixer, commands) = mixer(Update::Snapshot(Snapshot {
            devices: vec![device("a", 0.5, true), device("b", 0.5, false)],
            inputs: vec![input("m", true), input("n", false)],
        }));
        assert!(mixer.apply_pick("n", Role::General));
        assert!(mixer.apply_pick("b", Role::Calls));
        assert_eq!(output(&mixer).map(|d| d.id.as_str()), Some("a"));
        let microphone = mixer.default_device(Flow::Input).expect("exists");
        assert_eq!(microphone.id, "n");
        assert!(!microphone.is_default_communications);
        assert!(
            mixer
                .device("b")
                .is_some_and(|d| { d.is_default_communications && !d.is_default })
        );
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [
                Command::SetDefaultDevice {
                    flow: Flow::Input,
                    device: "n".into()
                },
                Command::SetCommunicationsDevice {
                    flow: Flow::Output,
                    device: "b".into()
                }
            ]
        );
    }

    #[test]
    fn only_devices_with_something_to_show_are_watched() {
        let recording = |mut device: DeviceInfo| {
            device.apps[0].state = SessionState::Active;
            device
        };
        let snapshot = |microphone| {
            Update::Snapshot(Snapshot {
                devices: vec![
                    device("a", 0.5, true),
                    recording(device("b", 0.5, false)),
                    device("c", 0.5, false),
                ],
                inputs: vec![microphone, recording(input("n", false))],
            })
        };
        let (mut mixer, _commands) = mixer(snapshot(input("m", true)));
        assert_eq!(mixer.watched(), ["a", "b"]);
        mixer.apply(snapshot(recording(input("m", true))));
        assert_eq!(mixer.watched(), ["a", "b", "m"]);
    }

    fn app_ref(device: &str) -> AppRef {
        AppRef {
            device: device.into(),
            app: "a".into(),
        }
    }

    fn answer(request: u64, route: Option<Route>) -> Update {
        Update::Route { request, route }
    }

    #[test]
    fn a_route_is_known_only_once_it_is_certain() {
        let (mut mixer, commands) = mixer(outputs(vec![device("d", 0.5, true)]));
        let app = app_ref("d");
        assert_eq!(mixer.route(&app), None, "nobody has asked");
        mixer.ask_route(app.clone());
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::QueryRoute {
                app: app.clone(),
                request: 1
            }]
        );
        assert_eq!(mixer.route(&app), None, "no answer yet");
        assert!(mixer.apply(answer(1, Some(Route::Default))));
        assert_eq!(mixer.route(&app), Some(&Route::Default));
        assert_eq!(mixer.route(&app_ref("e")), None);
        // Its processes disagree by now.
        mixer.ask_route(app.clone());
        assert_eq!(mixer.route(&app), None);
        mixer.apply(answer(2, None));
        assert_eq!(mixer.route(&app), None);
    }

    #[test]
    fn an_answer_from_before_a_choice_does_not_count() {
        let (mut mixer, _commands) = mixer(outputs(vec![device("d", 0.5, true)]));
        let app = app_ref("d");
        let chosen = Route::Device("e".into());
        // Opened, chosen and opened again before the first answer is there.
        mixer.ask_route(app.clone());
        mixer.route_app(app.clone(), chosen.clone());
        assert!(!mixer.apply(answer(1, Some(Route::Default))));
        mixer.ask_route(app.clone());
        assert!(!mixer.apply(answer(1, Some(Route::Default))));
        assert_eq!(mixer.route(&app), None);
        assert!(mixer.apply(answer(2, Some(chosen.clone()))));
        assert_eq!(mixer.route(&app), Some(&chosen));
    }

    #[test]
    fn choosing_a_route_moves_nothing_by_itself() {
        let (mut mixer, commands) = mixer(outputs(vec![
            device("d", 0.5, true),
            DeviceInfo {
                apps: Vec::new(),
                ..device("e", 0.5, false)
            },
        ]));
        let app = app_ref("d");
        mixer.ask_route(app.clone());
        mixer.apply(answer(1, Some(Route::Default)));
        commands.try_iter().count();
        mixer.route_app(app.clone(), Route::Default);
        assert_eq!(commands.try_iter().count(), 1, "sent in any case");

        let route = Route::Device("e".into());
        mixer.route_app(app.clone(), route.clone());
        assert_eq!(
            commands.try_iter().collect::<Vec<_>>(),
            [Command::RouteApp {
                app: app.clone(),
                route: route.clone()
            }]
        );
        assert_eq!(mixer.route(&app), None, "not certain any more");
        let apps = |mixer: &Mixer| -> Vec<_> {
            (mixer.devices(Flow::Output).iter())
                .map(|d| d.apps.len())
                .collect()
        };
        assert_eq!(apps(&mixer), [1, 0]);
    }

    #[test]
    fn a_rejected_route_is_news_once() {
        let (mut mixer, _commands) = mixer(outputs(vec![device("d", 0.5, true)]));
        let app = app_ref("d");
        assert_eq!(mixer.take_rejected_route(), None);
        assert!(mixer.apply(Update::RouteRejected(app.clone())));
        assert_eq!(mixer.take_rejected_route(), Some(app.clone()));
        assert_eq!(mixer.take_rejected_route(), None);
        // The next attempt starts over.
        mixer.apply(Update::RouteRejected(app.clone()));
        mixer.route_app(app.clone(), Route::Default);
        assert_eq!(mixer.take_rejected_route(), None);
        mixer.apply(Update::RouteRejected(app));
        mixer.apply(Update::Unavailable);
        assert_eq!(mixer.take_rejected_route(), None);
    }

    #[test]
    fn only_one_peak_request_is_outstanding() {
        let (mut mixer, commands) = mixer(outputs(vec![device("d", 0.5, true)]));
        mixer.poll_peaks();
        mixer.poll_peaks();
        assert_eq!(commands.try_iter().count(), 1);
        mixer.apply(Update::Peaks(Vec::new()));
        mixer.poll_peaks();
        assert_eq!(commands.try_iter().count(), 1);
    }
}
