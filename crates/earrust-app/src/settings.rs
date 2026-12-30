//! What the user can configure, and the file it is kept in.
//!
//! What the file looks like is up to [`contents`]. A missing file means
//! defaults. One that is there but cannot be read is something else: see
//! [`store`].

pub mod contents;
pub mod store;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::hotkey::Hotkey;
use crate::strings::{LANGUAGES, Strings, Translation};
use contents::Contents;

/// In bytes. Far more than there is to say; a larger file is something else.
const MAX_SIZE: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    /// Whatever Windows is displayed in.
    #[default]
    System,
    Fixed(&'static Translation),
}

impl Language {
    /// In the order in which they are offered.
    pub fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::System).chain(LANGUAGES.iter().map(Self::Fixed))
    }

    /// The tag used in the settings file.
    pub fn tag(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Fixed(language) => language.tag,
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::all().find(|language| language.tag().eq_ignore_ascii_case(tag))
    }

    /// What it is called in the list: every language by its own name, so that
    /// people find theirs whatever the rest is written in.
    pub fn name(self, strings: &Strings) -> &'static str {
        match self {
            Self::System => strings.language_system,
            Self::Fixed(language) => language.name,
        }
    }

    /// The language to use; `system` is the Windows display language id.
    pub fn resolve(self, system: u16) -> &'static Translation {
        match self {
            Self::System => Translation::for_langid(system),
            Self::Fixed(language) => language,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Deliberately independent of the Windows "Animation effects" setting.
    pub animations: bool,
    /// Listen to the output for the bars, instead of just knowing how loud it is.
    pub spectrum: bool,
    /// Let the user hear the new volume of the output.
    pub volume_sound: bool,
    /// Let playback devices and the apps on them go above 100 %.
    pub boost: bool,
    /// Global shortcut that toggles the flyout over the active window.
    pub shortcut: Option<Hotkey>,
    pub language: Language,
    /// Look for a new version once a day.
    pub check_updates: bool,
}

/// Something the user has picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Animations(bool),
    Spectrum(bool),
    VolumeSound(bool),
    Boost(bool),
    Shortcut(Option<Hotkey>),
    Language(Language),
    CheckUpdates(bool),
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            animations: true,
            spectrum: true,
            volume_sound: true,
            // Louder than Windows allows is for the user to ask for.
            boost: false,
            shortcut: None,
            language: Language::System,
            check_updates: true,
        }
    }
}

impl Settings {
    pub fn with(mut self, change: Change) -> Self {
        match change {
            Change::Animations(on) => self.animations = on,
            Change::Spectrum(on) => self.spectrum = on,
            Change::VolumeSound(on) => self.volume_sound = on,
            Change::Boost(on) => self.boost = on,
            Change::Shortcut(shortcut) => self.shortcut = shortcut,
            Change::Language(language) => self.language = language,
            Change::CheckUpdates(on) => self.check_updates = on,
        }
        self
    }
}

/// The file the settings live in.
#[derive(Clone, Debug)]
pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The regular place, `%APPDATA%\EarRust\settings.ini`.
    pub fn in_app_data() -> Option<Self> {
        let app_data = std::env::var_os("APPDATA").filter(|path| !path.is_empty())?;
        Some(Self::at(
            Path::new(&app_data).join("EarRust").join("settings.ini"),
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Empty if there is no file. Any other error means that there may well be
    /// settings, only that nobody knows them.
    pub fn read(&self) -> io::Result<Contents> {
        match read_file(&self.path, MAX_SIZE) {
            Ok(bytes) => Ok(Contents::new(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Contents::default()),
            Err(error) => Err(error),
        }
    }

    pub fn write(&self, contents: &Contents) -> io::Result<()> {
        let bytes = contents.bytes();
        // Nobody could read it any more.
        if bytes.len() as u64 > MAX_SIZE {
            return Err(too_large());
        }
        replace_file(&self.path, bytes)
    }
}

/// The whole file, or an error if it is larger than `limit` bytes.
pub fn read_file(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the file is too large")
}

/// Writes a complete new file and swaps it in, so that a crash leaves either
/// the old or the new contents but never half of them.
pub fn replace_file(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let result = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        // Best effort; the original error is what matters.
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
pub mod testing {
    use std::os::windows::fs::OpenOptionsExt;

    use super::*;

    /// A folder of its own for each test, removed afterwards.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("earrust-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).expect("temp folder");
            Self(folder)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }

        pub fn file(&self) -> SettingsFile {
            // The missing sub-folder has to be created on save.
            SettingsFile::at(self.0.join("nested").join("settings.ini"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn language(tag: &str) -> Language {
        Language::from_tag(tag).expect("listed")
    }

    /// Nobody else can open the file while the result is around.
    pub fn hold(path: &Path) -> File {
        File::options()
            .read(true)
            .share_mode(0)
            .open(path)
            .expect("an existing file")
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Folder, language};
    use super::*;

    fn load(file: &SettingsFile) -> io::Result<Settings> {
        Ok(file.read()?.settings())
    }

    fn save(file: &SettingsFile, settings: Settings) -> io::Result<()> {
        file.write(&file.read().unwrap_or_default().with(settings))
    }

    #[test]
    fn every_combination_survives_a_round_trip() {
        let folder = Folder::new("round-trip");
        let file = folder.file();
        let shortcuts = [None, Hotkey::parse("Ctrl+Alt+V"), Hotkey::parse("F9")];
        for language in Language::all() {
            for shortcut in shortcuts {
                for bits in 0..32 {
                    let settings = Settings {
                        animations: bits & 1 != 0,
                        spectrum: bits & 2 != 0,
                        volume_sound: bits & 4 != 0,
                        boost: bits & 16 != 0,
                        shortcut,
                        language,
                        check_updates: bits & 8 != 0,
                    };
                    save(&file, settings).expect("writable");
                    assert_eq!(load(&file).expect("readable"), settings);
                }
            }
        }
        let leftovers = fs::read_dir(folder.path().join("nested")).expect("folder");
        assert_eq!(leftovers.count(), 1, "the temporary file must be gone");
    }

    #[test]
    fn a_missing_file_means_defaults() {
        let file = SettingsFile::at(r"C:\no\such\folder\settings.ini");
        assert_eq!(load(&file).expect("no error"), Settings::default());
        assert!(Settings::default().animations);
        assert!(Settings::default().spectrum && Settings::default().volume_sound);
        assert!(!Settings::default().boost, "nobody has asked for it");
    }

    #[test]
    fn garbage_means_defaults() {
        let folder = Folder::new("garbage");
        let file = SettingsFile::at(folder.path().join("settings.ini"));
        for bytes in [
            &b""[..],
            b"\xff\xfe\x00\x01\x02",
            b"{\"animations\": false",
            b"====\n=\n",
        ] {
            fs::write(&file.path, bytes).expect("writable");
            let settings = load(&file).expect("readable");
            assert_eq!(settings, Settings::default(), "{bytes:?}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_a_missing_one() {
        let folder = Folder::new("unreadable");
        let file = folder.file();
        save(&file, Settings::default()).expect("writable");
        let held = testing::hold(file.path());
        assert!(load(&file).is_err());
        drop(held);
        assert!(load(&file).is_ok());
    }

    #[test]
    fn a_file_that_is_too_large_is_unreadable_and_never_written() {
        let folder = Folder::new("large");
        let file = SettingsFile::at(folder.path().join("settings.ini"));
        let mut bytes = b"language = tr\n#".to_vec();
        bytes.resize(MAX_SIZE as usize, b'x');
        fs::write(&file.path, &bytes).expect("writable");
        assert_eq!(load(&file).expect("readable").language, language("tr"));
        // There is no room left for another line.
        let settings = Settings {
            animations: false,
            ..load(&file).expect("readable")
        };
        assert!(save(&file, settings).is_err());
        assert_eq!(fs::read(&file.path).expect("readable"), bytes);

        bytes.push(b'x');
        fs::write(&file.path, bytes).expect("writable");
        assert!(load(&file).is_err());
    }

    #[test]
    fn a_failed_save_reports_the_error() {
        let folder = Folder::new("blocked");
        let blocker = folder.path().join("blocker");
        fs::write(&blocker, "a file, not a folder").expect("writable");
        let file = SettingsFile::at(blocker.join("settings.ini"));
        assert!(save(&file, Settings::default()).is_err());
    }

    #[test]
    fn a_picked_language_wins_over_windows() {
        const UNKNOWN: u16 = 0;
        const TURKISH: u16 = 0x041f;
        const TAIWANESE: u16 = 0x0404;
        for (picked, system, tag) in [
            (Language::System, TURKISH, "tr"),
            (Language::System, TAIWANESE, "zh-TW"),
            (Language::System, UNKNOWN, "en"),
            (language("en"), TURKISH, "en"),
            (language("tr"), UNKNOWN, "tr"),
        ] {
            assert_eq!(picked.resolve(system).tag, tag, "{picked:?}");
        }
    }

    #[test]
    fn every_tag_leads_back_to_its_language() {
        for language in Language::all() {
            let tag = language.tag();
            assert_eq!(Language::from_tag(tag), Some(language));
            assert_eq!(Language::from_tag(&tag.to_uppercase()), Some(language));
        }
        assert_eq!(Language::all().count(), LANGUAGES.len() + 1);
        // Exactly as written, unlike on the command line.
        for tag in ["", "xx", "en-US", "tr_TR"] {
            assert_eq!(Language::from_tag(tag), None, "{tag}");
        }
    }

    #[test]
    fn values_from_the_first_version_mean_the_same() {
        assert_eq!(Language::from_tag("system"), Some(Language::System));
        for (tag, strings) in [("en", Strings::english()), ("tr", Strings::turkish())] {
            assert!(
                std::ptr::eq(language(tag).resolve(0).strings, strings),
                "{tag}"
            );
        }
    }
}
