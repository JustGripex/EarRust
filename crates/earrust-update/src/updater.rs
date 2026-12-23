//! Checking and downloading, from the first request to a verified file.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use semver::Version;

use crate::endpoint::{Endpoint, Purpose};
use crate::fetch::Deadline;
use crate::install::{Staged, Workspace};
use crate::release::{self, Release};
use crate::transport::Transport;
use crate::winhttp::{Proxy, WinHttp};
use crate::{Cancel, Error, Result, fetch};

const MAX_JSON: u64 = 4 * 1024 * 1024;
/// For everything a check does. Each single step has its own limit as well, by
/// which this one can be exceeded.
const CHECK_PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Config {
    pub endpoint: Endpoint,
    /// The version that is running.
    pub current: Version,
    /// Whether to offer pre-releases as well.
    pub prereleases: bool,
    /// The installed program, usually `std::env::current_exe()`.
    pub exe: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    UpToDate,
    Available(Release),
}

/// How much of a download has arrived, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub received: u64,
    pub total: u64,
}

/// Finds and downloads new versions. All calls block; use a thread.
pub struct Updater {
    config: Config,
    transport: Box<dyn Transport>,
}

impl Updater {
    pub fn new(config: Config) -> Self {
        let proxy = if config.endpoint.is_local() {
            Proxy::None
        } else {
            Proxy::System
        };
        Self::with_transport(config, Box::new(WinHttp::new(proxy)))
    }

    pub fn with_transport(config: Config, transport: Box<dyn Transport>) -> Self {
        Self { config, transport }
    }

    /// Looks for a newer version. Downloads nothing, and gives up when the
    /// server takes more than a minute in all.
    pub fn check(&self) -> Result<Check> {
        self.check_before(Deadline::after(CHECK_PATIENCE))
    }

    fn check_before(&self, deadline: Deadline) -> Result<Check> {
        let Config {
            endpoint,
            current,
            prereleases,
            ..
        } = &self.config;
        let url = endpoint.releases_url(*prereleases)?;
        let response = fetch::get(&*self.transport, endpoint, Purpose::Api, url, deadline)?;
        if response.status == 404 {
            // Nothing has been published yet.
            return Ok(Check::UpToDate);
        }
        let response = fetch::expect_ok(response, Purpose::Api, SystemTime::now())?;
        let json = fetch::read_all(response, MAX_JSON, deadline)?;
        let release = if *prereleases {
            release::from_list(&json, endpoint, current)?
        } else {
            release::from_latest(&json, endpoint, current)?
        };
        Ok(release.map_or(Check::UpToDate, Check::Available))
    }

    /// Downloads a release next to the program and verifies its digest and its
    /// version. The program itself stays as it is until [`Staged::install`].
    /// After an error, or when cancelled, nothing is left behind.
    pub fn download(
        &self,
        release: &Release,
        cancel: &Cancel,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Staged> {
        // First, because it is what fails without any use of the network.
        let workspace = Workspace::open(&self.config.exe)?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let response = fetch::get(
            &*self.transport,
            &self.config.endpoint,
            Purpose::Download,
            release.url.clone(),
            Deadline::NEVER,
        )?;
        let response = fetch::expect_ok(response, Purpose::Download, SystemTime::now())?;
        let mut part = workspace.create_part()?;
        fetch::receive(response, release.size(), &mut part, cancel, progress)?;
        workspace.stage(part, release.size(), &release.digest, release.version())
    }
}

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod tests;
