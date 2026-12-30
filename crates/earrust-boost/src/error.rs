/// Error type of the boost crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Windows audio API error: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("audio device not found or not connected")]
    DeviceNotFound,
    #[error("audio device is not an output; sound can only be played on outputs")]
    NotAnOutput,
    #[error(
        "audio device does not mix in 32-bit float, or does not name a speaker for each channel"
    )]
    UnsupportedFormat,
}

pub type Result<T> = std::result::Result<T, Error>;
