//! Windows appearance settings for EarRust.
//!
//! Reads the light/dark mode, accent palette, contrast theme, transparency,
//! animation and text-size settings into a plain [`SystemTheme`] value, and
//! reports live changes through [`ThemeWatcher`]. The [`color`] module holds
//! the pure color math a UI needs to derive its design tokens.
//!
//! No COM object, window or registry handle crosses the public API, so the
//! crate works with any UI toolkit.
//!
//! ```no_run
//! use earrust_theme::{SystemTheme, ThemeWatcher};
//!
//! let initial = SystemTheme::read();
//! // Changes made between `read` and `start_from` are not lost.
//! let watcher = ThemeWatcher::start_from(initial, |theme| {
//!     println!("now {:?}", theme.app_mode);
//! })?;
//! # drop(watcher);
//! # Ok::<(), earrust_theme::Error>(())
//! ```

#![cfg(windows)]

pub mod color;
mod debounce;
mod decode;
mod error;
mod model;
mod read;
mod registry;
mod watcher;
mod window;

pub use color::Rgba;
pub use error::{Error, Result};
pub use model::{AccentPalette, ColorMode, HighContrastColors, SystemTheme};
pub use watcher::ThemeWatcher;
