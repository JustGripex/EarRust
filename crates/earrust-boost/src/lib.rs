//! Plays the sound of chosen apps again, louder than Windows allows.

#![cfg(windows)]

mod capture;
mod error;
mod fifo;
mod format;
mod gain;
mod limiter;
mod lineage;
mod mix;
mod output;

pub use error::{Error, Result};

/// The largest gain a source can be played with.
pub const MAX_GAIN: f32 = 4.0;
