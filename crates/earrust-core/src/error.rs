/// Error type of the core crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Windows audio API error: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("audio engine thread has stopped")]
    EngineStopped,
    #[error("audio device not found: {0}")]
    DeviceNotFound(String),
    #[error("app not found on device: {0}")]
    AppNotFound(String),
    #[error("per-app audio routing is not available on this Windows build")]
    RoutingUnavailable,
    #[error("system sounds are not tied to a process and cannot be routed")]
    NotRoutable,
    #[error("per-app volume and mute are not available on input devices")]
    InputAppControl,
}

pub type Result<T> = std::result::Result<T, Error>;
