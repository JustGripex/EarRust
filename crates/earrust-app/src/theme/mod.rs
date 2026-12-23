//! Appearance: system settings in ([`ThemeInput`]), design tokens out ([`Theme`]).

pub mod color;
pub mod input;
mod source;
mod system;
mod tokens;

pub use input::Mode;
pub use source::{ThemeOverrides, ThemeSource};
pub use tokens::Theme;
