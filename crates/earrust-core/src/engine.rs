//! The audio engine thread and its public handle.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, LazyLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use earrust_boost::{Booster, ProcessTable, Source, process_started};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{E_INVALIDARG, ERROR_TIMEOUT, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_UNSUPPORTED_FORMAT, AudioSessionState, AudioSessionStateActive, AudioSessionStateExpired,
    DEVICE_STATE_ACTIVE, EDataFlow, ERole, EndpointFormFactor, IAudioSessionControl, IAudioSessionControl2,
    IAudioSessionEvents, IAudioSessionManager2, IAudioSessionNotification, IMMDevice, IMMDeviceEnumerator,
    IMMEndpoint, IMMNotificationClient, ISimpleAudioVolume, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor,
    eAll, eCapture, eCommunications, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::core::{AgileReference, GUID, HSTRING, Interface};

use crate::app_info::{choose_display_name, process_image_path, resolve_indirect_string};
use crate::boost::{
    self, AppLevels, Candidate, Live, Mode, Namings, Presence, ReadBack, Sources, Step, Whereabouts,
};
use crate::com::{ComGuard, take_pwstr};
use crate::error::{Error, Result};
use crate::model::{AppInfo, AppPeak, AudioEvent, DeviceInfo, DevicePeak, Flow, FormFactor, SessionState, Snapshot};
use crate::notify::{
    DeviceNotifier, EndpointVolumeNotifier, EventContext, SessionChange, SessionCreatedNotifier, SessionNotifier,
};
use crate::ownership::Ownership;
use crate::policy::{self, AppRouting, DefaultUse};
use crate::volume::{SessionLevel, move_group};

/// Everything the engine thread reacts to: requests from the public handle and
/// notifications forwarded by the COM callbacks.
pub(crate) enum Msg {
    Snapshot(Sender<Snapshot>),
    Peaks(Sender<Vec<DevicePeak>>),
    PeaksFor { device_id: String, reply: Sender<Result<DevicePeak>> },
    SetDeviceVolume { device_id: String, volume: f32, reply: Sender<Result<()>> },
    SetDeviceMute { device_id: String, muted: bool, reply: Sender<Result<()>> },
    SetAppVolume { device_id: String, app_key: String, volume: f32, reply: Sender<Result<()>> },
    SetAppMute { device_id: String, app_key: String, muted: bool, reply: Sender<Result<()>> },
    SetDefaultDevice { device_id: String, default_use: DefaultUse, reply: Sender<Result<()>> },
    RouteApp { pid: u32, device_id: Option<String>, reply: Sender<Result<()>> },
    AppRoute { pid: u32, reply: Sender<Result<Option<String>>> },
    SetBoost { enabled: bool, reply: Sender<Result<()>> },
    Shutdown,

    DeviceAdded(String),
    DeviceRemoved(String),
    DeviceRenamed(String),
    DefaultDeviceChanged,
    DeviceVolumeChanged { device_id: String, context: Option<GUID> },
    SessionCreated { device_id: String, session: AgileReference<IAudioSessionControl> },
    SessionChanged { device_id: String, token: u64, change: SessionChange },
    /// What the booster of a device reports, from its own thread. `list` is
    /// the number of the list of sources it had taken in last when it said
    /// so, and `arming` how many times it had been armed.
    Boost { device_id: String, generation: u64, list: u64, arming: u64, event: earrust_boost::Event },
    /// Time to ask again whether the boost is ours to manage.
    BoostOwnership,
}

/// The name of the thread that every COM object of an engine lives on. A host
/// that has to know whether it is on that thread, as a panic hook does that
/// must not wait for the engine from inside it, compares with this.
pub const ENGINE_THREAD: &str = "earrust-audio";

/// How long the engine waits before it asks again for a boost that another
/// engine owns. That one is an EarRust about to be replaced by an update, so it
/// is a matter of seconds.
const OWNERSHIP_RETRY: Duration = Duration::from_secs(1);

/// How long the engine waits for a booster to say that it has stopped playing
/// a source, before a session of that source gets a level that is not its
/// marker. The booster looks at what it is told every few milliseconds while
/// it plays, and every tenth of a second at the latest. One that takes longer
/// is stuck, and is ended as a whole instead.
const DISARM_PATIENCE: Duration = Duration::from_millis(200);

/// Handle to the audio engine. Cheap to call from any thread; dropping it stops
/// the engine thread.
///
/// The process hosting the engine never appears among the apps, so its own
/// metering streams do not show up. If it plays audio, it will not see itself.
/// The same goes for every other copy of its program.
pub struct AudioEngine {
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    /// Starts the engine thread and returns the handle together with the
    /// channel on which change notifications arrive.
    pub fn start() -> Result<(Self, Receiver<AudioEvent>)> {
        let (tx, rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();

        let engine_tx = tx.clone();
        let thread = std::thread::Builder::new()
            .name(ENGINE_THREAD.into())
            .spawn(move || run(rx, engine_tx, event_tx, ready_tx))
            .map_err(|_| Error::EngineStopped)?;

        ready_rx.recv().map_err(|_| Error::EngineStopped)??;
        Ok((Self { tx, thread: Some(thread) }, event_rx))
    }

    /// Current devices and the apps playing on or recording from them.
    pub fn snapshot(&self) -> Result<Snapshot> {
        self.request(Msg::Snapshot)
    }

    /// Current peak meter values of the playback devices; meant to be polled at
    /// UI frame rate.
    pub fn peaks(&self) -> Result<Vec<DevicePeak>> {
        self.request(Msg::Peaks)
    }

    /// Like [`peaks`](Self::peaks), but reads only the given device, playback or
    /// recording, and its apps.
    pub fn peaks_for(&self, device_id: &str) -> Result<DevicePeak> {
        self.request(|reply| Msg::PeaksFor { device_id: device_id.into(), reply })?
    }

    /// Sets a device's master volume: a linear scalar, clamped to 0.0–1.0, or
    /// to 0.0–[`MAX_BOOST`](crate::volume::MAX_BOOST) on a playback device
    /// while [boost](Self::set_boost) is on. What lies above 1.0 is added by a
    /// booster to every app on the device that can be boosted, see
    /// [`set_app_volume`](Self::set_app_volume); if it cannot be started, this
    /// fails and the device is at 1.0.
    pub fn set_device_volume(&self, device_id: &str, volume: f32) -> Result<()> {
        self.request(|reply| Msg::SetDeviceVolume { device_id: device_id.into(), volume, reply })?
    }

    pub fn set_device_mute(&self, device_id: &str, muted: bool) -> Result<()> {
        self.request(|reply| Msg::SetDeviceMute { device_id: device_id.into(), muted, reply })?
    }

    /// Sets an app's volume on a device. The app's loudest session lands on
    /// `volume` (linear scalar, clamped to 0.0–1.0) and the others are scaled
    /// along with it, so their balance is kept and none ends up above `volume`.
    /// An app at zero comes back with the balance it had before it was turned
    /// down, unless another program set the levels in the meantime.
    ///
    /// While [boost](Self::set_boost) is on, `volume` is clamped to
    /// 0.0–[`MAX_BOOST`](crate::volume::MAX_BOOST) instead. Above 1.0 the
    /// sessions are set as for 1.0 and a booster plays the app. It has one
    /// gain for everything a process and the processes it started play. So
    /// while an app is boosted, also by the level of its device, the balance
    /// between its sessions is not heard. And an app whose process started
    /// others that play on the device is only boosted while their apps are
    /// set to the same level as it is. Otherwise those it started are
    /// boosted without it.
    ///
    /// An app that cannot be boosted is played by Windows as before, without
    /// what the level of its device adds above 1.0. Set above 1.0, it comes
    /// back to 1.0 and [`AudioEvent::AppsChanged`] says so; that also happens
    /// to an app that was boosted when it cannot be any more. This concerns
    /// the system sounds, an app whose capture failed, an app that started
    /// others which do not ask for the same, an app that plays on several
    /// devices, or started one that does, because a capture would bring all
    /// of that to this device, and an app that the booster keeps finding
    /// louder than its sessions were set. If the booster cannot be started,
    /// this fails and the app is at 1.0.
    ///
    /// Recording devices are refused with [`Error::InputAppControl`]: there
    /// Windows would move the level of the device itself, and with it that of
    /// every app recording from it.
    pub fn set_app_volume(&self, device_id: &str, app_key: &str, volume: f32) -> Result<()> {
        self.request(|reply| Msg::SetAppVolume {
            device_id: device_id.into(),
            app_key: app_key.into(),
            volume,
            reply,
        })?
    }

    /// Mutes every session of an app on a device. Recording devices are refused,
    /// see [`set_app_volume`](Self::set_app_volume).
    pub fn set_app_mute(&self, device_id: &str, app_key: &str, muted: bool) -> Result<()> {
        self.request(|reply| Msg::SetAppMute { device_id: device_id.into(), app_key: app_key.into(), muted, reply })?
    }

    /// Makes a device the system default for its flow, playback or recording.
    /// The default for communications is left alone.
    pub fn set_default_device(&self, device_id: &str) -> Result<()> {
        self.set_default(device_id, DefaultUse::General)
    }

    /// Makes a device the default for communications in its flow, and only that.
    pub fn set_default_communications_device(&self, device_id: &str) -> Result<()> {
        self.set_default(device_id, DefaultUse::Communications)
    }

    fn set_default(&self, device_id: &str, default_use: DefaultUse) -> Result<()> {
        self.request(|reply| Msg::SetDefaultDevice { device_id: device_id.into(), default_use, reply })?
    }

    /// Pins a process to a playback device, or back to the default with `None`.
    /// Recording devices are not accepted.
    pub fn route_app(&self, pid: u32, device_id: Option<&str>) -> Result<()> {
        self.request(|reply| Msg::RouteApp { pid, device_id: device_id.map(Into::into), reply })?
    }

    /// The device a process is pinned to, or `None` when it follows the default.
    pub fn app_route(&self, pid: u32) -> Result<Option<String>> {
        self.request(|reply| Msg::AppRoute { pid, reply })?
    }

    /// Allows or forbids levels above 1.0, up to
    /// [`MAX_BOOST`](crate::volume::MAX_BOOST), on playback devices and their
    /// apps. Off when the engine starts. Switching it off brings every level
    /// above 1.0 back to 1.0.
    ///
    /// What lies above 1.0 is played by a booster: it captures the app and
    /// plays it again, amplified. Meanwhile the app's own sessions are held
    /// at a level nobody hears, about a millionth, and the booster makes up
    /// for it: Windows hands out the sound of an app behind the level of its
    /// sessions.
    ///
    /// When a booster takes an app over for the first time, it is told the
    /// level that the sessions of the app had until then, as Windows gives
    /// it at that moment, and plays what still arrives at that level
    /// instead of throwing it away until the new level has arrived. The
    /// app is not heard for a moment all the same, until its copy has made
    /// its way to the device: 26 to 36 ms on the one computer where it was
    /// measured. Where the new level arrives in the sound, one to three
    /// milliseconds are missing, and for a tenth of a second from there the
    /// copy is held to twice the loudness the app had right before it, or
    /// to half of full scale where that is more, so that a sound which sets
    /// in louder than both is too quiet at first: by 6 dB at the most while
    /// the app stays within full scale. That holds for an app whose
    /// sessions were all at one level of at least 0.5. In every other case,
    /// and whenever a booster takes an app over again, after a session of
    /// the app went, came with another level or was set by another
    /// program, the app is silent for a moment, about a fifth of a second.
    /// That is an estimate: it was 120 to 160 ms where it was measured,
    /// with a wait in the booster that was 50 ms shorter than it is now.
    ///
    /// An app that its booster has to take over again more than six times
    /// in half a minute is not boosted any more. Taking it over for the
    /// first time, after a level above 1.0 was set, does not count, however
    /// often that is done. Neither is an app boosted any more that its
    /// booster finds louder than its level allows without a session that
    /// explains it: twice in five minutes after it had come down to its
    /// level, or once when it never came down to it in the half second
    /// after the booster took it over. Such an app plays by itself, at most at
    /// 1.0, and [`AudioEvent::AppsChanged`] says so. It stays like that
    /// until its process has ended or until the boost is switched off
    /// here: switched on again, every app is tried anew. Nothing else
    /// brings it back: not a booster that ends for another reason, and not
    /// the app closing its sessions and opening new ones, which a player
    /// may do for every track. Only of a process that Windows tells
    /// nothing about, so that nobody knows whether it has ended, five
    /// minutes without a session on the device are taken for its end.
    ///
    /// The sessions get their level back when the boost of the app ends and
    /// when the engine is dropped, but not when the process ends without
    /// dropping it; then the apps stay silent until an engine puts them
    /// right.
    ///
    /// That happens here as well: from the first call on, whether it allows or
    /// forbids, the engine gives every session its level back that it finds
    /// at such a level without a booster of its own playing it. An engine
    /// that was never told leaves such a session alone and reports its level
    /// as nearly zero, because it may belong to another process that is
    /// boosting right now. So the one program that manages the boost calls
    /// this once when it starts, and a program that only looks never does.
    ///
    /// Only one engine per logon session manages the boost. While another one
    /// does, in a process that has called this before, the call is noted and
    /// takes effect when that engine is gone; until then this one stops at 1.0
    /// and leaves such sessions alone, and the events named below tell
    /// when that is over.
    ///
    /// When a booster cannot be started, stops by itself or does not answer,
    /// its device and the apps on it go back to at most 1.0, and
    /// [`AudioEvent::DeviceVolumeChanged`] and [`AudioEvent::AppsChanged`] say
    /// so. It is not started again before a level above 1.0 is set again.
    pub fn set_boost(&self, enabled: bool) -> Result<()> {
        self.request(|reply| Msg::SetBoost { enabled, reply })?
    }

    fn request<T>(&self, build: impl FnOnce(Sender<T>) -> Msg) -> Result<T> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx.send(build(reply_tx)).map_err(|_| Error::EngineStopped)?;
        reply_rx.recv().map_err(|_| Error::EngineStopped)
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(rx: Receiver<Msg>, tx: Sender<Msg>, events: Sender<AudioEvent>, ready: Sender<Result<()>>) {
    // Declared first so it is dropped last, after every COM object in `engine`.
    let _com = match ComGuard::new() {
        Ok(guard) => guard,
        Err(e) => {
            let _ = ready.send(Err(e.into()));
            return;
        }
    };
    // Rebound so that messages still queued at shutdown, which may hold COM
    // references, are dropped before COM is uninitialized.
    let rx = rx;
    let mut engine = match Engine::new(tx, events) {
        Ok(engine) => engine,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let _ = ready.send(Ok(()));

    while let Ok(msg) = rx.recv() {
        if engine.handle(msg).is_break() {
            break;
        }
    }
}

struct Engine {
    tx: Sender<Msg>,
    /// Passed to every volume change we make, to recognize its echo.
    context: EventContext,
    events: Sender<AudioEvent>,
    enumerator: IMMDeviceEnumerator,
    notifier: IMMNotificationClient,
    devices: Vec<Device>,
    output_defaults: Defaults,
    input_defaults: Defaults,
    /// Created on first use; `None` until then or when the OS does not offer it.
    routing: Option<AppRouting>,
    state_check: StateCheck,
    /// What the host has said about levels above 1.0, see
    /// [`AudioEngine::set_boost`].
    asked: Mode,
    /// What the devices work with: `asked` once the boost is ours to manage,
    /// and before that as if nothing had been said.
    boost: Mode,
    /// Our claim to manage the boost. Made when the host first speaks of it.
    ownership: Option<Ownership>,
    /// Whether a thread is waiting to have us ask for the boost again.
    ownership_retry: bool,
    /// By the id of a device that was removed: the levels of the apps it left
    /// at a marker, for the day it comes back.
    returning: HashMap<String, AppLevels>,
    /// On which device each process plays, for the boost.
    whereabouts: Whereabouts,
}

impl Engine {
    fn new(tx: Sender<Msg>, events: Sender<AudioEvent>) -> Result<Self> {
        unsafe {
            let context = EventContext::new()?;
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let notifier: IMMNotificationClient = DeviceNotifier { tx: tx.clone() }.into();
            enumerator.RegisterEndpointNotificationCallback(&notifier)?;

            let mut engine = Self {
                tx,
                context,
                events,
                enumerator,
                notifier,
                devices: Vec::new(),
                output_defaults: Defaults::default(),
                input_defaults: Defaults::default(),
                routing: None,
                state_check: StateCheck::default(),
                asked: Mode::default(),
                boost: Mode::default(),
                ownership: None,
                ownership_retry: false,
                returning: HashMap::new(),
                whereabouts: Whereabouts::default(),
            };

            let endpoints = engine.enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE)?;
            for i in 0..endpoints.GetCount()? {
                // A device can vanish between enumeration and activation; skip it.
                let created = endpoints.Item(i).map_err(Error::from).and_then(|device| {
                    Device::new(device, &engine.tx, engine.context, engine.boost, AppLevels::default())
                });
                if let Ok(device) = created {
                    engine.devices.push(device);
                }
            }
            engine.output_defaults = engine.query_defaults(Flow::Output);
            engine.input_defaults = engine.query_defaults(Flow::Input);
            Ok(engine)
        }
    }

    fn handle(&mut self, msg: Msg) -> ControlFlow<()> {
        match msg {
            Msg::Shutdown => return ControlFlow::Break(()),
            Msg::Snapshot(reply) => {
                let _ = reply.send(self.snapshot());
            }
            Msg::Peaks(reply) => {
                self.check_states(Instant::now());
                let outputs = self.devices.iter().filter(|d| d.flow == Flow::Output);
                let _ = reply.send(outputs.map(Device::peaks).collect());
            }
            Msg::PeaksFor { device_id, reply } => {
                self.check_states(Instant::now());
                let _ = reply.send(self.device_mut(&device_id).map(|d| d.peaks()));
            }
            Msg::SetDeviceVolume { device_id, volume, reply } => {
                let context = self.context;
                let set = self.device_mut(&device_id).and_then(|d| d.set_volume(volume, &context));
                let _ = reply.send(set.and(self.sync_boost(&device_id)));
            }
            Msg::SetDeviceMute { device_id, muted, reply } => {
                let context = self.context;
                let _ = reply.send(self.device_mut(&device_id).and_then(|d| d.set_mute(muted, &context)));
            }
            Msg::SetAppVolume { device_id, app_key, volume, reply } => {
                let context = self.context;
                let set = self.device_mut(&device_id).and_then(|d| d.set_app_volume(&app_key, volume, &context));
                // Also after a session that failed: the others have changed.
                let synced = self.sync_boost(&device_id);
                if synced.is_ok() && matches!(set, Ok(AppSet::Capped)) {
                    // Nobody else tells the UI that the app is not where it was put.
                    self.emit(AudioEvent::AppsChanged { device_id });
                }
                let _ = reply.send(set.and(synced));
            }
            Msg::SetAppMute { device_id, app_key, muted, reply } => {
                let context = self.context;
                // Nothing for a booster to follow: a capture is taken behind
                // the mute, so a muted app is silent in its copy as well.
                let _ = reply.send(self.device_mut(&device_id).and_then(|d| d.set_app_mute(&app_key, muted, &context)));
            }
            Msg::SetDefaultDevice { device_id, default_use, reply } => {
                let result =
                    self.device_mut(&device_id).and_then(|d| policy::set_default_endpoint(&d.id, default_use));
                let _ = reply.send(result);
            }
            Msg::RouteApp { pid, device_id, reply } => {
                let _ = reply.send(self.route_app(pid, device_id.as_deref()));
            }
            Msg::AppRoute { pid, reply } => {
                // Pid 0 is the system sounds session, which always follows the default.
                let route = if pid == 0 { Ok(None) } else { self.routing().and_then(|r| r.get(pid)) };
                let _ = reply.send(route);
            }
            Msg::SetBoost { enabled, reply } => {
                self.asked = Mode::told(enabled);
                self.settle_boost();
                let _ = reply.send(Ok(()));
            }
            Msg::BoostOwnership => {
                self.ownership_retry = false;
                self.settle_boost();
            }

            Msg::DeviceAdded(id) => self.on_device_added(&id),
            Msg::DeviceRemoved(id) => {
                if let Some(index) = self.devices.iter().position(|d| d.id == id) {
                    let device = self.devices.remove(index);
                    // Its sessions may be out of reach already when it tries
                    // to give them their levels back.
                    let levels = device.levels_for_return();
                    if !levels.is_empty() {
                        self.returning.insert(id, levels);
                    }
                    drop(device);
                    // What played there as well may be boosted elsewhere now.
                    let _ = self.sync_boost("");
                    self.emit(AudioEvent::DevicesChanged);
                    self.refresh_defaults();
                }
            }
            Msg::DeviceRenamed(id) => {
                if let Ok(device) = self.device_mut(&id)
                    && let Some(name) = read_friendly_name(&device.device)
                    && name != device.name
                {
                    device.name = name;
                    self.emit(AudioEvent::DevicesChanged);
                }
            }
            Msg::DefaultDeviceChanged => self.refresh_defaults(),
            Msg::DeviceVolumeChanged { ref device_id, context }
            | Msg::SessionChanged { ref device_id, change: SessionChange::Volume(context), .. }
                if self.is_settled_echo(device_id, context) => {}
            Msg::DeviceVolumeChanged { device_id, .. } => {
                if let Ok(device) = self.device_mut(&device_id)
                    && device.refresh_levels().unwrap_or(false)
                {
                    let (volume, muted) = (device.level(), device.muted);
                    self.emit(AudioEvent::DeviceVolumeChanged { device_id, volume, muted });
                }
            }
            Msg::SessionCreated { device_id, session } => {
                let tx = self.tx.clone();
                if let Ok(device) = self.device_mut(&device_id)
                    && let Ok(control) = session.resolve()
                    && device.add_session(control, &tx)
                {
                    // A booster that fails here has told the UI by itself.
                    let _ = self.sync_boost(&device_id);
                    self.emit(AudioEvent::AppsChanged { device_id });
                }
            }
            Msg::SessionChanged { device_id, token, change } => {
                if let Ok(device) = self.device_mut(&device_id)
                    && device.apply_session_change(token, change)
                {
                    let _ = self.sync_boost(&device_id);
                    self.emit(AudioEvent::AppsChanged { device_id });
                }
            }
            Msg::Boost { device_id, generation, list, arming, event } => {
                self.on_boost_event(&device_id, generation, list, arming, event);
            }
        }
        ControlFlow::Continue(())
    }

    fn emit(&self, event: AudioEvent) {
        // Nobody listening is fine; the engine keeps serving requests.
        let _ = self.events.send(event);
    }

    /// Tells the UI that the level of a device and those of its apps are not
    /// what it last heard, for a reason it cannot know.
    fn emit_levels(&self, device_id: &str) {
        let Some(device) = self.devices.iter().find(|d| d.id == device_id) else { return };
        let (device_id, volume, muted) = (device_id.to_owned(), device.level(), device.muted);
        self.emit(AudioEvent::DeviceVolumeChanged { device_id: device_id.clone(), volume, muted });
        self.emit(AudioEvent::AppsChanged { device_id });
    }

    /// Puts into effect what the host said about the boost, provided the
    /// boost is ours to manage. If it is not yet, asks again in a moment.
    fn settle_boost(&mut self) {
        if !self.asked.owns_markers() {
            return;
        }
        if self.ownership.is_none() {
            self.ownership = Ownership::new().ok();
        }
        // Without a claim there is no boost: better none than two engines
        // that undo each other.
        if !self.ownership.as_mut().is_some_and(Ownership::acquire) {
            if !self.ownership_retry {
                let tx = self.tx.clone();
                self.ownership_retry = spawn_delayed(OWNERSHIP_RETRY, move || {
                    let _ = tx.send(Msg::BoostOwnership);
                });
            }
            return;
        }
        let mode = self.asked;
        self.boost = mode;
        let changed: Vec<String> =
            self.devices.iter_mut().filter_map(|d| d.set_boost_mode(mode).then(|| d.id.clone())).collect();
        for device_id in changed {
            self.emit_levels(&device_id);
        }
        let _ = self.sync_boost("");
    }

    /// Lets the boosters follow what changed on a device. All playback
    /// devices are gone through, see [`Device::sync_boost`]: whether a process
    /// can be captured on one depends on where else it plays.
    ///
    /// Returns what became of the device that was named. A boost that ends
    /// here, or an app that cannot be boosted any more, is something nobody
    /// asked for, so the UI is told.
    fn sync_boost(&mut self, device_id: &str) -> Result<()> {
        if !self.boost.owns_markers() {
            return Ok(());
        }
        let outputs = || self.devices.iter().filter(|d| d.flow == Flow::Output);
        let presence: Vec<Presence> = outputs().flat_map(Device::presence).collect();
        self.whereabouts.observe(&presence);
        let elsewhere: Vec<Vec<u32>> = outputs().map(|d| self.whereabouts.elsewhere(&presence, &d.id)).collect();

        let mut outcome = Ok(());
        let mut capped = Vec::new();
        let mut ended = Vec::new();
        for (device, elsewhere) in self.devices.iter_mut().filter(|d| d.flow == Flow::Output).zip(elsewhere) {
            device.boost.elsewhere = elsewhere;
            // A boost that ended on the way here, see `Device::drop_session`.
            let broke = std::mem::take(&mut device.boost.broke);
            match device.sync_boost() {
                Ok(_) if broke => ended.push(device.id.clone()),
                Ok(false) => {}
                Ok(true) => capped.push(device.id.clone()),
                Err(error) => {
                    ended.push(device.id.clone());
                    if device.id == device_id {
                        outcome = Err(error);
                    }
                }
            }
        }
        for device_id in capped {
            self.emit(AudioEvent::AppsChanged { device_id });
        }
        for device_id in ended {
            self.emit_levels(&device_id);
        }
        outcome
    }

    fn on_boost_event(
        &mut self,
        device_id: &str,
        generation: u64,
        list: u64,
        arming: u64,
        event: earrust_boost::Event,
    ) {
        use earrust_boost::Event::{Failed, Started, Stopped, Tripped};

        let Ok(device) = self.device_mut(device_id) else { return };
        // A booster that was dropped may still have had something to say.
        if !device.is_boosted_by(generation) {
            return;
        }
        // And so may this one, about a capture that it has closed since.
        let source = match event {
            Started { pid } | Tripped { pid, .. } | Failed { pid } => Some(pid),
            Stopped => None,
        };
        if source.is_some_and(|pid| !device.is_captured_since(pid, list)) {
            return;
        }
        match event {
            earrust_boost::Event::Started { pid } => {
                if device.on_source_started(pid) {
                    // Marks its sessions and arms the booster. No level that
                    // is reported changes with that.
                    let _ = self.sync_boost(device_id);
                }
            }
            earrust_boost::Event::Tripped { pid, settled } => {
                if device.on_source_tripped(pid, arming, settled) {
                    let _ = self.sync_boost(device_id);
                    // What tripped it may have been a level from outside or
                    // a session that is new here, and it may have been
                    // given up.
                    self.emit(AudioEvent::AppsChanged { device_id: device_id.to_owned() });
                }
            }
            earrust_boost::Event::Failed { pid } => {
                if device.on_source_failed(pid) {
                    let _ = self.sync_boost(device_id);
                    self.emit(AudioEvent::AppsChanged { device_id: device_id.to_owned() });
                }
            }
            earrust_boost::Event::Stopped => {
                // Not tried again: a stream that ended once would end again,
                // and each try would leave the apps silent for a moment.
                device.end_boost();
                self.emit_levels(device_id);
            }
        }
    }

    /// Now and then compares the states we were told about with those Windows
    /// reports. A notification that got lost would otherwise keep the meter of a
    /// playing app dark until it stops and starts again.
    ///
    /// All devices take part: what the UI polls depends on these very states.
    fn check_states(&mut self, now: Instant) {
        if !self.state_check.is_due(now) {
            return;
        }
        let mut missed = Vec::new();
        for device in &self.devices {
            for session in &device.sessions {
                let reported = unsafe { session.control.GetState() }.ok();
                if let Some(state) = missed_state(session.state, reported) {
                    let (device_id, token) = (device.id.clone(), session.token);
                    missed.push(Msg::SessionChanged { device_id, token, change: SessionChange::State(state) });
                }
            }
        }
        for msg in missed {
            // As if the notification had come after all; it never ends the loop.
            let _ = self.handle(msg);
        }
    }

    fn device_mut(&mut self, id: &str) -> Result<&mut Device> {
        self.devices.iter_mut().find(|d| d.id == id).ok_or_else(|| Error::DeviceNotFound(id.to_owned()))
    }

    /// Whether a volume notification echoes our own change and has no news. The
    /// cache was updated when we made the change, so the echo can only be older.
    ///
    /// Not so on inputs: there Windows ties the level of a session to that of the
    /// device, so setting the device moves its sessions too, and their echoes are
    /// news.
    fn is_settled_echo(&self, device_id: &str, context: Option<GUID>) -> bool {
        self.context.is_own(context)
            && self.devices.iter().find(|d| d.id == device_id).is_none_or(|d| d.flow == Flow::Output)
    }

    fn query_defaults(&self, flow: Flow) -> Defaults {
        let query = |role: ERole| unsafe {
            let device = self.enumerator.GetDefaultAudioEndpoint(to_data_flow(flow), role).ok()?;
            device.GetId().ok().map(|id| take_pwstr(id))
        };
        Defaults { multimedia: query(eMultimedia), communications: query(eCommunications) }
    }

    fn refresh_defaults(&mut self) {
        let outputs = self.query_defaults(Flow::Output);
        let inputs = self.query_defaults(Flow::Input);
        let changes = self
            .output_defaults
            .changes_to(&outputs, Flow::Output)
            .chain(self.input_defaults.changes_to(&inputs, Flow::Input))
            .collect::<Vec<_>>();
        self.output_defaults = outputs;
        self.input_defaults = inputs;
        for event in changes {
            self.emit(event);
        }
    }

    fn on_device_added(&mut self, id: &str) {
        if self.devices.iter().any(|d| d.id == id) {
            return;
        }
        let device = unsafe {
            let Ok(device) = self.enumerator.GetDevice(&HSTRING::from(id)) else { return };
            if device.GetState() != Ok(DEVICE_STATE_ACTIVE) {
                return;
            }
            device
        };
        let levels = self.returning.get(id).cloned().unwrap_or_default();
        if let Ok(device) = Device::new(device, &self.tx, self.context, self.boost, levels) {
            self.returning.remove(id);
            self.devices.push(device);
            // What plays here as well must not be captured elsewhere.
            let _ = self.sync_boost(id);
            self.emit(AudioEvent::DevicesChanged);
            self.refresh_defaults();
        }
    }

    fn routing(&mut self) -> Result<&AppRouting> {
        if self.routing.is_none() {
            self.routing = Some(AppRouting::new()?);
        }
        self.routing.as_ref().ok_or(Error::RoutingUnavailable)
    }

    fn route_app(&mut self, pid: u32, device_id: Option<&str>) -> Result<()> {
        // The policy service accepts ids of devices that do not exist and the app
        // then goes silent, so only ever hand it an output we know is active.
        if pid == 0 {
            return Err(Error::NotRoutable);
        }
        if let Some(id) = device_id
            && self.device_mut(id)?.flow != Flow::Output
        {
            return Err(Error::DeviceNotFound(id.to_owned()));
        }
        self.routing()?.set(pid, device_id)
    }

    fn snapshot(&self) -> Snapshot {
        let list = |flow: Flow, defaults: &Defaults| {
            let mut devices: Vec<DeviceInfo> =
                self.devices.iter().filter(|d| d.flow == flow).map(|d| d.info(defaults)).collect();
            devices.sort_by_cached_key(|d| (!d.is_default, d.name.to_lowercase()));
            devices
        };
        Snapshot {
            devices: list(Flow::Output, &self.output_defaults),
            inputs: list(Flow::Input, &self.input_defaults),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            let _ = self.enumerator.UnregisterEndpointNotificationCallback(&self.notifier);
        }
    }
}

/// When to ask Windows for the states of all sessions. There is no timer behind
/// it: without anyone polling the meters nothing is asked.
#[derive(Default)]
struct StateCheck {
    last: Option<Instant>,
}

impl StateCheck {
    const INTERVAL: Duration = Duration::from_secs(1);

    /// Whether it is time again, in which case the next interval begins.
    fn is_due(&mut self, now: Instant) -> bool {
        let is_due = self.last.is_none_or(|last| now.saturating_duration_since(last) >= Self::INTERVAL);
        if is_due {
            self.last = Some(now);
        }
        is_due
    }
}

/// The state we should have been notified of, if what Windows reports is not what
/// we have stored. `None` as the report means that it could not be read, which
/// says nothing.
fn missed_state(stored: SessionState, reported: Option<AudioSessionState>) -> Option<AudioSessionState> {
    reported.filter(|&state| {
        state == AudioSessionStateExpired || to_session_state(state == AudioSessionStateActive) != stored
    })
}

/// Ids of the default devices of one flow.
#[derive(Debug, Default, PartialEq)]
struct Defaults {
    multimedia: Option<String>,
    communications: Option<String>,
}

impl Defaults {
    /// The events that tell the UI about going from `self` to `new`.
    fn changes_to(&self, new: &Self, flow: Flow) -> impl Iterator<Item = AudioEvent> + use<> {
        let multimedia = (self.multimedia != new.multimedia)
            .then(|| AudioEvent::DefaultDeviceChanged { flow, device_id: new.multimedia.clone() });
        let communications = (self.communications != new.communications).then_some(AudioEvent::DevicesChanged);
        multimedia.into_iter().chain(communications)
    }
}

/// What became of a level that was asked for an app.
enum AppSet {
    Done,
    /// A level above 1.0 was asked for an app that cannot be boosted, which is
    /// at 1.0 now.
    Capped,
}

/// What a playback device keeps for the boost, see [`crate::boost`]. On a
/// recording device it stays as it was created.
struct DeviceBoost {
    mode: Mode,
    /// For what the device does on its own account: the context of the engine
    /// and the way to its thread.
    context: EventContext,
    tx: Sender<Msg>,
    /// What the booster adds to the level of the endpoint; 1.0 is nothing.
    factor: f32,
    levels: AppLevels,
    /// Processes with sound that belongs to another device, as the engine
    /// found them last, see [`Whereabouts`]. They are not captured here.
    elsewhere: Vec<u32>,
    sources: Sources,
    /// Only there while it has something to play.
    running: Option<Running>,
    /// Whether the boost was ended where nobody could say so, because a
    /// booster did not answer. Whoever syncs next tells the UI.
    broke: bool,
}

/// The booster of a device.
struct Running {
    booster: Booster,
    /// Tells what this booster reports from what one before it still had to say.
    generation: u64,
    /// How many times a source of this booster was armed. The booster hands
    /// the number back with what it reports, which tells a source that
    /// tripped from what it still had to say about an earlier arming.
    armings: Arc<AtomicU64>,
    /// What it was told last, so that it is not woken for nothing.
    sent: Vec<Source>,
    /// Which of its lists named each of those, see [`Namings`].
    named: Namings,
}

impl Running {
    fn start(device_id: &str, tx: &Sender<Msg>) -> Result<Self> {
        static NEXT_GENERATION: AtomicU64 = AtomicU64::new(0);

        let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        let armings = Arc::new(AtomicU64::new(0));
        let (tx, id, counted) = (tx.clone(), device_id.to_owned(), Arc::clone(&armings));
        // Called on the thread of the booster, which must not be held up: the
        // news is only passed on to the thread of the engine.
        let report = move |event, list| {
            // Read on the thread of the booster. It hears of an arming
            // through a lock that is taken after the arming was counted, so
            // what it reports about one carries at least its number.
            let arming = counted.load(Ordering::Relaxed);
            let _ = tx.send(Msg::Boost { device_id: id.clone(), generation, list, arming, event });
        };
        let booster = Booster::start(device_id, report).map_err(|error| boost_error(error, device_id))?;
        Ok(Self { booster, generation, armings, sent: Vec::new(), named: Namings::default() })
    }
}

/// One active endpoint, playback or recording, with its sessions.
struct Device {
    flow: Flow,
    id: String,
    name: String,
    /// The level of the endpoint. What is reported is [`Device::level`].
    volume: f32,
    muted: bool,
    form_factor: FormFactor,
    device: IMMDevice,
    endpoint: IAudioEndpointVolume,
    meter: IAudioMeterInformation,
    manager: IAudioSessionManager2,
    volume_notifier: IAudioEndpointVolumeCallback,
    session_notifier: IAudioSessionNotification,
    sessions: Vec<Session>,
    boost: DeviceBoost,
}

impl Device {
    /// `levels` are those the device left behind when it was last removed.
    fn new(
        device: IMMDevice,
        tx: &Sender<Msg>,
        context: EventContext,
        mode: Mode,
        levels: AppLevels,
    ) -> Result<Self> {
        unsafe {
            let id = take_pwstr(device.GetId()?);
            let flow = to_flow(device.cast::<IMMEndpoint>()?.GetDataFlow()?);
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;

            let mut this = Self {
                flow,
                name: read_friendly_name(&device).unwrap_or_else(|| id.clone()),
                volume: 0.0,
                muted: false,
                form_factor: read_form_factor(&device),
                volume_notifier: EndpointVolumeNotifier { tx: tx.clone(), device_id: id.clone() }.into(),
                session_notifier: SessionCreatedNotifier { tx: tx.clone(), device_id: id.clone() }.into(),
                id,
                device,
                endpoint,
                meter,
                manager,
                sessions: Vec::new(),
                boost: DeviceBoost {
                    mode,
                    context,
                    tx: tx.clone(),
                    factor: 1.0,
                    levels,
                    elsewhere: Vec::new(),
                    sources: Sources::default(),
                    running: None,
                    broke: false,
                },
            };

            // Registered after construction so `Drop` cleans up if a later step fails.
            this.endpoint.RegisterControlChangeNotify(&this.volume_notifier)?;
            this.manager.RegisterSessionNotification(&this.session_notifier)?;
            // Read after registering so that no change can slip in between.
            this.refresh_levels()?;

            // Windows only starts delivering session-created notifications once
            // the existing sessions have been enumerated.
            let existing = this.manager.GetSessionEnumerator()?;
            for i in 0..existing.GetCount()? {
                if let Ok(control) = existing.GetSession(i) {
                    this.add_session(control, tx);
                }
            }
            // Gives the sessions their level back that an earlier run left
            // at a marker. No booster starts here: no level is above 1.0 yet.
            let _ = this.sync_boost();
            Ok(this)
        }
    }

    /// Returns `true` when the session was added (it is live and not a duplicate).
    fn add_session(&mut self, control: IAudioSessionControl, tx: &Sender<Msg>) -> bool {
        let Ok(id) = session_instance_id(&control) else { return false };
        let replaced = self.sessions.iter().position(|s| s.id == id);
        if let Some(index) = replaced {
            if self.sessions[index].is_live() {
                return false;
            }
            // An app that reopens audio can get the same id again before we
            // hear that the previous session expired.
            self.drop_session(index);
        }
        // Without a successor the list has still changed by the one taken out.
        let Ok(Some(mut session)) = Session::new(&self.id, id, control, tx) else { return replaced.is_some() };
        let listed = is_listed(self.flow, session.pid, session.exe_path.as_deref(), session.is_system_sounds, &OWN);
        if listed {
            if self.owns_markers() {
                if session.is_stray() {
                    session.repair(self.boost.levels.get(&session.key));
                }
                self.boost.levels.unpark(&session.key);
            }
            self.sessions.push(session);
            // Before anything is planned with it: its process may be a new
            // one with the id of one that was given up.
            self.keep_refused();
        }
        listed || replaced.is_some()
    }

    /// Takes out a session that has ended.
    fn drop_session(&mut self, index: usize) {
        let ending = &self.sessions[index];
        // It gets its own level back below. Ended or not, what is written to
        // it may be the level of a session that still plays: an app that
        // opens its sound again gets the same session, and we hear of the
        // end of the old one later. So the booster stops playing the source
        // first. One that does not answer may go on, and is ended as a
        // whole: that gives every session its level back, this one included.
        if let Some(source) = ending.marked.then(|| self.boost.sources.armed_over(ending.pid)).flatten()
            && self.stand_down(source).is_err()
        {
            self.end_boost();
            self.boost.broke = true;
        }
        let level = self.app_level(&self.sessions[index].key);
        let session = self.sessions.remove(index);
        if session.marked {
            // Windows keeps the level of a session for the next one of the
            // app, so this one gets its own back before it goes. It is only
            // an attempt: Windows may refuse it for a session that has ended,
            // and whether the level arrived is not checked. If the marker
            // stays, the next session is repaired from what is parked here.
            let volume = boost::written(session.level.volume());
            // SAFETY: a call on a COM object that is alive and belongs to this
            // thread; the GUID is only read during it.
            let _ = unsafe { session.simple.SetMasterVolume(volume, self.boost.context.guid()) };
            if !self.sessions.iter().any(|s| s.key == session.key) {
                self.boost.levels.park(&session.key, level);
            }
        }
        self.keep_refused();
    }

    /// Lets the processes be named to a booster again that were given up
    /// and have ended, see [`Sources::keep_refused`]. To be called when a
    /// session came or went.
    fn keep_refused(&mut self) {
        let Self { sessions, boost, .. } = self;
        let has_session = |pid| sessions.iter().any(|s| s.pid == pid);
        boost.sources.keep_refused(Instant::now(), has_session, process_started);
    }

    /// Whether a marker on this device is ours to recognize, to set and to
    /// put right. Never on an input, where apps have no level of their own.
    fn owns_markers(&self) -> bool {
        self.flow == Flow::Output && self.boost.mode.owns_markers()
    }

    /// The level of the device as it is reported, see [`boost::device_level`].
    fn level(&self) -> f32 {
        boost::device_level(self.volume, self.boost.factor)
    }

    /// The level of an app as it is reported, see [`boost::app_level`].
    fn app_level(&self, key: &str) -> f32 {
        let levels = self.sessions.iter().filter(|s| s.key == key).map(|s| s.level.volume());
        boost::app_level(levels.fold(0.0, f32::max), self.boost.levels.above(key))
    }

    /// Whether a booster can be asked for the process of a session.
    fn can_capture(&self, session: &Session) -> bool {
        boost::can_capture(session.pid, session.is_system_sounds, &self.boost.sources.refused())
            && !self.boost.elsewhere.contains(&session.pid)
    }

    /// Whether a booster can be asked for at least one process of an app.
    fn can_boost(&self, key: &str) -> bool {
        self.sessions.iter().any(|s| s.key == key && self.can_capture(s))
    }

    /// The processes with a session on this device, for [`Whereabouts`].
    fn presence(&self) -> impl Iterator<Item = Presence<'_>> {
        let processes = self.sessions.iter().filter(|s| boost::is_process(s.pid, s.is_system_sounds));
        processes.map(|s| Presence { pid: s.pid, device: &self.id, active: s.state == SessionState::Active })
    }

    /// The processes that a capture on this device could carry, each with
    /// what its app asks for.
    fn candidates(&self) -> Vec<Candidate> {
        let (allowed, factor) = (self.boost.mode.allows_boost(), self.boost.factor);
        let mut candidates: Vec<Candidate> = Vec::new();
        for session in &self.sessions {
            let known = candidates.iter().any(|c| c.pid == session.pid);
            if known || !boost::is_process(session.pid, session.is_system_sounds) {
                continue;
            }
            let level = self.app_level(&session.key);
            // A process that was refused is not wanted, but a candidate all
            // the same: it is still part of the capture of the one that
            // started it, and is held at its marker with it.
            let (capturable, blocked) = (self.can_capture(session), self.boost.elsewhere.contains(&session.pid));
            candidates.push(Candidate::new(session.pid, level, factor, allowed, capturable, blocked));
        }
        // Those without a session here count too: a family they belong to
        // would bring their sound over.
        for &pid in &self.boost.elsewhere {
            if !candidates.iter().any(|c| c.pid == pid) {
                candidates.push(Candidate { pid, gain: 0.0, wanted: false, blocked: true });
            }
        }
        candidates
    }

    /// Brings the level of every app down to 1.0 that is kept above it but
    /// has no process a planned source carries: it would be reported louder
    /// than it plays. Returns whether there was one.
    fn cap_unboosted(&mut self) -> bool {
        let Self { sessions, boost, .. } = self;
        let mut capped = false;
        for session in sessions.iter() {
            let boosted = || sessions.iter().any(|s| s.key == session.key && boost.sources.covers(s.pid));
            if boost.levels.above(&session.key).is_some() && !boosted() {
                boost.levels.forget(&session.key);
                capped = true;
            }
        }
        capped
    }

    /// Takes in what the host says about the boost. Returns whether a level
    /// that is reported changed with it.
    fn set_boost_mode(&mut self, mode: Mode) -> bool {
        if self.flow != Flow::Output {
            return false;
        }
        let mut changed = false;
        if !self.boost.mode.owns_markers() {
            // Until now a marker was a level like any other.
            for index in 0..self.sessions.len() {
                // Read anew: the engine that owned the boost before us gave
                // the sessions their levels back just before it let go, and
                // what it sent about that may still be on its way to us.
                changed |= self.sessions[index].refresh_levels(false).is_ok_and(|read| read.changed);
                if self.sessions[index].is_stray() {
                    let known = self.boost.levels.get(&self.sessions[index].key);
                    self.sessions[index].repair(known);
                    changed = true;
                }
            }
        }
        self.boost.mode = mode;
        if !mode.allows_boost() {
            changed |= self.end_boost();
            // The host says that the boost is off, which is the user having
            // turned it off: the one end of a boost that somebody asked
            // for. So here, and nowhere else that a boost ends, an app that
            // was given up is given another try when the boost comes back,
            // see `Sources::clear` for what the others would make of that.
            self.boost.sources.forgive();
        }
        // Writes the repairs. A booster is not needed for anything new here.
        changed | self.sync_boost().unwrap_or(true)
    }

    /// Makes the booster play what the levels ask for, and holds exactly the
    /// sessions at a marker that it plays or is about to. To be called after
    /// everything that changes a level or the sessions of this device, or
    /// where the processes on it play.
    ///
    /// Returns whether an app lost a level above 1.0 because it cannot be
    /// boosted. Fails when a booster was needed and could not be started, or
    /// did not say in time that it has stopped playing a source. Then the
    /// boost of this device has ended, see [`Self::end_boost`].
    fn sync_boost(&mut self) -> Result<bool> {
        if !self.owns_markers() {
            return Ok(false);
        }
        let mut capped = false;
        loop {
            capped |= self.plan();
            match self.carry_out() {
                Ok(false) => return Ok(capped),
                // A source was given up, so its process is planned no more
                // and its app may have to come down. It ends: each round
                // refuses one more process.
                Ok(true) => capped = true,
                Err(error) => {
                    self.end_boost();
                    return Err(error);
                }
            }
        }
    }

    /// Decides anew which processes the booster is to play. Returns whether
    /// an app lost a level above 1.0 because it cannot be boosted.
    fn plan(&mut self) -> bool {
        let mut capped = false;
        loop {
            let candidates = self.candidates();
            if self.boost.sources.needs_lineage(&candidates) {
                // Only read when somebody is to be boosted. Should the table
                // not be readable, every process stands for itself. A capture
                // carries what its process started all the same: a child
                // that is boosted too is then heard twice, and one that is
                // not trips the booster until its parent is given up.
                let wanted = candidates.iter().any(|c| c.wanted);
                let table = wanted.then(ProcessTable::read).and_then(|table| table.ok());
                let lineage = |pid| table.as_ref().map_or_else(|| vec![pid], |table| table.ancestors(pid));
                self.boost.sources.regroup(&candidates, lineage);
            } else {
                self.boost.sources.regain(&candidates);
            }
            // A level that came down is a new gain, and may be the one that
            // those which its process started ask for. It ends: each round
            // takes away at least one level above 1.0.
            if !self.cap_unboosted() {
                return capped;
            }
            capped = true;
        }
    }

    /// Makes the booster play what is planned, and brings every session to
    /// what it has to hold: the marker of its source while one that has
    /// started carries its process, and its own level otherwise. Returns
    /// whether a source was given up on the way; then the plan is another
    /// one.
    ///
    /// No session is marked anywhere else, so none is for a capture that
    /// hears nothing. And no session gets its own level back anywhere else
    /// but in [`Self::drop_session`]. The booster multiplies by a million
    /// and more, so the order counts, see [`boost::step`]: whatever played a
    /// session has stopped, and said so, before the session gets a level
    /// that is no marker.
    fn carry_out(&mut self) -> Result<bool> {
        if self.boost.sources.planned().is_empty() {
            // Dropping the booster tells its thread to stop and waits for
            // it. One that does not end in that time is left behind; it
            // takes nothing from a capture and hands nothing to the device
            // once it has seen that it was told, see `Booster`.
            self.boost.running = None;
            self.boost.sources.take_retired();
        } else {
            for pid in self.boost.sources.take_retired() {
                self.stand_down(pid)?;
            }
            self.tell_booster()?;
        }
        // The booster knows the plan now, or is gone with it. Only here a
        // source that is not planned loses its start, and not where a plan
        // is made: `plan` may have left it out and named it again, and its
        // capture never ended for that.
        self.boost.sources.told();
        let mut gave_up = false;
        for source in self.boost.sources.started() {
            gave_up |= self.mark(&source)?;
        }
        // What is left with a marker is carried by no source that has
        // started, so by none that plays.
        let Self { sessions, boost, .. } = self;
        Self::give_back(sessions, &boost.context, |session| !boost.sources.marks(session.pid));
        Ok(gave_up)
    }

    /// Makes the booster stop playing the source `pid` and waits until it
    /// says that it has. Fails when it does not say so in time: then nobody
    /// knows what it plays, and it has to go before a level is written.
    fn stand_down(&mut self, pid: u32) -> Result<()> {
        self.boost.sources.disarm(pid);
        let running = self.boost.running.as_ref();
        if running.is_none_or(|running| running.booster.disarm(pid, DISARM_PATIENCE)) {
            Ok(())
        } else {
            Err(unanswered())
        }
    }

    /// Brings the sessions of a source that has started to the one marker
    /// they share, and the booster to play the source at it, in the order of
    /// [`boost::step`]. Returns whether the source was given up instead.
    fn mark(&mut self, source: &Live) -> Result<bool> {
        let covered = |session: &&Session| source.covers.contains(&session.pid);
        let levels = self.sessions.iter().filter(covered).map(|session| session.level.volume());
        let marker = boost::marker(boost::lowest_level(levels));
        let held = self.sessions.iter().filter(covered).map(|session| session.holds);
        let step = boost::step(source.armed, marker, held);
        // Read from Windows, and before anything is written: after
        // `write_marker` every one of them holds the marker. What is
        // remembered of a session, see `Session::level`, may be older than
        // a change that Windows has not told us of yet, and the booster
        // multiplies with one over this number. No session is asked unless
        // this is a first arming.
        let before = self.sessions.iter().filter(covered).map(|session| (session.read_level(), session.marked));
        let from = boost::bridged_from(step, self.boost.sources.unmarked(source.pid), before);
        match step {
            Step::Keep => return Ok(false),
            Step::Arm(_) | Step::Rearm(_) => {
                if matches!(step, Step::Rearm(_)) {
                    self.stand_down(source.pid)?;
                }
                // The booster does not play the source now. One that would
                // be armed again too often is left at that, and given up:
                // what it covers gets its level back when all sources were
                // seen to. The first arming of a capture is never refused.
                if !self.boost.sources.may_arm(source.pid, Instant::now()) {
                    return Ok(self.on_source_failed(source.pid));
                }
            }
            Step::Rekey(marker) => {
                // Before the first session has it: from here on the booster
                // takes what arrives as captured at the larger of the two.
                if let Some(running) = &self.boost.running {
                    running.booster.rekey(source.pid, marker);
                }
                self.boost.sources.rekey(source.pid, marker);
            }
        }
        if self.write_marker(&source.covers, marker) {
            if !matches!(step, Step::Rekey(_)) {
                self.arm(source.pid, marker, from);
            }
            return Ok(false);
        }
        // A session refused its marker, so the booster cannot be told one
        // level for all that the capture carries. The source is not played:
        // what was written is taken back, after the booster has let go.
        if self.boost.sources.armed(source.pid).is_some() {
            self.stand_down(source.pid)?;
        }
        Self::give_back(&mut self.sessions, &self.boost.context, |session| source.covers.contains(&session.pid));
        // Mostly it is a session that is about to end, and the next change
        // tries again. A source that keeps failing is given up.
        Ok(self.boost.sources.strike(source.pid, Instant::now()) && self.on_source_failed(source.pid))
    }

    /// Writes one marker to every session of the processes `covers`, up to
    /// the first that refuses. Returns whether all of them hold it now.
    fn write_marker(&mut self, covers: &[u32], marker: f32) -> bool {
        let Self { sessions, boost, .. } = self;
        for session in sessions.iter_mut().filter(|session| covers.contains(&session.pid)) {
            if session.holds == Some(marker) {
                continue;
            }
            // SAFETY: a call on a COM object that is alive and belongs to this
            // thread; the GUID is only read during it.
            if unsafe { session.simple.SetMasterVolume(marker, boost.context.guid()) }.is_err() {
                return false;
            }
            (session.marked, session.holds) = (true, Some(marker));
        }
        true
    }

    /// Tells the booster that every session of the source `pid` holds
    /// `marker`, so that it plays the source from here on. `from` is the
    /// level they all had until just now, if the booster may play what
    /// still arrives at it, see [`boost::bridged_from`].
    fn arm(&mut self, pid: u32, marker: f32, from: Option<f32>) {
        let Some(running) = &self.boost.running else { return };
        // Counted before the booster hears of it, see `Running::armings`.
        let arming = running.armings.fetch_add(1, Ordering::Relaxed) + 1;
        self.boost.sources.arm(pid, marker, arming);
        running.booster.arm(pid, marker, from);
    }

    /// Gives every session its own level back that holds a marker and that
    /// `which` names. Only for sessions that no booster plays any more.
    fn give_back(sessions: &mut [Session], context: &EventContext, which: impl Fn(&Session) -> bool) {
        for session in sessions.iter_mut().filter(|session| session.marked && which(session)) {
            let volume = boost::written(session.level.volume());
            // SAFETY: a call on a COM object that is alive and belongs to this
            // thread; the GUID is only read during it.
            let set = unsafe { session.simple.SetMasterVolume(volume, context.guid()) };
            // A session that refuses stays as it is known and is tried again
            // with the next change.
            if set.is_ok() {
                (session.marked, session.holds) = (false, None);
            }
        }
    }

    /// Hands the plan to the booster. It is started for the first source and
    /// dropped with the last: while nothing is boosted, nothing is captured,
    /// no stream is open and no thread runs.
    fn tell_booster(&mut self) -> Result<()> {
        let planned = self.boost.sources.planned().iter();
        let sources: Vec<Source> = planned.map(|source| Source { pid: source.pid, gain: source.gain }).collect();
        if sources.is_empty() {
            self.boost.running = None;
            return Ok(());
        }
        if self.boost.running.is_none() {
            self.boost.running = Some(Running::start(&self.id, &self.boost.tx)?);
        }
        if let Some(running) = &mut self.boost.running
            && running.sent != sources
        {
            // One list also when a process changes from one source to
            // another: the booster ends what a list does not name any more
            // before it opens what is new in it.
            let list = running.booster.set_sources(sources.clone());
            let pids: Vec<u32> = sources.iter().map(|source| source.pid).collect();
            running.named.sent(&pids, list);
            running.sent = sources;
        }
        Ok(())
    }

    /// Ends the boost of this device: no booster plays, every session has its
    /// own level and no level is above 1.0. Returns whether a level that is
    /// reported changed with it.
    fn end_boost(&mut self) -> bool {
        // The booster goes first, and dropping it waits for its thread: a
        // session that got its level back while a booster still played it
        // would be played a million times too loud. The wait has an end. A
        // thread that outlasts it is not known to have stopped, only to
        // look whether it was told to before every packet it takes and
        // before it writes to the device, see `Booster`.
        self.boost.running = None;
        self.boost.sources.clear();
        let changed = self.boost.levels.end_boost() | (self.boost.factor != 1.0);
        self.boost.factor = 1.0;
        Self::give_back(&mut self.sessions, &self.boost.context, |_| true);
        changed
    }

    /// Whether the booster with this number is the one that plays now.
    fn is_boosted_by(&self, generation: u64) -> bool {
        self.boost.running.as_ref().is_some_and(|running| running.generation == generation)
    }

    /// Whether what the booster said about the source `pid`, when `list`
    /// was the last list it had taken in, is about the capture it has of
    /// the process now, see [`Namings`].
    fn is_captured_since(&self, pid: u32, list: u64) -> bool {
        self.boost.running.as_ref().is_some_and(|running| running.named.is_about(pid, list))
    }

    /// The booster hears the capture of a source. Returns whether that is
    /// news; if so, [`Self::sync_boost`] has to follow. It sets the sessions
    /// of the source to their marker and arms the booster with it. Nothing
    /// is waited for in between: the booster plays nothing of the source
    /// before it is armed, and lets the level settle by itself.
    fn on_source_started(&mut self, pid: u32) -> bool {
        self.boost.sources.start(pid)
    }

    /// The booster found a source louder than its marker allows, and plays
    /// nothing of it any more. Returns whether that is news; if so,
    /// [`Self::sync_boost`] has to follow, which arms the source again when
    /// its sessions are at their marker, unless it was given up here.
    ///
    /// Something that the capture carries was not at the marker, and this
    /// looks for it: first among the sessions that are known, then among
    /// those that Windows has and that are not known here. If neither
    /// explains it, there is sound in the capture that nobody here can
    /// hold at the marker. Then `settled`, which is whether the sound of
    /// the source had been within its level for 100 ms in a row since it was
    /// armed, decides whether the source is armed once more, see
    /// [`Sources::gives_up_tripped`].
    fn on_source_tripped(&mut self, pid: u32, arming: u64, settled: bool) -> bool {
        if !self.boost.sources.trip(pid, arming) {
            return false;
        }
        let source = self.boost.sources.started().into_iter().find(|source| source.pid == pid);
        let covered = source.map(|source| source.covers).unwrap_or_default();
        // Read anew: what somebody else did to one of the sessions may not
        // have arrived here yet.
        let owns_markers = self.owns_markers();
        let mut explained = false;
        for session in self.sessions.iter_mut().filter(|session| covered.contains(&session.pid)) {
            if session.refresh_levels(owns_markers).is_ok_and(|read| read.taken) {
                // As when the notification says so: the level of the app is
                // what its sessions hold again.
                self.boost.levels.forget(&session.key);
                explained = true;
            }
        }
        if !explained {
            // A session that Windows did not announce, or that could not be
            // taken in when it was, plays at its own level into the capture.
            let found = self.find_sessions();
            let loud = |session: &&Session| {
                let unheld = boost::plays_at_own_level(session.pid, session.is_system_sounds, session.marked);
                unheld && found.contains(&session.token)
            };
            let processes: Vec<u32> = self.sessions.iter().filter(loud).map(|session| session.pid).collect();
            if !processes.is_empty() {
                // Decided here, on what was found and on who started whom.
                // The sync that follows plans with these sessions, and its
                // plan may not name this source any more: asked of that
                // plan, a trip with its explanation at hand would count as
                // one that nothing explains, see `boost::explains`.
                let table = ProcessTable::read().ok();
                let lineage = |process| table.as_ref().map_or_else(|| vec![process], |table| table.ancestors(process));
                explained = boost::explains(pid, &covered, processes, lineage);
            }
        }
        if self.boost.sources.gives_up_tripped(pid, process_started(pid), explained, settled, Instant::now()) {
            self.on_source_failed(pid);
        }
        true
    }

    /// Asks Windows for the sessions of this device and takes in those that
    /// are not known here. Returns their tokens.
    ///
    /// Sessions are announced one by one, and nothing says that none was
    /// missed. A source that trips over sound which no known session
    /// explains is the one sign of it there is.
    fn find_sessions(&mut self) -> Vec<u64> {
        let known: Vec<u64> = self.sessions.iter().map(|session| session.token).collect();
        let tx = self.boost.tx.clone();
        // SAFETY: calls on COM objects that are alive and belong to this
        // thread.
        unsafe {
            if let Ok(all) = self.manager.GetSessionEnumerator() {
                for index in 0..all.GetCount().unwrap_or(0) {
                    if let Ok(control) = all.GetSession(index) {
                        // One that is known and alive is left as it is.
                        self.add_session(control, &tx);
                    }
                }
            }
        }
        self.sessions.iter().map(|session| session.token).filter(|token| !known.contains(token)).collect()
    }

    /// The capture of a source failed, or the source is given up. Returns
    /// whether that is news; if so, [`Self::sync_boost`] has to follow. It
    /// gives the sessions of the source their level back, plans what it
    /// covered without it, and brings an app down to 1.0 that has no other
    /// process to be boosted by.
    fn on_source_failed(&mut self, pid: u32) -> bool {
        if !self.boost.sources.fail(pid) {
            return false;
        }
        // Held against the process, with or without a session: what it
        // plays next is the same app, see `Sources::keep_refused`.
        let present = self.sessions.iter().any(|s| s.pid == pid);
        self.boost.sources.refuse(pid, process_started(pid), present);
        true
    }

    /// What to keep for the return of this device when it is removed, see
    /// [`AppLevels::for_return`].
    fn levels_for_return(&self) -> AppLevels {
        let marked = self.sessions.iter().filter(|s| s.marked);
        self.boost.levels.for_return(marked.map(|s| (s.key.clone(), self.app_level(&s.key))))
    }

    /// Re-reads volume and mute from Windows; returns whether either changed.
    ///
    /// A notification says what the level was when it was sent. By the time it
    /// is handled we may have set another one, so only the current level counts.
    fn refresh_levels(&mut self) -> Result<bool> {
        let (volume, muted) =
            unsafe { (self.endpoint.GetMasterVolumeLevelScalar()?, self.endpoint.GetMute()?.as_bool()) };
        let changed = (volume, muted) != (self.volume, self.muted);
        (self.volume, self.muted) = (volume, muted);
        Ok(changed)
    }

    /// Returns `true` when a known session changed.
    fn apply_session_change(&mut self, token: u64, change: SessionChange) -> bool {
        let Some(index) = self.sessions.iter().position(|s| s.token == token) else {
            return false;
        };
        let owns_markers = self.owns_markers();
        let session = &mut self.sessions[index];
        match change {
            SessionChange::Volume(_) => {
                let Ok(read) = session.refresh_levels(owns_markers) else { return false };
                if read.taken {
                    // The user took over in another mixer: the level of the
                    // app is what its sessions hold, and at most 1.0, again.
                    self.boost.levels.forget(&session.key);
                }
                // A marker that moved is no news for the UI, but the booster
                // has to be armed anew, which the sync that follows does.
                return read.changed || read.moved;
            }
            SessionChange::DisplayName(name) => {
                session.display_name = if session.is_system_sounds {
                    system_sounds_name(&name)
                } else {
                    choose_display_name(&name, session.exe_path.as_deref(), session.pid)
                };
            }
            SessionChange::State(state) if state == AudioSessionStateExpired => self.drop_session(index),
            SessionChange::State(state) => session.state = to_session_state(state == AudioSessionStateActive),
            SessionChange::Disconnected => self.drop_session(index),
        }
        true
    }

    fn set_volume(&mut self, volume: f32, context: &EventContext) -> Result<()> {
        let boostable = self.flow == Flow::Output && self.boost.mode.allows_boost();
        let (scalar, factor) = boost::split_device_level(volume, boost::limit(boostable)).ok_or_else(invalid_volume)?;
        unsafe { self.endpoint.SetMasterVolumeLevelScalar(scalar, context.guid())? };
        self.volume = scalar;
        self.boost.factor = factor;
        Ok(())
    }

    fn set_mute(&mut self, muted: bool, context: &EventContext) -> Result<()> {
        unsafe { self.endpoint.SetMute(muted, context.guid())? };
        self.muted = muted;
        Ok(())
    }

    fn set_app_volume(&mut self, app_key: &str, volume: f32, context: &EventContext) -> Result<AppSet> {
        check_app_control(self.flow)?;
        let allowed = self.boost.mode.allows_boost();
        let boostable = allowed && self.can_boost(app_key);
        let limit = boost::limit(boostable);
        let mut sessions = self.app_sessions(app_key)?;
        let (target, above) = boost::split_app_level(volume, limit).ok_or_else(invalid_volume)?;
        let levels: Vec<SessionLevel> = sessions.iter().map(|s| s.level).collect();
        let scaled = move_group(&levels, target).ok_or_else(invalid_volume)?;
        let results = sessions.iter_mut().zip(scaled).map(|(session, level)| {
            // A session at a marker only takes note of its level: Windows
            // keeps the marker, which `mark` writes anew if the level that
            // its source carries has changed.
            if !session.marked {
                unsafe { session.simple.SetMasterVolume(boost::written(level.volume()), context.guid())? };
            }
            session.level = level;
            Ok(())
        });
        let outcome = first_error(results);
        self.boost.levels.choose(app_key, above);
        let capped = allowed && !boostable && volume > 1.0;
        outcome.map(|()| if capped { AppSet::Capped } else { AppSet::Done })
    }

    fn set_app_mute(&mut self, app_key: &str, muted: bool, context: &EventContext) -> Result<()> {
        check_app_control(self.flow)?;
        let mut sessions = self.app_sessions(app_key)?;
        let results = sessions.iter_mut().map(|session| {
            unsafe { session.simple.SetMute(muted, context.guid())? };
            session.muted = muted;
            Ok(())
        });
        first_error(results)
    }

    fn app_sessions(&mut self, app_key: &str) -> Result<Vec<&mut Session>> {
        let sessions: Vec<_> = self.sessions.iter_mut().filter(|s| s.key == app_key).collect();
        if sessions.is_empty() { Err(Error::AppNotFound(app_key.to_owned())) } else { Ok(sessions) }
    }

    fn info(&self, defaults: &Defaults) -> DeviceInfo {
        let is = |default: &Option<String>| default.as_ref() == Some(&self.id);
        // Merge the sessions of one app into a single entry, keeping first-seen order.
        let mut apps: Vec<AppInfo> = Vec::new();
        for session in &self.sessions {
            if let Some(app) = apps.iter_mut().find(|a| a.key == session.key) {
                if !app.pids.contains(&session.pid) {
                    app.pids.push(session.pid);
                }
                if session.state == SessionState::Active {
                    app.state = SessionState::Active;
                }
                app.volume = app.volume.max(session.level.volume());
                app.muted &= session.muted;
                app.session_count += 1;
            } else {
                apps.push(AppInfo {
                    key: session.key.clone(),
                    display_name: session.display_name.clone(),
                    exe_path: session.exe_path.clone(),
                    pids: vec![session.pid],
                    volume: session.level.volume(),
                    muted: session.muted,
                    state: session.state,
                    is_system_sounds: session.is_system_sounds,
                    session_count: 1,
                });
            }
        }
        for app in &mut apps {
            app.volume = boost::app_level(app.volume, self.boost.levels.above(&app.key));
        }
        apps.sort_by_cached_key(|a| (!a.is_system_sounds, a.display_name.to_lowercase()));

        DeviceInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            volume: self.level(),
            muted: self.muted,
            flow: self.flow,
            is_default: is(&defaults.multimedia),
            is_default_communications: is(&defaults.communications),
            form_factor: self.form_factor,
            apps,
        }
    }

    fn peaks(&self) -> DevicePeak {
        let (left, right) = read_peaks(&self.meter);
        let sessions = self.sessions.iter().map(|s| (s.key.as_str(), s.state, || read_peaks(&s.meter)));
        let apps = app_peaks(sessions);
        DevicePeak { device_id: self.id.clone(), left, right, apps }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // Every session that a booster stood in for gets its level back while
        // it can still be reached: when the device is removed and when the
        // engine shuts down. A process that ends without dropping the engine,
        // or a panic where panics abort, never gets here: what is at a marker
        // then stays there until an engine finds it.
        self.end_boost();
        // Sessions unregister their own callbacks first.
        self.sessions.clear();
        unsafe {
            let _ = self.manager.UnregisterSessionNotification(&self.session_notifier);
            let _ = self.endpoint.UnregisterControlChangeNotify(&self.volume_notifier);
        }
    }
}

/// One WASAPI audio session. Apps may own several; they are grouped by `key`.
struct Session {
    /// Session instance identifier; Windows may reuse it for a later session.
    id: String,
    /// Never reused, so late notifications cannot hit a successor with the same `id`.
    token: u64,
    key: String,
    pid: u32,
    is_system_sounds: bool,
    display_name: String,
    exe_path: Option<PathBuf>,
    /// The level the session has for the user. It is also what Windows holds,
    /// except while the session is `marked`.
    level: SessionLevel,
    /// Whether Windows holds a marker instead, see [`boost::marker`]:
    /// because a booster plays the app, or because it was found like that.
    marked: bool,
    /// The marker that Windows holds for this session as far as we know:
    /// the one we wrote to it, or the one it was found with when it was
    /// taken in. `None` while it is not marked, and for a session that
    /// turned up at a marker later, which nobody is known to do. A booster
    /// is only told a marker that every session of its source holds here.
    holds: Option<f32>,
    muted: bool,
    state: SessionState,
    control: IAudioSessionControl,
    simple: ISimpleAudioVolume,
    meter: IAudioMeterInformation,
    notifier: IAudioSessionEvents,
}

impl Session {
    /// Returns `Ok(None)` for sessions that have already expired.
    fn new(device_id: &str, id: String, control: IAudioSessionControl, tx: &Sender<Msg>) -> Result<Option<Self>> {
        static NEXT_TOKEN: AtomicU64 = AtomicU64::new(0);

        unsafe {
            let control2: IAudioSessionControl2 = control.cast()?;
            let simple: ISimpleAudioVolume = control.cast()?;
            let meter: IAudioMeterInformation = control.cast()?;

            let is_system_sounds = control2.IsSystemSoundsSession() == S_OK;
            // System sounds sometimes report the pid of a host process; treat
            // them as pid 0 like Windows' own mixer does.
            let pid = if is_system_sounds { 0 } else { control2.GetProcessId().unwrap_or(0) };
            let exe_path = process_image_path(pid);
            let session_name = control.GetDisplayName().map(|name| take_pwstr(name)).unwrap_or_default();

            let (key, display_name) = if is_system_sounds {
                ("system-sounds".to_owned(), system_sounds_name(&session_name))
            } else {
                let key = match &exe_path {
                    Some(path) => path.to_string_lossy().to_lowercase(),
                    None => format!("pid:{pid}"),
                };
                (key, choose_display_name(&session_name, exe_path.as_deref(), pid))
            };

            let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
            let notifier: IAudioSessionEvents =
                SessionNotifier { tx: tx.clone(), device_id: device_id.to_owned(), token }.into();
            let mut session = Self {
                id,
                token,
                key,
                pid,
                is_system_sounds,
                display_name,
                exe_path,
                level: SessionLevel::default(),
                marked: false,
                holds: None,
                muted: false,
                state: SessionState::Inactive,
                control,
                simple,
                meter,
                notifier,
            };
            // Registered last so `Drop` always has something valid to unregister.
            session.control.RegisterAudioSessionNotification(&session.notifier)?;

            // Everything that can change is read after registering. Windows does
            // not repeat an expiry that came earlier, so a session whose process
            // died before this point would otherwise stay listed forever. Past
            // it, Windows reports the expiry within milliseconds of the exit
            // (also for killed processes), so no process handle is watched.
            let state = session.control.GetState()?;
            if state == AudioSessionStateExpired {
                return Ok(None);
            }
            session.state = to_session_state(state == AudioSessionStateActive);
            // Read as a plain level: whether a marker is one of ours to put
            // right is for the device to say, see `is_stray`.
            session.refresh_levels(false)?;
            Ok(Some(session))
        }
    }

    /// The level that Windows holds for the session at this moment, whatever
    /// is remembered of it, and `None` if Windows does not say. It changes
    /// nothing that is known of the session.
    fn read_level(&self) -> Option<f32> {
        // SAFETY: a call on a COM object that is alive and belongs to this
        // thread.
        unsafe { self.simple.GetMasterVolume() }.ok()
    }

    /// Re-reads volume and mute from Windows; see [`Device::refresh_levels`].
    /// `owns_markers` says whether a marker is told from a level.
    fn refresh_levels(&mut self, owns_markers: bool) -> Result<Refreshed> {
        let (volume, muted) = unsafe { (self.simple.GetMasterVolume()?, self.simple.GetMute()?.as_bool()) };
        let read = boost::read_back(volume, self.marked, self.level.volume(), owns_markers);
        let mut moved = false;
        match read {
            // A marker, as expected, but another one than we wrote. Nobody
            // is known to do that; a booster divides by the marker all the
            // same, so it is not taken on trust.
            ReadBack::Known if self.holds.is_some_and(|held| held != volume) => (self.holds, moved) = (None, true),
            ReadBack::Known => {}
            // The level stays what it is for the user. The device gives it
            // back to the session, or holds the session there on purpose.
            ReadBack::StrayMarker => (self.marked, self.holds) = (true, None),
            ReadBack::Taken(volume) => {
                (self.marked, self.holds) = (false, None);
                self.level.observe(volume);
            }
        }
        let changed = read != ReadBack::Known || muted != self.muted;
        self.muted = muted;
        Ok(Refreshed { changed, taken: matches!(read, ReadBack::Taken(_)), moved })
    }

    /// Whether the session holds the marker without anybody knowing why: its
    /// level was read as a plain one and is none.
    fn is_stray(&self) -> bool {
        !self.marked && boost::is_marker(self.level.volume())
    }

    /// Gives a stray session the level it has for the user from now on: the
    /// one that is `known` for its app, or else the one that the marker
    /// carries, see [`boost::repair_level`]. Windows still holds the marker,
    /// until [`Device::sync_boost`] has run.
    ///
    /// The marker is kept as the one the session holds. If it is the very
    /// one that a booster plays its source at, the session is a new one of
    /// a boosted app that Windows gave the level of the others, and joins
    /// them as it is, see [`boost::step`].
    fn repair(&mut self, known: Option<f32>) {
        // A stray session has the marker for its level, as it was read.
        let found = self.level.volume();
        let level = boost::repair_level(known, found);
        (self.marked, self.holds) = (true, Some(found));
        self.level = SessionLevel::default();
        self.level.observe(level);
    }

    fn is_live(&self) -> bool {
        unsafe { self.control.GetState() }.is_ok_and(|state| state != AudioSessionStateExpired)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = self.control.UnregisterAudioSessionNotification(&self.notifier);
        }
    }
}

/// What reading the levels of a session again brought.
struct Refreshed {
    /// Whether volume or mute are news.
    changed: bool,
    /// Whether somebody else has set the volume.
    taken: bool,
    /// Whether the session holds another marker than the one we wrote.
    moved: bool,
}

fn to_flow(flow: EDataFlow) -> Flow {
    if flow == eCapture { Flow::Input } else { Flow::Output }
}

fn to_data_flow(flow: Flow) -> EDataFlow {
    match flow {
        Flow::Output => eRender,
        Flow::Input => eCapture,
    }
}

fn to_session_state(active: bool) -> SessionState {
    if active { SessionState::Active } else { SessionState::Inactive }
}

/// Reads the left/right peak of a meter; mono sources report the same value twice.
fn read_peaks(meter: &IAudioMeterInformation) -> (f32, f32) {
    unsafe {
        let channels = meter.GetMeteringChannelCount().unwrap_or(0) as usize;
        if channels == 0 {
            return (0.0, 0.0);
        }
        let mut values = vec![0f32; channels];
        if meter.GetChannelsPeakValues(&mut values).is_err() {
            return (0.0, 0.0);
        }
        (values[0], values.get(1).copied().unwrap_or(values[0]))
    }
}

/// Peaks per app, in first-seen order: the loudest of its sessions counts.
///
/// Only running sessions are asked. An idle one has no level, and most are idle
/// most of the time, while each question goes to the audio service.
fn app_peaks<'a, F: FnOnce() -> (f32, f32)>(
    sessions: impl Iterator<Item = (&'a str, SessionState, F)>,
) -> Vec<AppPeak> {
    let mut apps: Vec<AppPeak> = Vec::new();
    for (key, state, read) in sessions {
        let (left, right) = if state == SessionState::Active { read() } else { (0.0, 0.0) };
        if let Some(app) = apps.iter_mut().find(|a| a.key == key) {
            app.left = app.left.max(left);
            app.right = app.right.max(right);
        } else {
            apps.push(AppPeak { key: key.to_owned(), left, right });
        }
    }
    apps
}

fn session_instance_id(control: &IAudioSessionControl) -> Result<String> {
    unsafe {
        let control: IAudioSessionControl2 = control.cast()?;
        Ok(take_pwstr(control.GetSessionInstanceIdentifier()?))
    }
}

fn system_sounds_name(session_name: &str) -> String {
    let name = resolve_indirect_string(session_name);
    if name.trim().is_empty() { "System Sounds".to_owned() } else { name }
}

/// The program this engine runs in.
static OWN: LazyLock<OwnProgram> = LazyLock::new(|| OwnProgram {
    pid: std::process::id(),
    file_name: std::env::current_exe().ok().as_deref().and_then(file_name),
});

struct OwnProgram {
    pid: u32,
    /// As [`file_name`] returns it.
    file_name: Option<String>,
}

/// The last part of a path in lower case: Windows does not tell cases apart.
fn file_name(path: &Path) -> Option<String> {
    path.file_name().map(|name| name.to_string_lossy().to_lowercase())
}

/// Whether `name` is that of a copy of the program called `own`. During an
/// update the old version still runs for a moment after its file has been set
/// aside, as `earrust.exe.update-old` or with a digit from 2 to 9 behind that.
fn is_copy(name: &str, own: &str) -> bool {
    let Some(rest) = name.strip_prefix(own) else {
        return false;
    };
    rest.is_empty()
        || rest
            .strip_prefix(".update-old")
            .is_some_and(|digit| matches!(digit.as_bytes(), [] | [b'2'..=b'9']))
}

/// Whether a session belongs in the app list. Our own process does not, whether
/// or not its path can be read, and neither does another copy of our program,
/// wherever it is: they have sessions only for listening to a device. System
/// sounds on inputs do not either; Windows lists them there without meaning.
fn is_listed(flow: Flow, pid: u32, exe_path: Option<&Path>, is_system_sounds: bool, own: &OwnProgram) -> bool {
    let name = exe_path.and_then(file_name);
    let is_copy = name.zip(own.file_name.as_deref()).is_some_and(|(name, own)| is_copy(&name, own));
    let is_own = pid == own.pid || is_copy;
    !is_own && !(is_system_sounds && flow == Flow::Input)
}

/// Apps have a level of their own only on outputs.
fn check_app_control(flow: Flow) -> Result<()> {
    match flow {
        Flow::Output => Ok(()),
        Flow::Input => Err(Error::InputAppControl),
    }
}

fn invalid_volume() -> Error {
    windows::core::Error::from_hresult(E_INVALIDARG).into()
}

/// A booster did not say in time that it has stopped playing a source.
fn unanswered() -> Error {
    windows::core::Error::from_hresult(ERROR_TIMEOUT.to_hresult()).into()
}

/// Runs `then` after `delay` on a thread of its own, so that no thread that
/// has work to do sleeps. Returns whether the thread could be started.
fn spawn_delayed(delay: Duration, then: impl FnOnce() + Send + 'static) -> bool {
    let waiting = std::thread::Builder::new().name("earrust-delay".into()).spawn(move || {
        std::thread::sleep(delay);
        then();
    });
    waiting.is_ok()
}

/// What kept a booster from starting, as an error of this crate.
fn boost_error(error: earrust_boost::Error, device_id: &str) -> Error {
    match error {
        earrust_boost::Error::Windows(error) => error.into(),
        earrust_boost::Error::DeviceNotFound => Error::DeviceNotFound(device_id.to_owned()),
        // Not reached: a booster is only started on a playback device.
        earrust_boost::Error::NotAnOutput => invalid_volume(),
        earrust_boost::Error::UnsupportedFormat => {
            windows::core::Error::from_hresult(AUDCLNT_E_UNSUPPORTED_FORMAT).into()
        }
    }
}

/// Runs every step even when one fails, so that a dying session does not keep
/// the app's other sessions from changing, and returns the first error.
fn first_error(results: impl Iterator<Item = Result<()>>) -> Result<()> {
    let mut outcome = Ok(());
    for result in results {
        outcome = outcome.and(result);
    }
    outcome
}

fn read_friendly_name(device: &IMMDevice) -> Option<String> {
    read_property(device, &PKEY_Device_FriendlyName, |value| unsafe {
        PropVariantToStringAlloc(value).ok().map(|text| take_pwstr(text))
    })
    .filter(|name| !name.is_empty())
}

fn read_form_factor(device: &IMMDevice) -> FormFactor {
    read_property(device, &PKEY_AudioEndpoint_FormFactor, |value| unsafe { PropVariantToUInt32(value).ok() })
        .and_then(|raw| i32::try_from(raw).ok())
        .map_or(FormFactor::Unknown, |raw| FormFactor::from_endpoint(EndpointFormFactor(raw)))
}

fn read_property<T>(
    device: &IMMDevice,
    key: &PROPERTYKEY,
    convert: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut value = store.GetValue(key).ok()?;
        let converted = convert(&value);
        let _ = PropVariantClear(&mut value);
        converted
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Media::Audio::AudioSessionStateInactive;

    use super::*;

    fn defaults(multimedia: &str, communications: &str) -> Defaults {
        Defaults { multimedia: Some(multimedia.into()), communications: Some(communications.into()) }
    }

    fn events(old: &Defaults, new: &Defaults) -> Vec<AudioEvent> {
        old.changes_to(new, Flow::Input).collect()
    }

    #[test]
    fn each_default_role_reports_its_own_change() {
        let old = defaults("a", "b");
        let moved = || AudioEvent::DefaultDeviceChanged { flow: Flow::Input, device_id: Some("c".into()) };
        assert_eq!(events(&old, &defaults("a", "b")), []);
        assert_eq!(events(&old, &defaults("c", "b")), [moved()]);
        assert_eq!(events(&old, &defaults("a", "c")), [AudioEvent::DevicesChanged]);
        assert_eq!(events(&old, &defaults("c", "c")), [moved(), AudioEvent::DevicesChanged]);
    }

    #[test]
    fn losing_the_last_device_reports_no_default() {
        let gone = AudioEvent::DefaultDeviceChanged { flow: Flow::Input, device_id: None };
        assert_eq!(events(&defaults("a", "a"), &Defaults::default()), [gone, AudioEvent::DevicesChanged]);
    }

    fn own(file_name: Option<&str>) -> OwnProgram {
        OwnProgram { pid: 42, file_name: file_name.map(str::to_owned) }
    }

    #[test]
    fn no_copy_of_our_own_program_is_listed() {
        let own = own(Some("earrust.exe"));
        let app = |pid, path: Option<&str>| {
            let listed = [Flow::Output, Flow::Input].map(|flow| is_listed(flow, pid, path.map(Path::new), false, &own));
            assert_eq!(listed[0], listed[1], "{path:?}");
            listed[0]
        };
        assert!(!app(42, Some(r"C:\Apps\earrust.exe")));
        assert!(!app(42, None), "the path cannot always be read");
        for path in [
            r"C:\Apps\earrust.exe",
            r"D:\dev\target\debug\earrust.exe",
            r"C:\Apps\EarRust.EXE",
            // Set aside by an update.
            r"C:\Apps\earrust.exe.update-old",
            r"C:\Apps\EarRust.exe.update-old2",
            r"C:\Apps\earrust.exe.update-old9",
        ] {
            assert!(!app(7, Some(path)), "{path}");
        }
        for path in [
            r"C:\Apps\player.exe",
            r"C:\earrust.exe\player.exe",
            r"C:\Apps\player.exe.update-old",
            r"C:\Apps\my-earrust.exe",
            r"C:\Apps\earrust.exe.update-old1",
            r"C:\Apps\earrust.exe.update-old22",
            r"C:\Apps\earrust.exe.update-older",
            r"C:\Apps\earrust.exe.exe",
        ] {
            assert!(app(7, Some(path)), "{path}");
        }
        assert!(app(7, None));
    }

    #[test]
    fn without_a_name_of_our_own_only_the_process_counts() {
        let own = own(None);
        assert!(is_listed(Flow::Output, 7, None, false, &own));
        assert!(is_listed(Flow::Output, 7, Some(Path::new(r"C:\earrust.exe")), false, &own));
        assert!(!is_listed(Flow::Output, 42, None, false, &own));
    }

    #[test]
    fn our_own_program_is_known_in_lower_case() {
        assert_eq!(OWN.pid, std::process::id());
        let name = OWN.file_name.as_deref().expect("a test has a path");
        assert!(name.ends_with(".exe") && name == name.to_lowercase());
        assert_eq!(file_name(Path::new(r"C:\Apps\ÇALAR.exe")).as_deref(), Some("çalar.exe"));
    }

    #[test]
    fn system_sounds_are_listed_on_outputs_only() {
        let own = own(Some("earrust.exe"));
        assert!(is_listed(Flow::Output, 0, None, true, &own));
        assert!(!is_listed(Flow::Input, 0, None, true, &own));
    }

    #[test]
    fn apps_are_controlled_on_outputs_only() {
        assert!(check_app_control(Flow::Output).is_ok());
        assert!(matches!(check_app_control(Flow::Input), Err(Error::InputAppControl)));
    }

    #[test]
    fn the_loudest_running_session_of_an_app_counts() {
        use SessionState::{Active, Inactive};
        let asked = std::cell::RefCell::new(Vec::new());
        let session = |key: &'static str, state, name: &'static str, left, right| {
            let asked = &asked;
            (key, state, move || {
                asked.borrow_mut().push(name);
                (left, right)
            })
        };
        let peaks = app_peaks(
            [
                session("a", Inactive, "a1", 0.9, 0.9),
                session("b", Active, "b1", 0.1, 0.8),
                session("a", Active, "a2", 0.3, 0.2),
                session("b", Active, "b2", 0.5, 0.4),
                session("b", Inactive, "b3", 1.0, 1.0),
                session("c", Inactive, "c1", 0.7, 0.7),
            ]
            .into_iter(),
        );
        let peaks: Vec<_> = peaks.iter().map(|p| (p.key.as_str(), p.left, p.right)).collect();
        assert_eq!(peaks, [("a", 0.3, 0.2), ("b", 0.5, 0.8), ("c", 0.0, 0.0)]);
        assert_eq!(*asked.borrow(), ["b1", "a2", "b2"], "idle sessions are left alone");
    }

    #[test]
    fn states_are_checked_once_a_second_while_somebody_polls() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut check = StateCheck::default();
        assert!(check.is_due(start), "nothing has been checked yet");
        let checks = (1..=3000).step_by(20).filter(|&ms| check.is_due(at(ms))).count();
        assert_eq!(checks, 2, "at 1001 and 2001 ms");
        assert!(check.is_due(at(60_000)), "at once after a break");
        assert!(!check.is_due(at(60_999)));
    }

    #[test]
    fn only_a_state_that_differs_was_missed() {
        use SessionState::{Active, Inactive};
        let (active, inactive) = (AudioSessionStateActive, AudioSessionStateInactive);
        assert_eq!(missed_state(Active, Some(active)), None);
        assert_eq!(missed_state(Inactive, Some(inactive)), None);
        assert_eq!(missed_state(Inactive, Some(active)), Some(active));
        assert_eq!(missed_state(Active, Some(inactive)), Some(inactive));
        for stored in [Active, Inactive] {
            assert_eq!(missed_state(stored, Some(AudioSessionStateExpired)), Some(AudioSessionStateExpired));
            assert_eq!(missed_state(stored, None), None, "unreadable");
        }
    }

    #[test]
    fn a_booster_that_does_not_start_is_reported_as_an_error_of_ours() {
        let not_found = boost_error(earrust_boost::Error::DeviceNotFound, "speakers");
        assert!(matches!(not_found, Error::DeviceNotFound(id) if id == "speakers"));

        let code = |error| match boost_error(error, "speakers") {
            Error::Windows(error) => Some(error.code()),
            _ => None,
        };
        let refused = windows::core::Error::from_hresult(E_INVALIDARG);
        assert_eq!(code(earrust_boost::Error::Windows(refused)), Some(E_INVALIDARG));
        assert_eq!(code(earrust_boost::Error::UnsupportedFormat), Some(AUDCLNT_E_UNSUPPORTED_FORMAT));
        assert_eq!(code(earrust_boost::Error::NotAnOutput), Some(E_INVALIDARG));
    }

    #[test]
    fn what_is_delayed_runs_on_another_thread_after_the_delay() {
        let (tx, rx) = mpsc::channel();
        let started = Instant::now();
        let delay = Duration::from_millis(20);
        assert!(spawn_delayed(delay, move || {
            let _ = tx.send(std::thread::current().id());
        }));
        let ran_on = rx.recv_timeout(Duration::from_secs(10)).expect("it runs");
        assert!(started.elapsed() >= delay);
        assert_ne!(ran_on, std::thread::current().id());
    }

    #[test]
    fn flows_round_trip() {
        for flow in [Flow::Output, Flow::Input] {
            assert_eq!(to_flow(to_data_flow(flow)), flow);
        }
    }
}
