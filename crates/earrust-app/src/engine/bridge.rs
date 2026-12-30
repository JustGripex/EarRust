//! The worker thread that owns the audio engine.
//!
//! Engine calls are synchronous round trips to a COM thread, so the UI thread
//! never makes them. It posts [`Command`]s here and receives [`Update`]s on an
//! async channel. Bursts, such as a slider drag, are coalesced on the way.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use earrust_core::{AudioEngine, AudioEvent, DevicePeak, Flow, Snapshot};

use super::demo::DemoMixer;
use super::read_only::ReadOnly;
use super::route::{self, AppRef, Route};

/// First pause after a failed attempt to start the engine.
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(1);
/// Longest pause between two attempts to start the engine.
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
/// How long quitting waits for the engine to let go of what it holds. It takes
/// a few milliseconds; the limit is for an engine that hangs in a call to
/// Windows, and well below what a version that ended this one waits for it.
const QUIT_PATIENCE: Duration = Duration::from_secs(1);
/// The name of the worker thread.
const WORKER: &str = "earrust-bridge";
/// The thread of the engine.
const ENGINE: &str = earrust_core::ENGINE_THREAD;

/// Where audio data comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The real devices of this machine.
    System,
    /// The same, but every change is dropped before it reaches them.
    SystemReadOnly,
    /// An in-memory fake; nothing on the machine is read or changed.
    Demo,
    /// The same without any device, to see the empty state.
    DemoEmpty,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    SetDeviceVolume {
        device: String,
        volume: f32,
    },
    SetDeviceMute {
        device: String,
        muted: bool,
    },
    SetAppVolume {
        device: String,
        app: String,
        volume: f32,
    },
    SetAppMute {
        device: String,
        app: String,
        muted: bool,
    },
    /// Make a device the default of its flow for ordinary audio.
    SetDefaultDevice {
        flow: Flow,
        device: String,
    },
    /// Make a device the default of its flow for calls.
    SetCommunicationsDevice {
        flow: Flow,
        device: String,
    },
    /// Allow or forbid volumes above 1.0 for playback devices and the apps on
    /// them. Forbidding brings those that are above back to 1.0.
    SetBoost(bool),
    /// Send the sound of an app somewhere else, wherever it plays now.
    RouteApp {
        app: AppRef,
        route: Route,
    },
    /// Answer with where the sound of an app is sent.
    QueryRoute {
        app: AppRef,
        /// Comes back with the answer.
        request: u64,
    },
    /// Answer with fresh peak values of these devices once.
    PollPeaks {
        devices: Vec<String>,
    },
    /// Answer with a snapshot even if nothing changed.
    Refresh,
    /// The engine reported a change.
    Changed,
    /// The app ends: stop the engine, which gives every boosted app its own
    /// sound back, and end the worker.
    Quit,
}

#[derive(Clone, Debug)]
pub enum Update {
    Snapshot(Snapshot),
    /// Without the devices that have just gone away.
    Peaks(Vec<DevicePeak>),
    /// `None` if there is no single answer for the whole app, or none at all.
    Route {
        request: u64,
        route: Option<Route>,
    },
    /// The sound of this app could not be sent where it was asked to go.
    RouteRejected(AppRef),
    /// The engine could not start or has stopped; the bridge keeps retrying.
    Unavailable,
}

/// Whether the worker has ended, for whoever waits for that.
#[derive(Default)]
struct Ended {
    is_so: Mutex<bool>,
    changed: Condvar,
}

impl Ended {
    fn set(&self) {
        *self.is_so.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.changed.notify_all();
    }

    /// Returns when it is so, or when `patience` has run out.
    fn wait(&self, patience: Duration) {
        let is_so = self.is_so.lock().unwrap_or_else(PoisonError::into_inner);
        // Either way the caller goes on; a poisoned lock changes nothing.
        let _ = self
            .changed
            .wait_timeout_while(is_so, patience, |is_so| !*is_so);
    }
}

/// UI-side handle to the worker.
#[derive(Clone)]
pub struct Bridge {
    source: Source,
    commands: Sender<Command>,
    ended: Arc<Ended>,
    /// Whether the worker has a source at the moment that takes commands.
    serving: Arc<AtomicBool>,
}

impl Bridge {
    /// Spawns the worker. Updates arrive on the returned channel, beginning
    /// with a first snapshot as soon as the engine is up.
    pub fn start(source: Source) -> std::io::Result<(Self, async_channel::Receiver<Update>)> {
        let (command_tx, command_rx) = mpsc::channel();
        let (update_tx, update_rx) = async_channel::unbounded();
        let event_tx = command_tx.clone();
        let ended = Arc::new(Ended::default());
        let serving = Arc::new(AtomicBool::new(false));
        let (its_ended, its_serving) = (ended.clone(), serving.clone());
        std::thread::Builder::new()
            .name(WORKER.into())
            .spawn(move || {
                run(source, &command_rx, &event_tx, &update_tx, &its_serving);
                // Only now is the engine gone, with everything it held.
                its_ended.set();
            })?;
        Ok((
            Self {
                source,
                commands: command_tx,
                ended,
                serving,
            },
            update_rx,
        ))
    }

    /// Ends the worker and waits until its engine is gone. The process ends
    /// right after this, and what the engine has not put back by then stays
    /// as it is: an app that is boosted has its own sound turned down to
    /// nothing, and would stay silent.
    pub fn shut_down(&self) {
        self.send(Command::Quit);
        // Without a source nothing is held, and nobody would answer.
        if self.serving.load(Ordering::Acquire) {
            self.ended.wait(QUIT_PATIENCE);
        }
    }

    /// Makes a panic stop the engine before the program ends. The program is
    /// built to abort on a panic, and an engine that is cut off leaves every
    /// app silent that it was boosting, until an EarRust runs again.
    ///
    /// This is for the whole process and for good, so only the app calls it.
    pub fn stop_on_panic(&self) {
        // Where a panic only ends its thread, as in a development build, the
        // program lives on and still needs its engine.
        if !cfg!(panic = "abort") {
            return;
        }
        let bridge = self.clone();
        let earlier = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // First the message: should the rest go wrong, it is out.
            earlier(info);
            if can_end(std::thread::current().name()) {
                bridge.shut_down();
            }
        }));
    }

    pub fn source(&self) -> Source {
        self.source
    }

    pub fn send(&self, command: Command) {
        // Only fails when the worker is gone, which only happens at shutdown.
        let _ = self.commands.send(command);
    }

    /// A bridge whose commands go to a plain channel, for tests.
    #[cfg(test)]
    pub fn detached() -> (Self, Receiver<Command>) {
        let (commands, receiver) = mpsc::channel();
        let source = Source::Demo;
        let (ended, serving) = (Arc::default(), Arc::default());
        (
            Self {
                source,
                commands,
                ended,
                serving,
            },
            receiver,
        )
    }
}

/// Whether a thread of this name that panics can still have the engine
/// stopped. The two that stop it cannot: they would wait for themselves.
fn can_end(panicking: Option<&str>) -> bool {
    !matches!(panicking, Some(WORKER | ENGINE))
}

/// Why an audio source did not do what it was asked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// This request failed; the next one may well succeed.
    Rejected,
    /// The source is gone for good and has to be started again.
    Stopped,
}

impl From<earrust_core::Error> for Failure {
    fn from(error: earrust_core::Error) -> Self {
        match error {
            earrust_core::Error::EngineStopped => Self::Stopped,
            _ => Self::Rejected,
        }
    }
}

/// What the worker needs from an audio source.
pub trait Backend {
    fn snapshot(&mut self) -> Result<Snapshot, Failure>;
    fn peaks(&mut self, device: &str) -> Result<DevicePeak, Failure>;
    /// Where an app is sent, if all of its processes go the same way.
    fn route(&mut self, app: &AppRef) -> Result<Option<Route>, Failure>;
    fn execute(&mut self, command: &Command) -> Result<(), Failure>;
}

impl Backend for AudioEngine {
    fn snapshot(&mut self) -> Result<Snapshot, Failure> {
        Ok(AudioEngine::snapshot(self)?)
    }

    fn peaks(&mut self, device: &str) -> Result<DevicePeak, Failure> {
        Ok(self.peaks_for(device)?)
    }

    fn route(&mut self, app: &AppRef) -> Result<Option<Route>, Failure> {
        let snapshot = AudioEngine::snapshot(self)?;
        let processes = route::processes(&snapshot, app).ok_or(Failure::Rejected)?;
        route::common(&processes, |pid| Ok(self.app_route(pid)?.into()))
    }

    fn execute(&mut self, command: &Command) -> Result<(), Failure> {
        match command {
            Command::SetDeviceVolume { device, volume } => self.set_device_volume(device, *volume),
            Command::SetDeviceMute { device, muted } => self.set_device_mute(device, *muted),
            Command::SetAppVolume {
                device,
                app,
                volume,
            } => self.set_app_volume(device, app, *volume),
            Command::SetAppMute { device, app, muted } => self.set_app_mute(device, app, *muted),
            Command::SetDefaultDevice { device, .. } => self.set_default_device(device),
            Command::SetCommunicationsDevice { device, .. } => {
                self.set_default_communications_device(device)
            }
            Command::SetBoost(enabled) => self.set_boost(*enabled),
            Command::RouteApp { app, route } => {
                let snapshot = AudioEngine::snapshot(self)?;
                let processes = route::processes(&snapshot, app).ok_or(Failure::Rejected)?;
                return route::pin_all(&processes, |pid| Ok(self.route_app(pid, route.device())?));
            }
            Command::PollPeaks { .. }
            | Command::QueryRoute { .. }
            | Command::Refresh
            | Command::Changed
            | Command::Quit => Ok(()),
        }
        .map_err(Failure::from)
    }
}

/// Why [`serve`] returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// Nobody is listening any more; the app is shutting down.
    Closed,
    /// The audio source stopped working.
    Stopped,
}

fn run(
    source: Source,
    commands: &Receiver<Command>,
    events: &Sender<Command>,
    updates: &async_channel::Sender<Update>,
    serving: &AtomicBool,
) {
    match source {
        Source::Demo => {
            serving.store(true, Ordering::Release);
            serve(&mut DemoMixer::new(events.clone()), commands, updates);
        }
        Source::DemoEmpty => {
            serving.store(true, Ordering::Release);
            serve(&mut DemoMixer::empty(events.clone()), commands, updates);
        }
        Source::System => run_engine(commands, events, updates, serving, false),
        Source::SystemReadOnly => run_engine(commands, events, updates, serving, true),
    }
}

/// Keeps the engine running: starts it, retrying with growing pauses, and
/// starts it again should it stop. The Windows audio service may still be
/// starting when we launch at logon, and it can be restarted at any time.
fn run_engine(
    commands: &Receiver<Command>,
    events: &Sender<Command>,
    updates: &async_channel::Sender<Update>,
    serving: &AtomicBool,
    read_only: bool,
) {
    let mut delay = FIRST_RETRY_DELAY;
    loop {
        if let Ok((mut engine, changes)) = AudioEngine::start() {
            serving.store(true, Ordering::Release);
            let events = events.clone();
            // Without this thread changes made elsewhere go unnoticed, but
            // everything else still works.
            let _ = std::thread::Builder::new()
                .name("earrust-events".into())
                .spawn(move || forward_events(&changes, &events));
            // Meant for the previous engine, and by now out of date. Only
            // the end of the app is never out of date.
            let quit = commands.try_iter().any(|command| command == Command::Quit);
            let started = Instant::now();
            let end = if quit {
                drop(engine);
                End::Closed
            } else if read_only {
                serve(&mut ReadOnly(engine), commands, updates)
            } else {
                let end = serve(&mut engine, commands, updates);
                // Before anybody is told that nothing is served any more.
                drop(engine);
                end
            };
            serving.store(false, Ordering::Release);
            if end == End::Closed {
                return;
            }
            if started.elapsed() > MAX_RETRY_DELAY {
                delay = FIRST_RETRY_DELAY;
            }
        }
        if updates.send_blocking(Update::Unavailable).is_err() {
            return;
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(MAX_RETRY_DELAY);
    }
}

/// Every event leads to a new snapshot, so only the fact that something
/// happened is passed on.
fn forward_events(changes: &Receiver<AudioEvent>, commands: &Sender<Command>) {
    while changes.recv().is_ok() {
        while changes.try_recv().is_ok() {}
        if commands.send(Command::Changed).is_err() {
            return;
        }
    }
    // The engine is gone; asking it for a snapshot brings that to light.
    let _ = commands.send(Command::Changed);
}

fn serve(
    backend: &mut dyn Backend,
    commands: &Receiver<Command>,
    updates: &async_channel::Sender<Update>,
) -> End {
    let mut last: Option<Snapshot> = None;
    let mut publish = |backend: &mut dyn Backend, force: bool| {
        let snapshot = match backend.snapshot() {
            Ok(snapshot) => snapshot,
            Err(Failure::Rejected) => return Ok(()),
            Err(Failure::Stopped) => return Err(End::Stopped),
        };
        if !force && last.as_ref() == Some(&snapshot) {
            return Ok(());
        }
        last = Some(snapshot.clone());
        updates
            .send_blocking(Update::Snapshot(snapshot))
            .map_err(|_| End::Closed)
    };
    if let Err(end) = publish(backend, true) {
        return end;
    }

    while let Ok(first) = commands.recv() {
        let mut batch = vec![first];
        batch.extend(commands.try_iter());
        let served = execute_all(backend, coalesce(batch), updates).and_then(|outcome| {
            if outcome.changed || outcome.refresh {
                publish(backend, outcome.refresh)?;
            }
            Ok(())
        });
        if let Err(end) = served {
            return end;
        }
    }
    End::Closed
}

/// What has to be published after a batch.
#[derive(Clone, Copy, Debug, Default)]
struct Outcome {
    changed: bool,
    /// Publish even if nothing changed.
    refresh: bool,
}

fn execute_all(
    backend: &mut dyn Backend,
    batch: Vec<Command>,
    updates: &async_channel::Sender<Update>,
) -> Result<Outcome, End> {
    let mut outcome = Outcome::default();
    let mut rejected: Vec<Command> = Vec::new();
    for command in batch {
        match command {
            Command::PollPeaks { devices } => {
                let mut peaks = Vec::with_capacity(devices.len());
                for device in &devices {
                    match backend.peaks(device) {
                        Ok(peak) => peaks.push(peak),
                        Err(Failure::Rejected) => {}
                        Err(Failure::Stopped) => return Err(End::Stopped),
                    }
                }
                updates
                    .send_blocking(Update::Peaks(peaks))
                    .map_err(|_| End::Closed)?;
            }
            Command::QueryRoute { app, request } => {
                let route = match backend.route(&app) {
                    Ok(route) => route,
                    Err(Failure::Rejected) => None,
                    Err(Failure::Stopped) => return Err(End::Stopped),
                };
                updates
                    .send_blocking(Update::Route { request, route })
                    .map_err(|_| End::Closed)?;
            }
            Command::Changed => outcome.changed = true,
            Command::Refresh => outcome.refresh = true,
            // What the user did before quitting has been done by now; what
            // comes after it is not wanted any more.
            Command::Quit => return Err(End::Closed),
            // Without the volume that came with it, this would make the old
            // and possibly much louder one audible.
            unmute if is_unmute(&unmute) && rejected.iter().any(|v| same_target(v, &unmute)) => {
                outcome.refresh = true;
            }
            command => {
                outcome.changed = true;
                match backend.execute(&command) {
                    Ok(()) => {}
                    Err(Failure::Stopped) => return Err(End::Stopped),
                    // The UI shows a value that never took effect; a forced
                    // snapshot corrects it.
                    Err(Failure::Rejected) => {
                        outcome.refresh = true;
                        // Nothing on screen would tell otherwise.
                        if let Command::RouteApp { app, .. } = &command {
                            updates
                                .send_blocking(Update::RouteRejected(app.clone()))
                                .map_err(|_| End::Closed)?;
                        }
                        rejected.push(command);
                    }
                }
            }
        }
    }
    Ok(outcome)
}

/// Coalesces what lies between two switches of the boost, and leaves every
/// switch where it is. A volume means something else on either side of one:
/// above 1.0 it only counts while the boost is on, and turning the boost off
/// takes it back to 1.0. Moved across, or without a switch that a later one
/// seems to undo, something could end up louder than the user left it.
fn coalesce(batch: Vec<Command>) -> Vec<Command> {
    let mut kept = Vec::with_capacity(batch.len());
    let mut part = Vec::new();
    for command in batch {
        if matches!(command, Command::SetBoost(_)) {
            kept.append(&mut coalesce_part(std::mem::take(&mut part)));
            kept.push(command);
        } else {
            part.push(command);
        }
    }
    kept.append(&mut coalesce_part(part));
    kept
}

/// Drops every command a later one of the same kind and target supersedes.
/// Otherwise the order is kept, except that a volume always runs before an
/// unmute of the same target, so that no older, louder volume is ever heard.
fn coalesce_part(batch: Vec<Command>) -> Vec<Command> {
    let mut kept: Vec<Command> = Vec::with_capacity(batch.len());
    for command in batch {
        if is_volume(&command) {
            let place = kept
                .iter()
                .position(|k| same_target(k, &command) && (is_volume(k) || is_unmute(k)));
            match place {
                Some(index) if is_volume(&kept[index]) => kept[index] = command,
                Some(index) => kept.insert(index, command),
                None => kept.push(command),
            }
        } else {
            kept.retain(|earlier| !supersedes(&command, earlier));
            kept.push(command);
        }
    }
    kept
}

fn is_volume(command: &Command) -> bool {
    matches!(
        command,
        Command::SetDeviceVolume { .. } | Command::SetAppVolume { .. }
    )
}

fn is_unmute(command: &Command) -> bool {
    matches!(
        command,
        Command::SetDeviceMute { muted: false, .. } | Command::SetAppMute { muted: false, .. }
    )
}

/// The device, and the app on it if any, whose volume or mute state is set.
fn target(command: &Command) -> Option<(&str, Option<&str>)> {
    match command {
        Command::SetDeviceVolume { device, .. } | Command::SetDeviceMute { device, .. } => {
            Some((device, None))
        }
        Command::SetAppVolume { device, app, .. } | Command::SetAppMute { device, app, .. } => {
            Some((device, Some(app)))
        }
        _ => None,
    }
}

fn same_target(a: &Command, b: &Command) -> bool {
    target(a).is_some_and(|target_a| Some(target_a) == target(b))
}

fn supersedes(later: &Command, earlier: &Command) -> bool {
    match (later, earlier) {
        // Only the latest answer is of any use.
        (Command::PollPeaks { .. }, Command::PollPeaks { .. })
        | (Command::QueryRoute { .. }, Command::QueryRoute { .. }) => true,
        (Command::RouteApp { app, .. }, Command::RouteApp { app: other, .. }) => app == other,
        // Output and input each have their own defaults.
        (Command::SetDefaultDevice { flow, .. }, Command::SetDefaultDevice { flow: other, .. })
        | (
            Command::SetCommunicationsDevice { flow, .. },
            Command::SetCommunicationsDevice { flow: other, .. },
        ) => flow == other,
        _ if target(later).is_some() => {
            is_volume(later) == is_volume(earlier) && same_target(later, earlier)
        }
        _ => later == earlier,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_volume(app: &str, volume: f32) -> Command {
        Command::SetAppVolume {
            device: "d".into(),
            app: app.into(),
            volume,
        }
    }

    fn poll(device: &str) -> Command {
        Command::PollPeaks {
            devices: vec![device.into()],
        }
    }

    #[test]
    fn a_drag_collapses_to_its_last_value() {
        let batch = vec![
            app_volume("a", 0.1),
            app_volume("b", 0.5),
            app_volume("a", 0.2),
            app_volume("a", 0.3),
        ];
        assert_eq!(
            coalesce(batch),
            vec![app_volume("a", 0.3), app_volume("b", 0.5)]
        );
    }

    #[test]
    fn different_kinds_do_not_supersede_each_other() {
        let mute = Command::SetAppMute {
            device: "d".into(),
            app: "a".into(),
            muted: true,
        };
        let batch = vec![app_volume("a", 0.1), mute.clone(), poll("d"), poll("e")];
        assert_eq!(coalesce(batch), vec![app_volume("a", 0.1), mute, poll("e")]);
    }

    #[test]
    fn choosing_an_output_does_not_cancel_choosing_an_input() {
        let pick = |flow, device: &str| Command::SetDefaultDevice {
            flow,
            device: device.into(),
        };
        let calls = Command::SetCommunicationsDevice {
            flow: Flow::Output,
            device: "a".into(),
        };
        let batch = vec![
            pick(Flow::Output, "a"),
            pick(Flow::Input, "m"),
            calls.clone(),
            pick(Flow::Output, "b"),
        ];
        assert_eq!(
            coalesce(batch),
            vec![pick(Flow::Input, "m"), calls, pick(Flow::Output, "b")]
        );
    }

    fn route(app: &str, device: &str) -> Command {
        Command::RouteApp {
            app: app_ref(app),
            route: Route::Device(device.into()),
        }
    }

    fn app_ref(app: &str) -> AppRef {
        AppRef {
            device: "d".into(),
            app: app.into(),
        }
    }

    #[test]
    fn only_a_later_route_of_the_same_app_cancels_a_route() {
        let mute = Command::SetAppMute {
            device: "d".into(),
            app: "a".into(),
            muted: false,
        };
        let batch = vec![
            route("a", "x"),
            app_volume("a", 0.1),
            route("b", "x"),
            mute.clone(),
            app_volume("a", 0.2),
            route("a", "y"),
            poll("d"),
            Command::Refresh,
        ];
        assert_eq!(
            coalesce(batch),
            vec![
                app_volume("a", 0.2),
                route("b", "x"),
                mute,
                route("a", "y"),
                poll("d"),
                Command::Refresh,
            ]
        );
        // Going back and forth ends where the user went last.
        let batch = vec![route("a", "x"), route("a", "y"), route("a", "x")];
        assert_eq!(coalesce(batch), vec![route("a", "x")]);
        // The same app on another device may consist of other processes.
        let elsewhere = Command::RouteApp {
            app: AppRef {
                device: "e".into(),
                app: "a".into(),
            },
            route: Route::Default,
        };
        let batch = vec![route("a", "x"), elsewhere];
        assert_eq!(coalesce(batch.clone()), batch);
    }

    #[test]
    fn a_question_is_answered_as_of_the_routes_before_it() {
        let ask = |app, request| Command::QueryRoute {
            app: app_ref(app),
            request,
        };
        let batch = vec![ask("a", 1), route("a", "x"), ask("a", 2)];
        assert_eq!(coalesce(batch), vec![route("a", "x"), ask("a", 2)]);
        // Only one list is open at a time.
        let batch = vec![ask("a", 1), ask("b", 2)];
        assert_eq!(coalesce(batch), vec![ask("b", 2)]);
    }

    #[test]
    fn demo_source_answers_with_a_snapshot_and_applies_commands() {
        let (bridge, updates) = Bridge::start(Source::Demo).expect("spawn worker");
        let Ok(Update::Snapshot(first)) = updates.recv_blocking() else {
            panic!("expected a snapshot")
        };
        let device = first
            .default_device()
            .expect("demo has a default device")
            .id
            .clone();
        bridge.send(Command::SetDeviceVolume {
            device: device.clone(),
            volume: 0.25,
        });
        let Ok(Update::Snapshot(second)) = updates.recv_blocking() else {
            panic!("expected a snapshot")
        };
        assert_eq!(second.device(&device).map(|d| d.volume), Some(0.25));
        bridge.send(poll(&device));
        assert!(matches!(
            updates.recv_blocking(),
            Ok(Update::Peaks(peaks)) if peaks.len() == 1
        ));
    }

    #[test]
    fn quitting_waits_until_the_worker_has_let_go_of_its_source() {
        let (bridge, updates) = Bridge::start(Source::Demo).expect("spawn worker");
        assert!(matches!(updates.recv_blocking(), Ok(Update::Snapshot(_))));
        let started = Instant::now();
        bridge.shut_down();
        assert!(
            *bridge.ended.is_so.lock().unwrap(),
            "came back before the worker had ended"
        );
        assert!(started.elapsed() < QUIT_PATIENCE, "only gave up waiting");
        // Whatever is asked afterwards goes nowhere and holds nothing up.
        bridge.send(volume(0.5));
        bridge.shut_down();
    }

    #[test]
    fn a_panic_stops_the_engine_unless_it_is_in_a_thread_that_would_have_to() {
        assert!(can_end(Some("main")));
        assert!(can_end(None));
        assert!(!can_end(Some(WORKER)));
        assert!(!can_end(Some(ENGINE)));
    }

    #[test]
    fn quitting_does_not_wait_for_a_worker_without_a_source() {
        let (bridge, _commands) = Bridge::detached();
        let started = Instant::now();
        bridge.shut_down();
        assert!(started.elapsed() < QUIT_PATIENCE);
    }

    #[test]
    fn what_was_asked_before_quitting_is_done_and_nothing_after_it() {
        let (updates, _receiver) = async_channel::unbounded();
        let mut backend = Fake {
            snapshots_left: 1,
            ..Fake::default()
        };
        let batch = vec![volume(0.3), Command::Quit, mute(true)];
        let end = execute_all(&mut backend, coalesce(batch), &updates).map(|_| ());
        assert_eq!(end, Err(End::Closed));
        assert_eq!(backend.executed, [volume(0.3)]);
    }

    fn volume(volume: f32) -> Command {
        Command::SetDeviceVolume {
            device: "d".into(),
            volume,
        }
    }

    fn mute(muted: bool) -> Command {
        Command::SetDeviceMute {
            device: "d".into(),
            muted,
        }
    }

    /// The case from the review: muted at 90 %, dragged down and up again.
    #[test]
    fn an_unmute_never_overtakes_the_volume() {
        assert_eq!(
            coalesce(vec![volume(0.2), mute(false), volume(0.3)]),
            vec![volume(0.3), mute(false)]
        );
        assert_eq!(
            coalesce(vec![mute(false), volume(0.3)]),
            vec![volume(0.3), mute(false)]
        );
        // Another target does not get in the way.
        assert_eq!(
            coalesce(vec![mute(false), app_volume("a", 0.3)]),
            vec![mute(false), app_volume("a", 0.3)]
        );
    }

    /// Every short sequence ends in the same state as without coalescing, and
    /// is never audible at a volume other than the final one.
    #[test]
    fn coalescing_is_exact_and_never_louder() {
        let choices = [volume(0.2), volume(0.3), mute(true), mute(false)];
        let run = |commands: &[Command], check: bool| {
            let (mut level, mut muted) = (0.9, true);
            let mut heard = Vec::new();
            for command in commands {
                match command {
                    Command::SetDeviceVolume { volume, .. } => level = *volume,
                    Command::SetDeviceMute { muted: m, .. } => muted = *m,
                    _ => unreachable!(),
                }
                if !muted {
                    heard.push(level);
                }
            }
            if check {
                assert!(heard.iter().all(|h| *h == level), "{commands:?}");
            }
            (level, muted)
        };
        for code in 0..4usize.pow(5) {
            let batch: Vec<Command> = (0..5)
                .map(|digit| choices[code / 4usize.pow(digit) % 4].clone())
                .collect();
            let expected = run(&batch, false);
            assert_eq!(run(&coalesce(batch.clone()), true), expected, "{batch:?}");
        }
    }

    /// Does what the engine does with volumes and the boost.
    fn play(commands: &[Command]) -> (f32, bool) {
        let (mut level, mut boost) = (0.9_f32, false);
        for command in commands {
            match command {
                Command::SetDeviceVolume { volume, .. } => {
                    level = volume.clamp(0.0, if boost { 2.0 } else { 1.0 });
                }
                Command::SetBoost(enabled) => {
                    boost = *enabled;
                    if !boost {
                        level = level.min(1.0);
                    }
                }
                _ => unreachable!(),
            }
        }
        (level, boost)
    }

    #[test]
    fn nothing_crosses_a_switch_of_the_boost() {
        let boost = Command::SetBoost;
        // Up to 180 %, boost off and on again: it has to end at 100 %.
        let batch = vec![boost(true), volume(1.8), boost(false), boost(true)];
        assert_eq!(coalesce(batch.clone()), batch);
        assert_eq!(play(&coalesce(batch)), (1.0, true));
        // The volume from after the switch does not run before it.
        let batch = vec![volume(0.5), boost(true), volume(1.5)];
        assert_eq!(coalesce(batch.clone()), batch);
        assert_eq!(
            coalesce(vec![mute(false), boost(true), volume(1.5)]),
            vec![mute(false), boost(true), volume(1.5)]
        );
        // On each side things are coalesced as ever.
        assert_eq!(
            coalesce(vec![
                volume(0.2),
                volume(0.3),
                boost(true),
                mute(false),
                volume(1.2),
                volume(1.4),
            ]),
            vec![volume(0.3), boost(true), volume(1.4), mute(false)]
        );
    }

    /// Every short sequence ends as it would without coalescing.
    #[test]
    fn coalescing_is_exact_around_the_boost() {
        let choices = [
            volume(0.4),
            volume(1.6),
            Command::SetBoost(true),
            Command::SetBoost(false),
        ];
        for code in 0..4usize.pow(6) {
            let batch: Vec<Command> = (0..6)
                .map(|digit| choices[code / 4usize.pow(digit) % 4].clone())
                .collect();
            assert_eq!(play(&coalesce(batch.clone())), play(&batch), "{batch:?}");
        }
    }

    /// Answers with prepared failures and records what was executed.
    #[derive(Default)]
    struct Fake {
        executed: Vec<Command>,
        volume_failure: Option<Failure>,
        route_failure: Option<Failure>,
        snapshots_left: usize,
    }

    impl Backend for Fake {
        fn snapshot(&mut self) -> Result<Snapshot, Failure> {
            self.snapshots_left = self.snapshots_left.checked_sub(1).ok_or(Failure::Stopped)?;
            Ok(Snapshot::default())
        }

        fn peaks(&mut self, _: &str) -> Result<DevicePeak, Failure> {
            Err(Failure::Rejected)
        }

        fn route(&mut self, app: &AppRef) -> Result<Option<Route>, Failure> {
            match self.route_failure {
                Some(failure) => Err(failure),
                None => Ok(Some(Route::Device(app.app.clone()))),
            }
        }

        fn execute(&mut self, command: &Command) -> Result<(), Failure> {
            if let (Command::RouteApp { .. }, Some(failure)) = (command, self.route_failure) {
                return Err(failure);
            }
            if let (true, Some(failure)) = (is_volume(command), self.volume_failure) {
                return Err(failure);
            }
            self.executed.push(command.clone());
            Ok(())
        }
    }

    #[test]
    fn a_rejected_volume_also_cancels_the_unmute() {
        let (updates, _receiver) = async_channel::unbounded();
        let mut backend = Fake {
            volume_failure: Some(Failure::Rejected),
            ..Fake::default()
        };
        let batch = vec![volume(0.2), mute(false), app_volume("a", 0.1)];
        let outcome = execute_all(&mut backend, batch, &updates).expect("still running");
        assert!(outcome.refresh);
        assert_eq!(backend.executed, Vec::new());
        // An unmute on its own is fine.
        execute_all(&mut backend, vec![mute(false)], &updates).expect("still running");
        assert_eq!(backend.executed, vec![mute(false)]);
    }

    #[test]
    fn a_rejected_route_is_reported_and_the_rest_goes_on() {
        let (updates, receiver) = async_channel::unbounded();
        let batch = || vec![route("a", "x"), app_volume("a", 0.1)];
        let mut backend = Fake::default();
        let outcome = execute_all(&mut backend, batch(), &updates).expect("still running");
        assert!(outcome.changed && !outcome.refresh);
        assert_eq!(backend.executed, batch());
        assert!(receiver.is_empty(), "the next snapshot tells");

        let mut backend = Fake {
            route_failure: Some(Failure::Rejected),
            ..Fake::default()
        };
        execute_all(&mut backend, batch(), &updates).expect("still running");
        assert_eq!(backend.executed, vec![app_volume("a", 0.1)]);
        assert!(matches!(
            receiver.try_recv(),
            Ok(Update::RouteRejected(app)) if app == app_ref("a")
        ));
    }

    #[test]
    fn a_route_that_cannot_be_told_is_still_an_answer() {
        let (updates, receiver) = async_channel::unbounded();
        let ask = |route_failure| {
            let mut backend = Fake {
                route_failure,
                ..Fake::default()
            };
            let batch = vec![Command::QueryRoute {
                app: app_ref("a"),
                request: 7,
            }];
            let result = execute_all(&mut backend, batch, &updates);
            assert!(result.is_err() || !result.is_ok_and(|it| it.changed || it.refresh));
            match receiver.try_recv() {
                Ok(Update::Route { request: 7, route }) => Some(route),
                _ => None,
            }
        };
        assert_eq!(ask(None), Some(Some(Route::Device("a".into()))));
        assert_eq!(ask(Some(Failure::Rejected)), Some(None));
        assert_eq!(ask(Some(Failure::Stopped)), None);
    }

    #[test]
    fn a_stopped_engine_ends_serving() {
        let (updates, _receiver) = async_channel::unbounded();
        let (sender, commands) = mpsc::channel();
        sender.send(Command::Changed).expect("receiver exists");
        let mut backend = Fake {
            snapshots_left: 1,
            ..Fake::default()
        };
        assert_eq!(serve(&mut backend, &commands, &updates), End::Stopped);

        sender.send(volume(0.2)).expect("receiver exists");
        let mut backend = Fake {
            snapshots_left: 9,
            volume_failure: Some(Failure::Stopped),
            ..Fake::default()
        };
        assert_eq!(serve(&mut backend, &commands, &updates), End::Stopped);

        drop(sender);
        let mut backend = Fake {
            snapshots_left: 9,
            ..Fake::default()
        };
        assert_eq!(serve(&mut backend, &commands, &updates), End::Closed);
    }
}
