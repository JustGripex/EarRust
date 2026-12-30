//! All user-visible text. One table per language, picked from the Windows
//! display language; English is the fallback.
//!
//! To add a language, write its table as `strings/<module>.rs`, a copy of
//! `strings/en.rs` with translated texts, and add its line to the list in
//! `translations!` below. That is all: the settings, the picker,
//! `--lang` and the tests go by that list. rustfmt does not find the tables on
//! its own, so give it the path of a new one. The tag also belongs into the
//! section "Settings" of `docs/RELEASING.md`.

use std::fmt;

/// Declares the tables and [`LANGUAGES`], in the order of the picker. Of each
/// language: its module, its tag, its name in the language itself, the Windows
/// language ids it stands for and, only if it needs one, its font.
///
/// - The **tag** goes into the settings file, so it never changes. It has a
///   region only where that tells two tables apart or says which one this is.
/// - An **id** is either a primary language (up to 0x3ff), with all its regions,
///   or a full id, which wins over the primary language of another table.
/// - The **font** is for the characters that Segoe UI does not have. Without it
///   Windows picks one for each character, going by its own language and not by
///   ours: Chinese then comes in several fonts within a word, or in Japanese
///   shapes. It has to be a font that every Windows 11 has.
macro_rules! translations {
    (@font) => { None };
    (@font $font:literal) => { Some($font) };
    ($($module:ident: $tag:literal, $name:literal, $langids:expr $(, $font:literal)?;)+) => {
        $(mod $module;)+

        pub static LANGUAGES: &[Translation] = &[
            $(Translation {
                tag: $tag,
                name: $name,
                langids: &$langids,
                font: translations!(@font $($font)?),
                strings: &$module::STRINGS,
            },)+
        ];
    };
}

// English is the fallback and comes first. The others are sorted by their
// names: Latin script, Cyrillic, then Japanese, Korean and Chinese.
translations! {
    en: "en", "English", [0x09];
    de: "de", "Deutsch", [0x07];
    es: "es", "Español", [0x0a];
    fr: "fr", "Français", [0x0c];
    it: "it", "Italiano", [0x10];
    pl: "pl", "Polski", [0x15];
    pt_br: "pt-BR", "Português (Brasil)", [0x16];
    tr: "tr", "Türkçe", [0x1f];
    ru: "ru", "Русский", [0x19];
    uk: "uk", "Українська", [0x22];
    ja: "ja", "日本語", [0x11], "Yu Gothic UI";
    ko: "ko", "한국어", [0x12], "Malgun Gothic";
    // All Chinese that is not one of the regions below.
    zh_cn: "zh-CN", "简体中文", [0x04], "Microsoft YaHei UI";
    // Taiwan, Hong Kong, Macao and "Chinese (Traditional)" as such.
    zh_tw: "zh-TW", "繁體中文", [0x0404, 0x0c04, 0x1404, 0x7c04], "Microsoft JhengHei UI";
}

/// A language that EarRust speaks.
pub struct Translation {
    /// For the settings file and the command line.
    pub tag: &'static str,
    /// In the language itself.
    pub name: &'static str,
    langids: &'static [u16],
    /// For the characters that Segoe UI does not have.
    pub font: Option<&'static str>,
    pub strings: &'static Strings,
}

impl Translation {
    /// For a Windows language id.
    pub fn for_langid(langid: u16) -> &'static Self {
        by_langid(LANGUAGES, langid)
    }

    /// For a language tag such as `tr` or `en-US`.
    pub fn for_tag(tag: &str) -> Option<&'static Self> {
        by_tag(LANGUAGES, tag)
    }

    /// Korean has spaces, unlike Chinese and Japanese, and a new line belongs
    /// after one of them.
    pub fn breaks_only_between_words(&self) -> bool {
        self.tag == "ko"
    }
}

/// There is one of each, so the tag says it all.
impl PartialEq for Translation {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag
    }
}

impl Eq for Translation {}

impl fmt::Debug for Translation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.tag)
    }
}

/// Defines the struct together with a list of its fields for the tests, so
/// that no field can be left out there.
macro_rules! table {
    (
        $(#[$attribute:meta])*
        pub struct $table:ident {
            $($(#[$doc:meta])* pub $field:ident: &'static str,)+
        }
    ) => {
        $(#[$attribute])*
        pub struct $table {
            $($(#[$doc])* pub $field: &'static str,)+
        }

        #[cfg(test)]
        impl $table {
            /// Names and texts of all fields.
            fn fields(&self) -> Vec<(&'static str, &'static str)> {
                vec![$((stringify!($field), self.$field),)+]
            }
        }
    };
}

table! {
    #[derive(Debug, PartialEq, Eq)]
    pub struct Strings {
        pub apps: &'static str,
        pub output: &'static str,
        pub input: &'static str,
        /// Actions that open the lists of devices.
        pub choose_output: &'static str,
        pub choose_input: &'static str,
        /// Marks the default device for calls.
        pub calls: &'static str,
        pub use_for_calls: &'static str,
        pub used_for_calls: &'static str,
        /// Opens volume and further options of a device in a list.
        pub adjust: &'static str,
        /// Opens the list of outputs for an app. {} is its name.
        pub app_output: &'static str,
        /// The first entry of that list: wherever the default output is.
        pub follow_default: &'static str,
        /// Windows did not send the app where the user wanted it.
        pub route_rejected: &'static str,
        pub system_sounds: &'static str,
        /// {} is the name of the app that records, or several with commas between.
        pub recording: &'static str,
        pub no_input: &'static str,
        pub mute: &'static str,
        pub unmute: &'static str,
        pub volume: &'static str,
        pub open_sound_settings: &'static str,
        pub settings: &'static str,
        pub back: &'static str,
        pub animations: &'static str,
        pub animations_hint: &'static str,
        pub spectrum: &'static str,
        pub spectrum_hint: &'static str,
        pub volume_sound: &'static str,
        pub volume_sound_hint: &'static str,
        /// Lets the volume of playback devices and their apps go above 100 %.
        pub boost: &'static str,
        pub boost_hint: &'static str,
        pub language: &'static str,
        pub language_system: &'static str,
        pub autostart: &'static str,
        pub autostart_hint: &'static str,
        pub shortcut: &'static str,
        pub shortcut_hint: &'static str,
        pub shortcut_none: &'static str,
        pub shortcut_recording: &'static str,
        pub shortcut_recording_hint: &'static str,
        pub shortcut_needs_modifier: &'static str,
        pub shortcut_unusable: &'static str,
        pub shortcut_unavailable: &'static str,
        pub clear_shortcut: &'static str,
        pub sound_settings: &'static str,
        /// Invites to star the project on GitHub, and is what a click does.
        pub star: &'static str,
        pub star_hint: &'static str,
        pub updates: &'static str,
        pub check_now: &'static str,
        pub checking: &'static str,
        /// {} is a version in this and the texts below.
        pub installed_version: &'static str,
        pub up_to_date: &'static str,
        pub update_available: &'static str,
        /// {} is an amount of data.
        pub download_size: &'static str,
        pub download: &'static str,
        /// For a copy that cannot update itself.
        pub get_from_page: &'static str,
        pub open_page: &'static str,
        pub downloading: &'static str,
        pub cancel: &'static str,
        pub update_ready: &'static str,
        pub restart_hint: &'static str,
        pub restart: &'static str,
        pub restarting: &'static str,
        pub update_failed: &'static str,
        pub check_failed: &'static str,
        pub try_again: &'static str,
        /// Reasons for a failed update.
        pub offline: &'static str,
        pub try_later: &'static str,
        pub bad_release: &'static str,
        pub not_writable: &'static str,
        pub update_in_progress: &'static str,
        pub disk_error: &'static str,
        pub not_started: &'static str,
        pub not_put_back: &'static str,
        /// While that is tried again.
        pub restoring: &'static str,
        /// What to do by hand then, about the files `{backup}` and `{program}`. One
        /// step per line, so that no name is broken in two.
        pub show_backup: &'static str,
        /// Another copy of EarRust was faster.
        pub superseded: &'static str,
        pub superseded_hint: &'static str,
        pub whats_new: &'static str,
        pub release_page: &'static str,
        pub check_updates: &'static str,
        pub check_updates_hint: &'static str,
        /// The short form next to the version, and what a click on it does.
        pub pill_available: &'static str,
        pub pill_ready: &'static str,
        pub show_update: &'static str,
        /// Between the whole and the tenths of a number.
        pub decimal_mark: &'static str,
        /// {} is a number in these.
        pub percent: &'static str,
        pub kilobytes: &'static str,
        pub megabytes: &'static str,
        pub about: &'static str,
        pub quit: &'static str,
        pub no_devices: &'static str,
        pub no_devices_hint: &'static str,
        pub no_apps: &'static str,
        pub no_apps_hint: &'static str,
        pub starting: &'static str,
        pub unavailable: &'static str,
        pub unavailable_hint: &'static str,
        /// The window that installs EarRust, and this is its title. The one that
        /// takes it away again is just called "EarRust".
        pub setup_title: &'static str,
        pub setup_install: &'static str,
        pub setup_update: &'static str,
        pub setup_reinstall: &'static str,
        /// {} is a folder.
        pub setup_location: &'static str,
        /// {} is a version.
        pub setup_found: &'static str,
        pub setup_newer: &'static str,
        pub setup_working: &'static str,
        /// A copy that runs is asked to quit first.
        pub setup_closing: &'static str,
        /// After a failure or a click on `cancel`.
        pub setup_undoing: &'static str,
        pub setup_done: &'static str,
        /// Where to find it: next to the clock, or behind the arrow that shows
        /// hidden icons.
        pub setup_done_hint: &'static str,
        /// The same as long as it does not run yet.
        pub setup_open_hint: &'static str,
        /// Instead of `setup_done`, above `setup_not_started`.
        pub setup_installed: &'static str,
        pub setup_not_started: &'static str,
        /// Not only an update, as in `update_in_progress`.
        pub setup_busy: &'static str,
        /// Instead of `setup_reinstall` for a program that is damaged, and what
        /// is said about it then.
        pub setup_repair: &'static str,
        pub setup_damaged: &'static str,
        pub setup_open: &'static str,
        pub close: &'static str,
        pub setup_failed: &'static str,
        /// Reasons why it did not work, one sentence each. `not_writable` and
        /// `setup_busy` are among them.
        pub setup_still_running: &'static str,
        pub setup_no_space: &'static str,
        /// Somebody else's password was entered for it, which would install it
        /// for them. The quoted words are those of Windows.
        pub setup_other_user: &'static str,
        /// The user has moved the folder elsewhere and left a link in its place.
        pub setup_linked: &'static str,
        /// {} is a number.
        pub setup_error: &'static str,
        pub setup_unexpected: &'static str,
        /// Something could not be put back after a failure.
        pub setup_not_undone: &'static str,
        /// {} is a file.
        pub setup_backup: &'static str,
        pub uninstall: &'static str,
        pub uninstall_question: &'static str,
        pub uninstall_settings: &'static str,
        pub uninstall_working: &'static str,
        pub uninstall_done: &'static str,
        pub uninstall_kept: &'static str,
        /// {} is a folder that is not one of ours, although Windows said so.
        pub uninstall_foreign: &'static str,
        /// The title above the next one, when nothing was done at all.
        pub uninstall_refused: &'static str,
        pub uninstall_unchanged: &'static str,
        pub uninstall_failed: &'static str,
        /// Above a list of the texts below that begin with `left`.
        pub uninstall_left: &'static str,
        pub not_installed: &'static str,
        /// Its file is gone, but it goes on until then.
        pub left_running: &'static str,
        pub left_startup: &'static str,
        pub left_shortcut: &'static str,
        pub left_settings: &'static str,
        /// {} is a folder in these three.
        pub left_in_use: &'static str,
        pub left_own_files: &'static str,
        pub left_folder: &'static str,
        /// Where Windows lists programs, under that name in its settings.
        pub left_entry: &'static str,
    }
}

/// Primary language ids live in the low ten bits of a Windows LANGID.
const PRIMARY_LANGUAGE_MASK: u16 = 0x3ff;

/// Puts `value` into the place that a text has for it.
pub fn fill(text: &str, value: &str) -> String {
    text.replace("{}", value)
}

/// The part of a tag that says the language.
fn primary(tag: &str) -> &str {
    tag.split('-').next().unwrap_or(tag)
}

/// A region that nobody has a table for gets that of the language, unless there
/// are several: then only their own tags say which one is meant.
fn by_tag<'a>(languages: &'a [Translation], tag: &str) -> Option<&'a Translation> {
    let tag = tag.replace('_', "-");
    let exact = languages
        .iter()
        .find(|it| it.tag.eq_ignore_ascii_case(&tag));
    exact.or_else(|| {
        let mut same = languages
            .iter()
            .filter(|it| primary(it.tag).eq_ignore_ascii_case(primary(&tag)));
        same.next().filter(|_| same.next().is_none())
    })
}

/// The first language is the fallback.
fn by_langid(languages: &[Translation], langid: u16) -> &Translation {
    let find = |id| languages.iter().find(|it| it.langids.contains(&id));
    find(langid)
        .or_else(|| find(langid & PRIMARY_LANGUAGE_MASK))
        .unwrap_or(&languages[0])
}

impl Strings {
    #[cfg(test)]
    pub fn english() -> &'static Self {
        &en::STRINGS
    }

    #[cfg(test)]
    pub fn turkish() -> &'static Self {
        &tr::STRINGS
    }

    /// How to put the old version back by hand.
    pub fn rename_backup(&self, backup: &str, program: &str) -> String {
        self.show_backup
            .replace("{backup}", backup)
            .replace("{program}", program)
    }

    /// An amount of data the way Explorer counts it, for instance `5.2 MB`.
    pub fn data_size(&self, bytes: u64) -> String {
        const KIB: u64 = 1024;
        const MIB: u64 = KIB * KIB;
        if bytes < MIB {
            return fill(self.kilobytes, &bytes.div_ceil(KIB).to_string());
        }
        let tenths = (bytes / (MIB / 10)).max(10);
        let number = format!("{}{}{}", tenths / 10, self.decimal_mark, tenths % 10);
        fill(self.megabytes, &number)
    }
}

#[cfg(test)]
mod tests;
