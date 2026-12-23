/// Error type of the spectrum crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Windows audio API error: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("audio device not found or not connected")]
    DeviceNotFound,
    #[error("audio device is not an output; only outputs can be visualized")]
    NotAnOutput,
    #[error("audio device uses an unsupported sample format")]
    UnsupportedFormat,
}

pub type Result<T> = std::result::Result<T, Error>;
