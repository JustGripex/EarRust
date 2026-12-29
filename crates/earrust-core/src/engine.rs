//! The audio engine thread and its public handle.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{E_INVALIDARG, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    AudioSessionState, AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow, ERole,
    EndpointFormFactor, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents, IAudioSessionManager2,
    IAudioSessionNotification, IMMDevice, IMMDeviceEnumerator, IMMEndpoint, IMMNotificationClient,
    ISimpleAudioVolume, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, eAll, eCapture,
    eCommunications, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::core::{AgileReference, GUID, HSTRING, Interface};

use crate::app_info::{choose_display_name, process_image_path, resolve_indirect_string};
use crate::com::{ComGuard, take_pwstr};
use crate::error::{Error, Result};
use crate::model::{AppInfo, AppPeak, AudioEvent, DeviceInfo, DevicePeak, Flow, FormFactor, SessionState, Snapshot};
use crate::notify::{
    DeviceNotifier, EndpointVolumeNotifier, EventContext, SessionChange, SessionCreatedNotifier, SessionNotifier,
};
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
}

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
            .name("earrust-audio".into())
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

    /// Sets a device's master volume (linear scalar, clamped to 0.0–1.0).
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
    /// Whether levels above 1.0 are accepted, see [`AudioEngine::set_boost`].
    boost: bool,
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
                boost: false,
            };

            let endpoints = engine.enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE)?;
            for i in 0..endpoints.GetCount()? {
                // A device can vanish between enumeration and activation; skip it.
                if let Ok(device) = endpoints.Item(i).map_err(Error::from).and_then(|d| Device::new(d, &engine.tx)) {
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
                let _ = reply.send(self.device_mut(&device_id).and_then(|d| d.set_volume(volume, &context)));
            }
            Msg::SetDeviceMute { device_id, muted, reply } => {
                let context = self.context;
                let _ = reply.send(self.device_mut(&device_id).and_then(|d| d.set_mute(muted, &context)));
            }
            Msg::SetAppVolume { device_id, app_key, volume, reply } => {
                let context = self.context;
                let result = self.device_mut(&device_id).and_then(|d| d.set_app_volume(&app_key, volume, &context));
                let _ = reply.send(result);
            }
            Msg::SetAppMute { device_id, app_key, muted, reply } => {
                let context = self.context;
                let result = self.device_mut(&device_id).and_then(|d| d.set_app_mute(&app_key, muted, &context));
                let _ = reply.send(result);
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
                self.boost = enabled;
                let _ = reply.send(Ok(()));
            }

            Msg::DeviceAdded(id) => self.on_device_added(&id),
            Msg::DeviceRemoved(id) => {
                let before = self.devices.len();
                self.devices.retain(|d| d.id != id);
                if self.devices.len() != before {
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
                    let (volume, muted) = (device.volume, device.muted);
                    self.emit(AudioEvent::DeviceVolumeChanged { device_id, volume, muted });
                }
            }
            Msg::SessionCreated { device_id, session } => {
                let tx = self.tx.clone();
                if let Ok(device) = self.device_mut(&device_id)
                    && let Ok(control) = session.resolve()
                    && device.add_session(control, &tx)
                {
                    self.emit(AudioEvent::AppsChanged { device_id });
                }
            }
            Msg::SessionChanged { device_id, token, change } => {
                if let Ok(device) = self.device_mut(&device_id)
                    && device.apply_session_change(token, change)
                {
                    self.emit(AudioEvent::AppsChanged { device_id });
                }
            }
        }
        ControlFlow::Continue(())
    }

    fn emit(&self, event: AudioEvent) {
        // Nobody listening is fine; the engine keeps serving requests.
        let _ = self.events.send(event);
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
        if let Ok(device) = Device::new(device, &self.tx) {
            self.devices.push(device);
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

/// One active endpoint, playback or recording, with its sessions.
struct Device {
    flow: Flow,
    id: String,
    name: String,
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
}

impl Device {
    fn new(device: IMMDevice, tx: &Sender<Msg>) -> Result<Self> {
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
            Ok(this)
        }
    }

    /// Returns `true` when the session was added (it is live and not a duplicate).
    fn add_session(&mut self, control: IAudioSessionControl, tx: &Sender<Msg>) -> bool {
        let Ok(id) = session_instance_id(&control) else { return false };
        if let Some(index) = self.sessions.iter().position(|s| s.id == id) {
            if self.sessions[index].is_live() {
                return false;
            }
            // An app that reopens audio can get the same id again before we
            // hear that the previous session expired.
            self.sessions.remove(index);
        }
        let Ok(Some(session)) = Session::new(&self.id, id, control, tx) else { return false };
        let listed = is_listed(self.flow, session.pid, session.exe_path.as_deref(), session.is_system_sounds, &OWN);
        if listed {
            self.sessions.push(session);
        }
        listed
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
        let session = &mut self.sessions[index];
        match change {
            SessionChange::Volume(_) => return session.refresh_levels().unwrap_or(false),
            SessionChange::DisplayName(name) => {
                session.display_name = if session.is_system_sounds {
                    system_sounds_name(&name)
                } else {
                    choose_display_name(&name, session.exe_path.as_deref(), session.pid)
                };
            }
            SessionChange::State(state) if state == AudioSessionStateExpired => {
                self.sessions.remove(index);
            }
            SessionChange::State(state) => session.state = to_session_state(state == AudioSessionStateActive),
            SessionChange::Disconnected => {
                self.sessions.remove(index);
            }
        }
        true
    }

    fn set_volume(&mut self, volume: f32, context: &EventContext) -> Result<()> {
        if !volume.is_finite() {
            return Err(invalid_volume());
        }
        let volume = volume.clamp(0.0, 1.0);
        unsafe { self.endpoint.SetMasterVolumeLevelScalar(volume, context.guid())? };
        self.volume = volume;
        Ok(())
    }

    fn set_mute(&mut self, muted: bool, context: &EventContext) -> Result<()> {
        unsafe { self.endpoint.SetMute(muted, context.guid())? };
        self.muted = muted;
        Ok(())
    }

    fn set_app_volume(&mut self, app_key: &str, volume: f32, context: &EventContext) -> Result<()> {
        check_app_control(self.flow)?;
        let mut sessions = self.app_sessions(app_key)?;
        let levels: Vec<SessionLevel> = sessions.iter().map(|s| s.level).collect();
        let scaled = move_group(&levels, volume).ok_or_else(invalid_volume)?;
        let results = sessions.iter_mut().zip(scaled).map(|(session, level)| {
            unsafe { session.simple.SetMasterVolume(level.volume(), context.guid())? };
            session.level = level;
            Ok(())
        });
        first_error(results)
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
        apps.sort_by_cached_key(|a| (!a.is_system_sounds, a.display_name.to_lowercase()));

        DeviceInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            volume: self.volume,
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
    level: SessionLevel,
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
            session.refresh_levels()?;
            Ok(Some(session))
        }
    }

    /// Re-reads volume and mute from Windows; see [`Device::refresh_levels`].
    fn refresh_levels(&mut self) -> Result<bool> {
        let (volume, muted) = unsafe { (self.simple.GetMasterVolume()?, self.simple.GetMute()?.as_bool()) };
        let changed = self.level.observe(volume) | (muted != self.muted);
        self.muted = muted;
        Ok(changed)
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
    fn flows_round_trip() {
        for flow in [Flow::Output, Flow::Input] {
            assert_eq!(to_flow(to_data_flow(flow)), flow);
        }
    }
}
