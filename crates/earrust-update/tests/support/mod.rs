//! What the end-to-end test and the examples share.

// Every user of this module needs only a part of it.
#![allow(dead_code)]

pub mod folder;
mod http;
pub mod program;
mod server;
mod sha256;

pub use server::{Fault, Published, ReleaseServer};
