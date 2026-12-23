//! Shows a complete update on this computer: a dummy program finds a release
//! on a local test server, replaces itself while it is running and starts the
//! new version. Then everything that has to be refused or undone.
//!
//! `cargo run -p earrust-update --example end_to_end`
//!
//! The dummy program is a copy of this one. Everything happens in a temporary
//! folder, and the exit code tells whether all expectations were met.

mod checks;
mod dummy;
mod scenes;
mod setup;
#[path = "../../tests/support/mod.rs"]
mod support;

use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use checks::Checks;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some((dummy::ROLE, rest)) = args.split_first().map(|(role, rest)| (&**role, rest)) {
        return exit_code(dummy::run(rest).map(|()| true));
    }
    exit_after(Duration::from_secs(180));
    exit_code(demonstrate())
}

fn demonstrate() -> Result<bool, Box<dyn std::error::Error>> {
    let mut checks = Checks::default();
    let setup = setup::Setup::new()?;
    scenes::update(&setup, &mut checks)?;
    scenes::refusals(&setup, &mut checks)?;
    scenes::rollback(&setup, &mut checks)?;
    scenes::crash(&setup, &mut checks)?;
    scenes::quit(&setup, &mut checks)?;

    println!("\nAfterwards");
    checks.expect("no dummy process is left", setup::no_dummy_runs());
    checks.expect("the temporary folder is removed", setup.remove());
    Ok(checks.summary())
}

fn exit_code(result: Result<bool, Box<dyn std::error::Error>>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("failed: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Ends this process if it is still running by then, so that nothing that
/// hangs can stay behind.
fn exit_after(limit: Duration) {
    thread::spawn(move || {
        thread::sleep(limit);
        eprintln!("still running after {limit:?}, giving up");
        std::process::exit(3);
    });
}
