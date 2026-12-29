//! The text of a settings file, as a list of `key = value` lines.
//!
//! Saving changes only the values that are different. Everything else stays as
//! it is, to the byte: comments, their order, and whatever another version
//! keeps in the file that this one does not know.

use super::{Language, Settings};
use crate::hotkey::Hotkey;

const ANIMATIONS: &str = "animations";
const SPECTRUM: &str = "spectrum";
const VOLUME_SOUND: &str = "volume_sound";
const BOOST: &str = "boost";
const SHORTCUT: &str = "shortcut";
const NONE: &str = "none";
const LANGUAGE: &str = "language";
const CHECK_UPDATES: &str = "check_updates";

const HEADING: &[u8] = b"# EarRust settings\n";

/// Not necessarily valid text. Empty if there is no file.
#[derive(Clone, Debug, Default)]
pub struct Contents(Vec<u8>);

impl Contents {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Skips unknown keys and unusable values. Of repeated keys the last one
    /// counts.
    pub fn settings(&self) -> Settings {
        let mut settings = Settings::default();
        for line in lines(&self.0) {
            let text = String::from_utf8_lossy(line);
            let Some((key, value)) = key_and_value(&text) else {
                continue;
            };
            match key {
                ANIMATIONS => {
                    settings.animations = parse_switch(value).unwrap_or(settings.animations);
                }
                SPECTRUM => {
                    settings.spectrum = parse_switch(value).unwrap_or(settings.spectrum);
                }
                VOLUME_SOUND => {
                    settings.volume_sound = parse_switch(value).unwrap_or(settings.volume_sound);
                }
                BOOST => {
                    settings.boost = parse_switch(value).unwrap_or(settings.boost);
                }
                SHORTCUT => {
                    if value.eq_ignore_ascii_case(NONE) {
                        settings.shortcut = None;
                    } else if let Some(hotkey) = Hotkey::parse(value) {
                        settings.shortcut = Some(hotkey);
                    }
                }
                LANGUAGE => {
                    settings.language = Language::from_tag(value).unwrap_or(settings.language);
                }
                CHECK_UPDATES => {
                    settings.check_updates = parse_switch(value).unwrap_or(settings.check_updates);
                }
                _ => {}
            }
        }
        settings
    }

    /// The same contents, but they say `settings`.
    pub fn with(&self, settings: Settings) -> Self {
        let is_new = self.0.trim_ascii().is_empty();
        let mut contents = if is_new {
            Self(HEADING.to_vec())
        } else {
            self.clone()
        };
        let old = self.settings();
        let language = settings.language;
        let shortcut = settings
            .shortcut
            .map_or_else(|| NONE.to_owned(), |hotkey| hotkey.to_string());
        for (key, value, is_different) in [
            (
                ANIMATIONS,
                switch(settings.animations),
                settings.animations != old.animations,
            ),
            (
                SPECTRUM,
                switch(settings.spectrum),
                settings.spectrum != old.spectrum,
            ),
            (
                VOLUME_SOUND,
                switch(settings.volume_sound),
                settings.volume_sound != old.volume_sound,
            ),
            (BOOST, switch(settings.boost), settings.boost != old.boost),
            (
                SHORTCUT,
                shortcut.as_str(),
                settings.shortcut != old.shortcut,
            ),
            (LANGUAGE, language.tag(), language != old.language),
            (
                CHECK_UPDATES,
                switch(settings.check_updates),
                settings.check_updates != old.check_updates,
            ),
        ] {
            if is_new || is_different {
                contents.set(key, value);
            }
        }
        contents
    }

    /// Changes the line that counts when reading, or adds one.
    fn set(&mut self, key: &str, value: &str) {
        let mut start = 0;
        let mut found = None;
        for line in lines(&self.0) {
            if key_and_value(&String::from_utf8_lossy(line)).is_some_and(|(it, _)| it == key) {
                // Up to the value, and up to the end of the line.
                let equals = line.iter().position(|byte| *byte == b'=');
                let length = line.trim_ascii_end().len();
                found = equals.map(|equals| start + equals + 1..start + length);
            }
            start += line.len();
        }
        if let Some(place) = found {
            self.0.splice(place, format!(" {value}").into_bytes());
            return;
        }
        let end = if self.0.windows(2).any(|pair| pair == b"\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if !self.0.ends_with(b"\n") {
            self.0.extend(end.bytes());
        }
        self.0.extend(format!("{key} = {value}{end}").into_bytes());
    }
}

/// With their line breaks.
fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split_inclusive(|byte| *byte == b'\n')
}

fn key_and_value(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.trim_start_matches('\u{feff}').split_once('=')?;
    Some((key.trim(), value.trim()))
}

fn switch(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn parse_switch(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Some(true),
        "off" | "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::language;
    use super::*;

    fn read(text: &str) -> Settings {
        contents(text).settings()
    }

    fn contents(text: &str) -> Contents {
        Contents::new(text.as_bytes().to_vec())
    }

    fn all() -> impl Iterator<Item = Settings> {
        let shortcuts = [None, Hotkey::parse("Ctrl+Alt+V"), Hotkey::parse("F10")];
        Language::all().flat_map(move |language| {
            shortcuts.into_iter().flat_map(move |shortcut| {
                (0..32).map(move |bits| Settings {
                    animations: bits & 1 != 0,
                    spectrum: bits & 2 != 0,
                    volume_sound: bits & 4 != 0,
                    boost: bits & 16 != 0,
                    shortcut,
                    language,
                    check_updates: bits & 8 != 0,
                })
            })
        })
    }

    #[test]
    fn good_lines_count_even_next_to_bad_ones() {
        let settings = read(
            "\u{feff}# comment\r\nfuture = 12\r\n language=TR \r\nanimations = maybe\r\nnonsense",
        );
        assert_eq!(settings.language, language("tr"));
        assert!(settings.animations);
        assert!(!read("\u{feff}animations=0").animations);
    }

    #[test]
    fn a_setting_that_the_file_does_not_know_yet_has_its_default() {
        let settings = read("# EarRust settings\nanimations = off\nlanguage = tr\n");
        assert!(settings.check_updates && settings.volume_sound && settings.spectrum);
        assert!(!settings.animations);
        // The only one that is off unless somebody turns it on.
        assert!(!settings.boost);
    }

    /// What a file from before the boost says about it: nothing, and nothing
    /// may get louder than Windows allows without having been asked to.
    #[test]
    fn boost_is_off_unless_the_file_turns_it_on() {
        let old = "# EarRust settings\nanimations = on\nspectrum = on\nvolume_sound = on\n\
                   shortcut = none\nlanguage = system\ncheck_updates = on\n";
        assert!(!read(old).boost);
        assert!(!read("boost = maybe\n").boost);
        assert!(!read("boost = off\n").boost);
        assert!(read("boost = on\n").boost);
        // The old file gets the new line and keeps the rest.
        let turned_on = contents(old).with(Settings {
            boost: true,
            ..read(old)
        });
        assert_eq!(
            String::from_utf8_lossy(turned_on.bytes()),
            format!("{old}boost = on\n")
        );
        assert_eq!(contents(old).with(read(old)).bytes(), old.as_bytes());
    }

    #[test]
    fn a_new_file_lists_everything() {
        for nothing in ["", "\r\n "] {
            let new = contents(nothing).with(Settings::default());
            assert_eq!(
                String::from_utf8_lossy(new.bytes()),
                "# EarRust settings\nanimations = on\nspectrum = on\nvolume_sound = on\n\
                 boost = off\nshortcut = none\nlanguage = system\ncheck_updates = on\n"
            );
        }
    }

    /// Whatever the file looks like, it says afterwards what it is told to.
    #[test]
    fn what_was_written_is_what_is_read() {
        for text in [
            "",
            "animations = off",
            "animations = off\nanimations = on\nanimations = maybe\n",
            "language = xx\nanimations\n= on\n",
            "volume_sound = off\nspectrum = maybe\n",
            "boost = on\nboost = maybe\n",
            "\u{feff}check_updates=no\r\nlanguage = tr\r\n",
            "a\0n\0i\0m\0=\0\r\0\n\0",
        ] {
            for settings in all() {
                let written = contents(text).with(settings);
                assert_eq!(written.settings(), settings, "{text:?}");
                assert_eq!(written.with(settings).bytes(), written.bytes());
            }
        }
    }

    #[test]
    fn everything_else_stays_as_it_is() {
        let text =
            b"\xef\xbb\xbf; mine\r\nfuture = 12\r\n\r\n  Animations = x\r\n\tanimations=ON  \r\n\
            # off for now\r\n\xff\xfe raw\r\nlanguage = xx\r\nlast";
        let contents = Contents::new(text.to_vec());
        assert_eq!(contents.with(contents.settings()).bytes(), text);

        let changed = contents.with(Settings {
            animations: false,
            spectrum: false,
            volume_sound: false,
            boost: true,
            shortcut: Hotkey::parse("Ctrl+Alt+V"),
            language: Language::System,
            check_updates: false,
        });
        let expected =
            b"\xef\xbb\xbf; mine\r\nfuture = 12\r\n\r\n  Animations = x\r\n\tanimations= off  \r\n\
            # off for now\r\n\xff\xfe raw\r\nlanguage = xx\r\nlast\r\nspectrum = off\r\nvolume_sound = off\r\n\
            boost = on\r\nshortcut = Ctrl+Alt+V\r\ncheck_updates = off\r\n";
        assert_eq!(
            String::from_utf8_lossy(changed.bytes()),
            String::from_utf8_lossy(expected)
        );
        assert_eq!(changed.bytes(), expected);
    }

    /// What a version sees that is older than the language.
    #[test]
    fn a_language_that_is_not_known_is_the_default_and_stays_in_the_file() {
        let text = "# EarRust settings\nanimations = on\nlanguage = xx\ncheck_updates = on\n";
        let before = read(text);
        assert_eq!(before, Settings::default());
        let changed = contents(text).with(Settings {
            animations: false,
            ..before
        });
        let expected = text.replace("animations = on", "animations = off");
        assert_eq!(String::from_utf8_lossy(changed.bytes()), expected);
    }

    #[test]
    fn an_unrecognized_shortcut_is_none_and_stays_in_the_file() {
        let text = "# EarRust settings\nanimations = on\nshortcut = ???\ncheck_updates = on\n";
        let before = read(text);
        assert_eq!(before.shortcut, None);
        let changed = contents(text).with(Settings {
            animations: false,
            ..before
        });
        let expected = text.replace("animations = on", "animations = off");
        assert_eq!(String::from_utf8_lossy(changed.bytes()), expected);
    }

    #[test]
    fn of_repeated_keys_the_last_one_counts_and_is_changed() {
        let text = "language = en\nlanguage = tr\n";
        assert_eq!(read(text).language, language("tr"));
        let changed = contents(text).with(Settings {
            language: Language::System,
            ..Settings::default()
        });
        assert_eq!(changed.bytes(), b"language = en\nlanguage = system\n");
    }
}
