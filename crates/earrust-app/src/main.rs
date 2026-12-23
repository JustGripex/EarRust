//! EarRust: a per-app volume mixer that lives in the notification area.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod cli;
mod components;
mod engine;
mod flyout;
mod icons;
mod motion;
mod platform;
mod preferences;
mod settings;
mod strings;
mod theme;
mod tray;
mod wheel;

use std::process::ExitCode;

use gpui::{QuitMode, WindowingRequest};

use crate::platform::instance::{Identity, InstanceGuard};

fn main() -> ExitCode {
    let options = match cli::Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(problem) => {
            eprintln!("earrust: {problem}\n\n{}", cli::USAGE);
            return ExitCode::FAILURE;
        }
    };
    let identity = Identity::of(options.is_development());
    let Some(_guard) = InstanceGuard::acquire(identity) else {
        tray::wake_running_instance(identity);
        return ExitCode::SUCCESS;
    };

    // Without windows there is no need for a graphics device yet; the flyout
    // requests one when it is about to open.
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            if let Err(error) = app::start(options, identity, cx) {
                eprintln!("earrust: could not start: {error:#}");
                cx.quit();
            }
        });
    ExitCode::SUCCESS
}
