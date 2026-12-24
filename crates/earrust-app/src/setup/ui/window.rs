//! Lifecycle of a setup window.
//!
//! As with the flyout, one async loop owns the window and makes all native
//! calls, since those re-enter gpui. The engine works on threads of its own;
//! what they report arrives in the same loop.

use std::cell::Cell;
use std::process;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use anyhow::{Context as _, Result};
use async_channel::{Receiver, Sender};
use earrust_theme::{SystemTheme, ThemeWatcher};
use gpui::{
    App, AppContext, AsyncApp, Bounds, Pixels, QuitMode, Size, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px,
    size,
};

use super::super::{
    Cancel, Failure, InstallOptions, Progress, Reason, System, check_user, exit_code,
    find_installation, inspect, install, open, uninstall,
};
use super::Look;
use super::face::{block_reason, window_title};
use super::session::SessionBlock;
use super::state::{Command, Found, Machine, Mode, Outcome, Screen, Success};
use super::view::{SetupView, window_size};
use crate::flyout::{Anchor, Rect};
use crate::platform::{taskbar, window_fx::NativeWindow};
use crate::preferences::ActiveLanguage;
use crate::theme::{Theme, ThemeSource};

/// Everything the loop waits for.
pub(super) enum Signal {
    /// From the view.
    Command(Command),
    Engine(Report),
    Theme(SystemTheme),
}

/// From the threads that work.
pub(super) enum Report {
    Found(Found),
    Progress(Progress),
    Finished(Outcome),
    Opened(Result<(), Reason>),
}

/// See [`super::run`]. A machine that is past the beginning is shown as it is.
/// `max_height` pretends that the screen is no higher than that, for previews.
pub(super) fn run(
    system: Arc<dyn System>,
    machine: Machine,
    look: Look,
    max_height: Option<Pixels>,
) -> i32 {
    // `None` until the window has done its part.
    let code = Rc::new(Cell::new(None));
    let workers = Rc::new(Workers::new(system));
    let (its_code, its_workers) = (code.clone(), workers.clone());
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            cx.spawn(async move |cx| {
                let result = show(machine, look, max_height, &its_workers, &its_code, cx).await;
                its_code.set(Some(result.unwrap_or_else(|error| {
                    eprintln!("earrust: the setup window failed: {error:#}");
                    exit_code::FAILED
                })));
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    // Whatever happened to the window: nothing is left half done. This is not
    // reached if the session has ended, see `finish_with_session`.
    workers.join();
    code.get().unwrap_or(exit_code::FAILED)
}

/// Keeps the process from ending while the engine is between two steps, should
/// Windows end the session. GPUI only gives a short time to what is returned
/// from here, so all of it happens before that.
///
/// Two gaps are accepted, both a matter of moments:
///
/// - If the message about the end arrives while GPUI is inside an update, it
///   cannot run this. It posts `WM_QUIT` instead and returns to Windows. If that
///   leaves the time, [`run`] still waits for the threads, but nothing is
///   cancelled, and the exit code is 1 even after a success.
/// - If it arrives when `code` is set but the loop has not quit yet, there is
///   nothing left to wait for, but GPUI ends the process with 0, whatever the
///   code is.
fn finish_with_session(
    window: WindowHandle<SetupView>,
    workers: Rc<Workers>,
    code: Rc<Cell<Option<i32>>>,
    cx: &App,
) {
    cx.on_app_quit(move |cx| {
        if code.get().is_none() {
            let code = window.update(cx, |view, _, _| workers.finish(view.machine_mut()));
            // It never comes to this without the window. GPUI would go on to
            // end the process as well, but as if everything were done.
            workers.join();
            process::exit(code.unwrap_or(exit_code::FAILED));
        }
        async {}
    })
    .detach();
}

/// Runs the blocking parts of the engine.
struct Workers {
    system: Arc<dyn System>,
    signals: Sender<Signal>,
    receiver: Receiver<Signal>,
    threads: Cell<Vec<JoinHandle<()>>>,
}

impl Workers {
    fn new(system: Arc<dyn System>) -> Self {
        let (signals, receiver) = async_channel::unbounded();
        Self {
            system,
            signals,
            receiver,
            threads: Cell::default(),
        }
    }

    /// Everything but [`Command::Close`].
    fn start(&self, command: Command, mode: Mode) {
        let (system, signals) = (self.system.clone(), self.signals.clone());
        // Only fails when nobody is interested any more.
        let report = move |report| {
            let _ = signals.try_send(Signal::Engine(report));
        };
        let thread = thread::spawn(move || {
            let system = &*system;
            // A panic in here would end the process with nothing undone, so
            // it does no more than this.
            let mut progress = |progress| report(Report::Progress(progress));
            let last = match command {
                Command::Look => Report::Found(look(system, mode)),
                Command::Install(options, cancel) => Report::Finished(Outcome::Install(
                    install_and_restart(system, options, &mut progress, &cancel),
                )),
                Command::Uninstall(options) => Report::Finished(Outcome::Uninstall(uninstall(
                    system,
                    options,
                    &mut progress,
                ))),
                Command::Open(exe) => Report::Opened(open(system, &exe)),
                Command::Close => return,
            };
            report(last);
        });
        let mut threads = self.threads.take();
        threads.retain(|thread| !thread.is_finished());
        threads.push(thread);
        self.threads.set(threads);
    }

    fn join(&self) {
        for thread in self.threads.take() {
            let _ = thread.join();
        }
    }

    /// Brings what is going on to its end: it is cancelled if that is still
    /// possible, and waited for in any case. Returns the exit code. Blocks, but
    /// the engine does not need this thread for anything.
    fn finish(&self, machine: &mut Machine) -> i32 {
        machine.hurry();
        self.join();
        let now = Instant::now();
        while let Ok(signal) = self.receiver.try_recv() {
            if let Signal::Engine(report) = signal {
                pass_on(machine, report, now);
            }
        }
        machine.tick(now);
        machine.exit_code()
    }
}

/// Installs, and starts EarRust again if it had to quit for that: nobody should
/// have to miss it. It is done here, before anybody hears of the success, so
/// that it happens exactly once whatever the user does with the window.
pub(super) fn install_and_restart(
    system: &dyn System,
    options: InstallOptions,
    progress: &mut dyn FnMut(Progress),
    cancel: &Cancel,
) -> Result<Success, Failure> {
    let installed = install(system, options, progress, cancel)?;
    let restart = installed.was_running.then(|| open(system, &installed.exe));
    Ok(Success { installed, restart })
}

/// What the first screen is about.
pub(in crate::setup) fn look(system: &dyn System, mode: Mode) -> Found {
    if let Err(reason) = check_user(system) {
        return Found::Nothing(reason);
    }
    match mode {
        Mode::Install => Found::Situation(inspect(system)),
        Mode::Uninstall => Found::Installation(find_installation(system)),
    }
}

/// Opens the window and serves it until it may close. Returns the exit code.
async fn show(
    machine: Machine,
    look: Look,
    max_height: Option<Pixels>,
    workers: &Rc<Workers>,
    code: &Rc<Cell<Option<i32>>>,
    cx: &mut AsyncApp,
) -> Result<i32> {
    let system = SystemTheme::read();
    let mut source = ThemeSource::new((&system).into(), look.animations, look.theme);
    let for_themes = workers.signals.clone();
    let watcher = ThemeWatcher::start_from(system, move |system| {
        let _ = for_themes.try_send(Signal::Theme(system));
    });
    if let Err(error) = &watcher {
        eprintln!("earrust: could not watch the Windows theme: {error}");
    }

    let (mode, starts) = (machine.mode(), *machine.screen() == Screen::Loading);
    let anchor = taskbar::anchor(None);
    let signals = workers.signals.clone();
    let mut theme = source.theme();
    let window = cx.update(|cx| {
        cx.set_global(ActiveLanguage(look.language));
        install_theme(theme, cx);
        let title = window_title(mode, look.language.strings);
        cx.open_window(
            options(&anchor, &theme, max_height, title),
            move |window, cx| cx.new(|cx| SetupView::new(machine, signals, window, cx)),
        )
    });
    let window = window.await?;
    cx.update(|cx| finish_with_session(window, workers.clone(), code.clone(), cx));
    let result = async {
        let native = window
            .update(cx, |_, window, _| NativeWindow::of(window))?
            .context("not a Win32 window")?;
        native.apply_theme(&theme);
        native.set_rect(centered(&anchor, &theme, max_height));
        native.show(true);
        let mut block = window.update(cx, |_, window, _| SessionBlock::of(window))?;
        window.update(cx, |view, _, cx| view.enter(cx))?;
        if starts {
            workers.start(Command::Look, mode);
        }

        while let Ok(signal) = workers.receiver.recv().await {
            match signal {
                Signal::Command(Command::Close) => break,
                Signal::Command(command) => {
                    explain_wait(&mut block, window, look, cx)?;
                    workers.start(command, mode);
                }
                Signal::Engine(report) => {
                    tell(window, report, cx)?;
                    explain_wait(&mut block, window, look, cx)?;
                }
                Signal::Theme(system) => {
                    source.update((&system).into());
                    let new = source.theme();
                    if new == theme {
                        continue;
                    }
                    let old = std::mem::replace(&mut theme, new);
                    cx.update(|cx| install_theme(theme, cx));
                    native.apply_theme(&theme);
                    if old.metric.text_scale != theme.metric.text_scale {
                        // The user may have moved it to another screen, but
                        // larger text needs a place where all of it is visible.
                        native.set_rect(centered(&taskbar::anchor(None), &theme, max_height));
                    }
                }
            }
        }
        window.read_with(cx, |view, _| view.machine().exit_code())
    }
    .await;
    // Also on errors: never leave a window behind.
    let _ = window.update(cx, |_, window, _| window.remove_window());
    result
}

fn tell(window: WindowHandle<SetupView>, report: Report, cx: &mut AsyncApp) -> Result<()> {
    window.update(cx, |view, window, cx| {
        view.act(window, cx, |machine, now| pass_on(machine, report, now));
    })
}

/// Tells Windows whether there is something to wait for before the session ends.
fn explain_wait(
    block: &mut Option<SessionBlock>,
    window: WindowHandle<SetupView>,
    look: Look,
    cx: &mut AsyncApp,
) -> Result<()> {
    if let Some(block) = block {
        let strings = look.language.strings;
        block.set(window.read_with(cx, |view, _| block_reason(view.machine(), strings))?);
    }
    Ok(())
}

fn pass_on(machine: &mut Machine, report: Report, now: Instant) -> Option<Command> {
    match report {
        Report::Found(found) => {
            machine.found(found, now);
            None
        }
        Report::Progress(progress) => {
            machine.progress(progress);
            None
        }
        Report::Finished(outcome) => machine.finished(outcome, now),
        Report::Opened(result) => machine.opened(result),
    }
}

fn install_theme(theme: Theme, cx: &mut App) {
    cx.set_reduce_motion(theme.reduce_motion);
    cx.set_global(theme);
}

fn options(
    anchor: &Anchor,
    theme: &Theme,
    max_height: Option<Pixels>,
    title: &'static str,
) -> WindowOptions {
    let rect = centered(anchor, theme, max_height);
    let logical = |physical: i32| px(physical as f32 / anchor.scale);
    let bounds = Bounds::new(
        point(logical(rect.left), logical(rect.top)),
        size(logical(rect.width()), logical(rect.height())),
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // For the taskbar. The visible one is drawn by the view.
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        focus: false,
        show: false,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: false,
        is_minimizable: true,
        window_background: WindowBackgroundAppearance::MicaBackdrop,
        ..Default::default()
    }
}

/// In the middle of the main screen, in its pixels.
fn centered(anchor: &Anchor, theme: &Theme, max_height: Option<Pixels>) -> Rect {
    let work = anchor.work;
    let logical = |physical: i32| px(physical as f32 / anchor.scale);
    let room = logical(work.height());
    let room = max_height.map_or(room, |height| height.min(room));
    let Size { width, height } = window_size(theme, size(logical(work.width()), room));
    let physical = |length: Pixels| (f32::from(length) * anchor.scale).round() as i32;
    let (width, height) = (
        physical(width).min(work.width()),
        physical(height).min(work.height()),
    );
    let left = work.left + (work.width() - width) / 2;
    let top = work.top + (work.height() - height) / 2;
    Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

#[cfg(test)]
mod tests;
