//! "Start with Windows", behind a trait so that nothing but the real app ever
//! touches the real setting.

use anyhow::Result;

pub trait Autostart {
    fn is_enabled(&self) -> bool;
    fn set_enabled(&mut self, enabled: bool) -> Result<()>;
}

/// Remembers the choice and does nothing else. For demo mode and tests.
#[derive(Default)]
pub struct PretendAutostart(bool);

impl Autostart for PretendAutostart {
    fn is_enabled(&self) -> bool {
        self.0
    }

    fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        self.0 = enabled;
        Ok(())
    }
}
