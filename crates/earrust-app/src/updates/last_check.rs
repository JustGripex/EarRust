//! Remembers across restarts when a server was last asked for updates.
//!
//! In a file of its own, because this is written unattended: the settings are
//! only ever written when the user changes one.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::settings::{read_file, replace_file};

/// In bytes; any number there can be is shorter.
const MAX_SIZE: u64 = 64;

/// The file, which contains nothing but the seconds since 1970.
#[derive(Clone, Debug)]
pub struct LastCheck(PathBuf);

impl LastCheck {
    /// Named after the settings file, so that several of them do not meet.
    pub fn next_to(settings: &Path) -> Self {
        let mut path = settings.as_os_str().to_owned();
        path.push(".last-check");
        Self(path.into())
    }

    /// `None` if there was none, or none that makes sense. The worst that can
    /// follow from that is one check too many.
    pub fn read(&self) -> Option<SystemTime> {
        let text = String::from_utf8(read_file(&self.0, MAX_SIZE).ok()?).ok()?;
        let seconds = text.trim().parse().ok()?;
        UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
    }

    /// Waits for the disk; not for the UI thread.
    pub fn write(&self, time: SystemTime) -> io::Result<()> {
        let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        replace_file(&self.0, format!("{}\n", since.as_secs()).as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::settings::testing::Folder;

    #[test]
    fn a_time_survives_in_whole_seconds() {
        let folder = Folder::new("last-check");
        let file = LastCheck::next_to(folder.file().path());
        assert_eq!(file.read(), None);
        let time = UNIX_EPOCH + Duration::from_millis(1_798_000_000_900);
        file.write(time).expect("writable");
        let expected = UNIX_EPOCH + Duration::from_secs(1_798_000_000);
        assert_eq!(file.read(), Some(expected));
        file.write(UNIX_EPOCH - Duration::from_secs(9))
            .expect("writable");
        assert_eq!(file.read(), Some(UNIX_EPOCH));
        assert!(!folder.file().path().exists(), "not the settings");
    }

    #[test]
    fn nonsense_is_no_time() {
        let folder = Folder::new("last-check-nonsense");
        let file = LastCheck::next_to(&folder.path().join("settings.ini"));
        for text in ["", "yesterday", "-1", "18446744073709551615", "1\n2"] {
            fs::write(&file.0, text).expect("writable");
            assert_eq!(file.read(), None, "{text}");
        }
        // A number, but in far too much text.
        fs::write(&file.0, format!("1{}", " ".repeat(64))).expect("writable");
        assert_eq!(file.read(), None);
    }
}
