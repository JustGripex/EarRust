/// Error type of the theme crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A Windows API needed by the watcher failed.
    #[error("Windows API error: {0}")]
    Windows(#[from] windows::core::Error),
    /// The watcher thread could not be spawned.
    #[error("could not start the theme watcher thread: {0}")]
    Thread(#[from] std::io::Error),
    /// The watcher thread ended before it was ready.
    #[error("the theme watcher thread stopped unexpectedly")]
    WatcherStopped,
}

/// Result alias of the theme crate.
pub type Result<T> = std::result::Result<T, Error>;
