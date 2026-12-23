use std::io;
use std::path::PathBuf;
use std::time::Duration;

/// Why an update did not happen.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(String),
    #[error("the server asks to wait {} seconds", retry_after.as_secs())]
    RateLimited { retry_after: Duration },
    #[error("unexpected answer from the server: {0}")]
    BadResponse(String),
    #[error("refused to connect to {0}")]
    UntrustedUrl(String),
    #[error("the download is larger than allowed")]
    TooLarge,
    #[error("the release has no SHA-256 digest to verify the download with")]
    NoDigest,
    #[error("the downloaded file does not match its published digest")]
    DigestMismatch,
    /// The digest is right, but the file is not the version it is offered as.
    #[error("the downloaded program is not the announced version")]
    WrongVersion,
    /// Another copy of the program was faster.
    #[error("this version or a newer one is already installed")]
    Superseded,
    #[error("cancelled")]
    Cancelled,
    #[error("the program folder is not writable")]
    NotWritable,
    #[error("another update is already in progress")]
    Busy,
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    /// Has a `raw_os_error` when Windows refused to start the new version, for
    /// example because of a virus scanner, and none when it started but ended
    /// too early or never reported in.
    #[error("the new version did not start ({0}); the old one was put back")]
    StartFailed(#[source] io::Error),
    #[error("the old version could not be put back; it is at {}", backup.display())]
    RollbackFailed { backup: PathBuf },
}

pub type Result<T> = std::result::Result<T, Error>;
