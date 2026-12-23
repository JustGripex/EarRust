//! Serves a program as if it were the newest release on GitHub, for trying out
//! the update from inside the app. Stop it with Ctrl+C. What is served is a copy
//! of the file whose version resource says `<version>`; the file itself stays as
//! it is, and what the program shows as its version does not change.
//!
//! `cargo run -p earrust-update --example mock_release -- <file> <version> [fault]`

#[path = "../tests/support/mod.rs"]
mod support;

use std::error::Error;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use earrust_update::Version;
use support::folder::TempFolder;
use support::program::stamped;
use support::{Fault, Published, ReleaseServer};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (file, version, fault) = match args.as_slice() {
        [file, version] => (file, version, Some(Fault::None)),
        [file, version, fault] => (file, version, Fault::parse(fault)),
        _ => return Err(usage().into()),
    };
    let fault = fault.ok_or_else(usage)?;
    let version = Version::parse(version)?;
    let program = std::fs::read(file)?;
    // Removed before serving, which only ends with the process.
    let program = {
        let scratch = TempFolder::new("mock-release")?;
        stamped(&program, &version, &scratch.path().join("program.exe"))?
    };
    let published = Published {
        version: version.clone(),
        program: Arc::new(program),
    };
    println!(
        "{file} ({} bytes) as version {version}",
        published.program.len()
    );
    let server = ReleaseServer::start(Some(published), fault)?;
    println!("{}", server.url());

    let mut shown = 0;
    loop {
        thread::sleep(Duration::from_millis(200));
        let requests = server.requests();
        for request in &requests[shown..] {
            println!("GET {request}");
        }
        shown = requests.len();
    }
}

fn usage() -> String {
    let faults = Fault::ALL.map(|(name, _)| name).join(", ");
    format!("usage: mock_release <file> <version> [fault], where fault is one of: {faults}")
}
