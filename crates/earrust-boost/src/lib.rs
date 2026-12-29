//! Plays the sound of chosen apps again, louder than Windows allows.

#![cfg(windows)]

mod fifo;
mod gain;
mod limiter;
mod mix;

/// The largest gain a source can be played with.
pub const MAX_GAIN: f32 = 4.0;
