//! Lifecycle of a setup window.
//!
//! As with the flyout, one async loop owns the window and makes all native
//! calls, since those re-enter gpui. The engine works on threads of its own;
//! what they report arrives in the same loop.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use anyhow::{Context as _, Result};
use async_channel::{Receiver, Sender};
use earrust_theme::{SystemTheme, ThemeWatcher};
use gpui::{
    App, AppContext, AsyncApp, Bounds, Pixels, QuitMode, Size, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px,
    size,
};

use super::super::{
    Progress, Reason, System, check_user, exit_code, find_installation, inspect, install, open,
    uninstall,
};
use super::Look;
use super::state::{Command, Found, Machine, Mode, Outcome, Screen};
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
pub(super) fn run(system: Arc<dyn System>, machine: Machine, look: Look) -> i32 {
    let code = Rc::new(Cell::new(exit_code::FAILED));
    let workers = Rc::new(Workers::new(system));
    let (its_code, its_workers) = (code.clone(), workers.clone());
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            cx.spawn(async move |cx| {
                match show(machine, look, &its_workers, cx).await {
                    Ok(exit_code) => its_code.set(exit_code),
                    Err(error) => eprintln!("earrust: the setup window failed: {error:#}"),
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    // Whatever happened to the window: nothing is left half done.
    workers.join();
    code.get()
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
        let thread =
            thread::spawn(move || {
                let system = &*system;
                // A panic in here would end the process with nothing undone, so
                // it does no more than this.
                let mut progress = |progress| report(Report::Progress(progress));
                let last =
                    match command {
                        Command::Look => Report::Found(look(system, mode)),
                        Command::Install(options, cancel) => Report::Finished(Outcome::Install(
                            install(system, options, &mut progress, &cancel),
                        )),
                        Command::Uninstall(options) => Report::Finished(Outcome::Uninstall(
                            uninstall(system, options, &mut progress),
                        )),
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
}

/// What the first screen is about.
pub(super) fn look(system: &dyn System, mode: Mode) -> Found {
    if let Err(reason) = check_user(system) {
        return Found::Nothing(reason);
    }
    match mode {
        Mode::Install => Found::Situation(inspect(system)),
        Mode::Uninstall => Found::Installation(find_installation(system)),
    }
}

/// Opens the window and serves it until it may close. Returns the exit code.
async fn show(machine: Machine, look: Look, workers: &Workers, cx: &mut AsyncApp) -> Result<i32> {
    let system = SystemTheme::read();
    let animations = |system: &SystemTheme| look.animations.are_on(system.animations_enabled);
    let mut source = ThemeSource::new((&system).into(), animations(&system), look.theme);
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
        let title = look.language.strings.setup_title;
        cx.open_window(options(&anchor, &theme, title), move |window, cx| {
            cx.new(|cx| SetupView::new(machine, signals, window, cx))
        })
    });
    let window = window.await?;
    let result = async {
        let native = window
            .update(cx, |_, window, _| NativeWindow::of(window))?
            .context("not a Win32 window")?;
        native.apply_theme(&theme);
        native.set_rect(centered(&anchor, &theme));
        native.show(true);
        window.update(cx, |view, _, cx| view.enter(cx))?;
        if starts {
            workers.start(Command::Look, mode);
        }

        while let Ok(signal) = workers.receiver.recv().await {
            match signal {
                Signal::Command(Command::Close) => break,
                Signal::Command(command) => workers.start(command, mode),
                Signal::Engine(report) => tell(window, report, cx)?,
                Signal::Theme(system) => {
                    source.set_animations(animations(&system));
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
                        native.set_rect(centered(&taskbar::anchor(None), &theme));
                    }
                }
            }
        }
        window.update(cx, |view, _, _| view.exit_code())
    }
    .await;
    // Also on errors: never leave a window behind.
    let _ = window.update(cx, |_, window, _| window.remove_window());
    result
}

fn tell(window: WindowHandle<SetupView>, report: Report, cx: &mut AsyncApp) -> Result<()> {
    window.update(cx, |view, window, cx| {
        view.act(window, cx, |machine, now| match report {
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
        });
    })
}

fn install_theme(theme: Theme, cx: &mut App) {
    cx.set_reduce_motion(theme.reduce_motion);
    cx.set_global(theme);
}

fn options(anchor: &Anchor, theme: &Theme, title: &'static str) -> WindowOptions {
    let rect = centered(anchor, theme);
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
fn centered(anchor: &Anchor, theme: &Theme) -> Rect {
    let work = anchor.work;
    let logical = |physical: i32| px(physical as f32 / anchor.scale);
    let Size { width, height } =
        window_size(theme, size(logical(work.width()), logical(work.height())));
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
