//! EarRust: a per-app volume mixer that lives in the notification area.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod cli;
mod components;
mod engine;
mod flyout;
mod hotkey;
mod icons;
mod motion;
mod platform;
mod preferences;
mod settings;
mod setup;
mod strings;
mod theme;
mod tray;
mod updates;
mod wheel;

use std::process::{self, ExitCode};
use std::rc::Rc;

use earrust_update::Predecessor;
use gpui::{QuitMode, WindowingRequest};

use crate::cli::Task;
use crate::platform::instance::{Identity, InstanceGuard};
use crate::settings::{SettingsFile, store::Store};
use crate::setup::ui::Look;
use crate::updates::Ending;

fn main() -> ExitCode {
    platform::dll_search::system_only();
    // Asked for once: an update moves this file while the program runs.
    let exe = std::env::current_exe()
        .inspect_err(|error| eprintln!("earrust: where is this program? {error}"))
        .ok();
    let is_setup = exe.as_deref().is_some_and(cli::is_setup);
    let options = match cli::Options::parse_as(is_setup, std::env::args_os().skip(1)) {
        Ok(options) => options,
        Err(problem) => {
            eprintln!("earrust: {problem}\n\n{}", cli::usage());
            return ExitCode::FAILURE;
        }
    };
    // These come before everything that makes this process EarRust, such as the
    // instance and the tray icon, and never become it.
    match options.task {
        Task::App => {}
        Task::Preview(page) => {
            // Without a file of its own it goes by the defaults, not by what the
            // user has set.
            let settings = Store::open(options.config.map(SettingsFile::at)).settings();
            let look = Look::new(settings, options.language, options.theme);
            process::exit(page.run(look));
        }
        Task::Setup(setup) => process::exit(setup.run(options.language, options.theme)),
    }
    // The old version is waiting for this one. If this process ends without
    // having reported in, it goes on instead.
    let predecessor = options.after_update.and_then(Predecessor::find);
    let identity = Identity::of(options.is_development());
    let guard = if predecessor.is_some() {
        InstanceGuard::share(identity)
    } else {
        InstanceGuard::acquire(identity)
    };
    let Some(guard) = guard else {
        if predecessor.is_some() {
            return ExitCode::FAILURE;
        }
        tray::wake_running_instance(identity);
        return ExitCode::SUCCESS;
    };

    let refreshes = updates::may_refresh(&options);
    let ending = Rc::new(Ending::new(predecessor.is_some()));
    let its_ending = ending.clone();

    // Without windows there is no need for a graphics device yet; the flyout
    // requests one when it is about to open.
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(
            move |cx| match app::start(options, identity, exe.clone(), ending.clone(), cx) {
                Ok(()) => {
                    ending.started();
                    updates::settle_in(predecessor, ending, exe, refreshes, cx);
                }
                Err(error) => {
                    eprintln!("earrust: could not start: {error:#}");
                    cx.quit();
                }
            },
        );
    // The event loop has ended, and with it everything that belonged to it.
    drop(guard);
    its_ending.exit()
}
