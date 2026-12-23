//! What the user can configure, and the file it is kept in.
//!
//! The file is a list of `key = value` lines. Reading never fails: unknown
//! keys and unusable values are skipped, a missing or broken file simply
//! means defaults.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::strings::Strings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    /// Whatever Windows is displayed in.
    #[default]
    System,
    English,
    Turkish,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::System, Self::English, Self::Turkish];

    /// The tag used in the settings file.
    fn tag(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::English => "en",
            Self::Turkish => "tr",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.tag().eq_ignore_ascii_case(tag))
    }

    /// The text table to use; `system` is the Windows display language id.
    pub fn strings(self, system: u16) -> &'static Strings {
        match self {
            Self::System => Strings::for_langid(system),
            Self::English => Strings::english(),
            Self::Turkish => Strings::turkish(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Deliberately independent of the Windows "Animation effects" setting.
    pub animations: bool,
    pub language: Language,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            animations: true,
            language: Language::System,
        }
    }
}

impl Settings {
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "animations" => {
                    settings.animations = parse_switch(value).unwrap_or(settings.animations);
                }
                "language" => {
                    settings.language = Language::from_tag(value).unwrap_or(settings.language);
                }
                _ => {}
            }
        }
        settings
    }

    fn to_text(self) -> String {
        format!(
            "# EarRust settings\nanimations = {}\nlanguage = {}\n",
            if self.animations { "on" } else { "off" },
            self.language.tag()
        )
    }
}

fn parse_switch(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Some(true),
        "off" | "false" | "no" | "0" => Some(false),
        _ => None,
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

    pub fn load(&self) -> Settings {
        let bytes = fs::read(&self.path).unwrap_or_default();
        Settings::parse(&String::from_utf8_lossy(&bytes))
    }

    /// Writes a complete new file and swaps it in, so that a crash leaves
    /// either the old or the new settings but never half of them.
    pub fn save(&self, settings: Settings) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut temporary = self.path.clone().into_os_string();
        temporary.push(".tmp");
        let result = File::create(&temporary)
            .and_then(|mut file| {
                file.write_all(settings.to_text().as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&temporary, &self.path));
        if result.is_err() {
            // Best effort; the original error is what matters.
            let _ = fs::remove_file(&temporary);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, removed afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("earrust-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).expect("temp folder");
            Self(folder)
        }

        fn file(&self) -> SettingsFile {
            // The missing sub-folder has to be created on save.
            SettingsFile::at(self.0.join("nested").join("settings.ini"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_combination_survives_a_round_trip() {
        let folder = Folder::new("round-trip");
        let file = folder.file();
        for animations in [true, false] {
            for language in Language::ALL {
                let settings = Settings {
                    animations,
                    language,
                };
                file.save(settings).expect("writable");
                assert_eq!(file.load(), settings);
            }
        }
        let leftovers = fs::read_dir(folder.0.join("nested")).expect("folder");
        assert_eq!(leftovers.count(), 1, "the temporary file must be gone");
    }

    #[test]
    fn a_missing_file_means_defaults() {
        let file = SettingsFile::at(r"C:\no\such\folder\settings.ini");
        assert_eq!(file.load(), Settings::default());
        assert!(Settings::default().animations);
    }

    #[test]
    fn garbage_means_defaults() {
        let folder = Folder::new("garbage");
        let file = SettingsFile::at(folder.0.join("settings.ini"));
        for bytes in [
            &b""[..],
            b"\xff\xfe\x00\x01\x02",
            b"{\"animations\": false",
            b"====\n=\n",
        ] {
            fs::write(&file.path, bytes).expect("writable");
            assert_eq!(file.load(), Settings::default(), "{bytes:?}");
        }
    }

    #[test]
    fn good_lines_count_even_next_to_bad_ones() {
        let settings = Settings::parse(
            "\u{feff}# comment\r\nfuture = 12\r\n language=TR \r\nanimations = maybe\r\nnonsense",
        );
        assert_eq!(settings.language, Language::Turkish);
        assert!(settings.animations);
        assert!(!Settings::parse("animations=0").animations);
    }

    #[test]
    fn a_failed_save_reports_the_error() {
        let folder = Folder::new("blocked");
        let blocker = folder.0.join("blocker");
        fs::write(&blocker, "a file, not a folder").expect("writable");
        let file = SettingsFile::at(blocker.join("settings.ini"));
        assert!(file.save(Settings::default()).is_err());
    }

    #[test]
    fn a_picked_language_wins_over_windows() {
        const GERMAN: u16 = 0x0407;
        const TURKISH: u16 = 0x041f;
        assert_eq!(Language::System.strings(TURKISH), Strings::turkish());
        assert_eq!(Language::System.strings(GERMAN), Strings::english());
        assert_eq!(Language::English.strings(TURKISH), Strings::english());
        assert_eq!(Language::Turkish.strings(GERMAN), Strings::turkish());
    }
}
