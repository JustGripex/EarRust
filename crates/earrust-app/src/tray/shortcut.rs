//! Which global shortcut Windows has registered for the tray window, and which
//! one it has refused and may accept later.

use std::cell::Cell;

use super::HotkeyStatus;
use crate::hotkey::Hotkey;

/// What Windows does with shortcuts. The tests have one without Windows.
pub trait Registrar {
    /// Whether Windows accepted it. There is never more than one at a time.
    fn register(&self, shortcut: Hotkey) -> bool;
    fn unregister(&self);
}

/// The one shortcut there can be.
#[derive(Default)]
pub struct Slot {
    registered: Cell<Option<Hotkey>>,
    refused: Cell<Option<Hotkey>>,
}

impl Slot {
    /// Replaces whatever was registered before.
    pub fn set(&self, wanted: Option<Hotkey>, windows: &impl Registrar) -> HotkeyStatus {
        if wanted.is_some() && self.registered.get() == wanted {
            return HotkeyStatus::Active;
        }
        if self.registered.take().is_some() {
            windows.unregister();
        }
        self.refused.set(None);
        if let Some(shortcut) = wanted {
            let slot = if windows.register(shortcut) {
                &self.registered
            } else {
                &self.refused
            };
            slot.set(Some(shortcut));
        }
        self.status()
    }

    /// Asks again for a shortcut that Windows has refused, and only for that.
    ///
    /// Whoever held it may have ended since. After an update that is certain:
    /// the new version asks while the old one still has the shortcut. Nobody
    /// is told when one becomes free, so this is for moments that come anyway.
    pub fn retry(&self, windows: &impl Registrar) -> HotkeyStatus {
        match self.refused.get() {
            Some(shortcut) => self.set(Some(shortcut), windows),
            None => self.status(),
        }
    }

    fn status(&self) -> HotkeyStatus {
        if self.registered.get().is_some() {
            HotkeyStatus::Active
        } else if self.refused.get().is_some() {
            HotkeyStatus::Unavailable
        } else {
            HotkeyStatus::Inactive
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows with another program that may hold a shortcut.
    #[derive(Default)]
    struct Windows {
        others: Cell<Option<Hotkey>>,
        ours: Cell<Option<Hotkey>>,
        requests: Cell<usize>,
    }

    impl Registrar for Windows {
        fn register(&self, shortcut: Hotkey) -> bool {
            self.requests.set(self.requests.get() + 1);
            assert_eq!(self.ours.get(), None, "the old one has to go first");
            let is_free = self.others.get() != Some(shortcut);
            self.ours.set(is_free.then_some(shortcut));
            is_free
        }

        fn unregister(&self) {
            assert!(self.ours.take().is_some(), "there was nothing registered");
        }
    }

    fn shortcut(text: &str) -> Option<Hotkey> {
        Some(Hotkey::parse(text).expect("valid"))
    }

    #[test]
    fn the_shortcut_works_again_once_the_old_version_has_ended() {
        let (slot, windows) = (Slot::default(), Windows::default());
        let ours = shortcut("Ctrl+Alt+V");
        windows.others.set(ours);
        assert_eq!(slot.set(ours, &windows), HotkeyStatus::Unavailable);
        assert_eq!(slot.retry(&windows), HotkeyStatus::Unavailable);
        windows.others.set(None);
        assert_eq!(slot.retry(&windows), HotkeyStatus::Active);
        assert_eq!(windows.ours.get(), ours);
    }

    #[test]
    fn only_a_refused_shortcut_is_asked_for_again() {
        let (slot, windows) = (Slot::default(), Windows::default());
        assert_eq!(slot.retry(&windows), HotkeyStatus::Inactive);
        assert_eq!(windows.requests.get(), 0, "none is set");

        assert_eq!(slot.set(shortcut("F9"), &windows), HotkeyStatus::Active);
        assert_eq!(slot.retry(&windows), HotkeyStatus::Active);
        assert_eq!(slot.set(shortcut("F9"), &windows), HotkeyStatus::Active);
        assert_eq!(windows.requests.get(), 1, "it is registered already");
    }

    /// As when the user records a new one or removes it.
    #[test]
    fn a_shortcut_that_was_taken_away_does_not_come_back() {
        let (slot, windows) = (Slot::default(), Windows::default());
        windows.others.set(shortcut("F9"));
        slot.set(shortcut("F9"), &windows);
        assert_eq!(slot.set(None, &windows), HotkeyStatus::Inactive);
        windows.others.set(None);
        assert_eq!(slot.retry(&windows), HotkeyStatus::Inactive);
        assert_eq!(windows.ours.get(), None);
    }

    #[test]
    fn a_new_shortcut_replaces_the_old_one() {
        let (slot, windows) = (Slot::default(), Windows::default());
        slot.set(shortcut("F9"), &windows);
        windows.others.set(shortcut("F10"));
        let status = slot.set(shortcut("F10"), &windows);
        assert_eq!(status, HotkeyStatus::Unavailable);
        assert_eq!(windows.ours.get(), None, "the old one is gone all the same");
        slot.set(shortcut("F8"), &windows);
        assert_eq!(windows.ours.get(), shortcut("F8"));
    }
}
