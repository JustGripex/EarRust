//! The settings in use and how they get to their file and back.
//!
//! What the file says is never overwritten unseen: every change is made to
//! what is in the file at that moment. If that cannot be read, because a
//! backup program or a virus scanner holds it, the change waits.

use super::{Change, Settings, SettingsFile};

pub struct Store {
    /// `None` if there is nowhere to save.
    file: Option<SettingsFile>,
    settings: Settings,
    /// Whether the file could be read the last time it was tried.
    is_read: bool,
    /// What the user has picked but is not in the file yet, oldest first.
    pending: Vec<Change>,
}

impl Store {
    pub fn open(file: Option<SettingsFile>) -> Self {
        let mut store = Self {
            file,
            settings: Settings::default(),
            is_read: false,
            pending: Vec::new(),
        };
        store.refresh();
        store
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    pub fn is_read(&self) -> bool {
        self.is_read
    }

    /// Whether nothing is left to do: the file has been read, and all that the
    /// user has picked is in it.
    pub fn is_settled(&self) -> bool {
        self.is_read && self.pending.is_empty()
    }

    /// Takes effect in any case, and is saved as soon as that is possible.
    pub fn change(&mut self, change: Change) {
        let settings = self.settings.with(change);
        if settings != self.settings {
            self.settings = settings;
            self.pending.push(change);
            self.refresh();
        }
    }

    /// Reads the file and brings it up to date. Writes only what the user has
    /// changed and could not be saved so far.
    pub fn refresh(&mut self) {
        let Some(file) = &self.file else {
            self.is_read = true;
            self.pending.clear();
            return;
        };
        let contents = match file.read() {
            Ok(contents) => contents,
            Err(error) => {
                eprintln!("earrust: could not read the settings: {error}");
                self.is_read = false;
                return;
            }
        };
        self.is_read = true;
        let saved = contents.settings();
        self.settings = self.pending.iter().copied().fold(saved, Settings::with);
        if self.settings != saved
            && let Err(error) = file.write(&contents.with(self.settings))
        {
            eprintln!("earrust: could not save the settings: {error}");
            return;
        }
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::testing::{Folder, hold, language};
    use super::*;

    const OURS: &str = "animations = off\nlanguage = tr\ncheck_updates = off\n";

    fn folder_with_settings(name: &str) -> Folder {
        let folder = Folder::new(name);
        let path = folder.file().path().to_owned();
        fs::create_dir_all(path.parent().expect("nested")).expect("writable");
        fs::write(path, OURS).expect("writable");
        folder
    }

    fn text(folder: &Folder) -> String {
        fs::read_to_string(folder.file().path()).expect("readable")
    }

    fn saved(folder: &Folder) -> Settings {
        folder.file().read().expect("readable").settings()
    }

    #[test]
    fn opening_and_refreshing_write_nothing() {
        let folder = Folder::new("store-unwritten");
        let mut store = Store::open(Some(folder.file()));
        store.refresh();
        assert!(store.is_read());
        assert_eq!(store.settings(), Settings::default());
        assert!(!folder.file().path().exists());

        let folder = folder_with_settings("store-untouched");
        Store::open(Some(folder.file())).refresh();
        assert_eq!(text(&folder), OURS);
    }

    #[test]
    fn an_unreadable_file_is_left_alone() {
        let folder = folder_with_settings("store-held");
        let held = hold(folder.file().path());
        let mut store = Store::open(Some(folder.file()));
        assert!(!store.is_read() && !store.is_settled());
        assert_eq!(store.settings(), Settings::default());
        store.refresh();
        assert!(!store.is_read());
        drop(held);
        assert_eq!(text(&folder), OURS);

        store.refresh();
        assert!(store.is_read());
        assert_eq!(store.settings().language, language("tr"));
        assert!(!store.settings().check_updates);
        assert_eq!(text(&folder), OURS, "reading is no reason to write");
    }

    #[test]
    fn a_change_waits_for_the_file_and_is_merged() {
        let folder = folder_with_settings("store-merged");
        let held = hold(folder.file().path());
        let mut store = Store::open(Some(folder.file()));
        store.change(Change::Language(language("en")));
        assert_eq!(store.settings().language, language("en"), "in effect");
        assert!(!store.is_read());
        drop(held);
        assert_eq!(text(&folder), OURS);

        store.refresh();
        let expected = Settings {
            animations: false,
            language: language("en"),
            check_updates: false,
            ..Settings::default()
        };
        assert_eq!(store.settings(), expected);
        assert_eq!(saved(&folder), expected);
    }

    #[test]
    fn the_next_change_tries_to_read_the_file_first() {
        let folder = folder_with_settings("store-next");
        let held = hold(folder.file().path());
        let mut store = Store::open(Some(folder.file()));
        // Turned off and on again: what counts is the last choice, although it
        // is the default.
        store.change(Change::Animations(false));
        store.change(Change::Animations(true));
        drop(held);
        store.change(Change::Language(language("en")));
        let expected = Settings {
            animations: true,
            language: language("en"),
            check_updates: false,
            ..Settings::default()
        };
        assert!(store.is_read());
        assert_eq!(saved(&folder), expected);
    }

    #[test]
    fn a_change_keeps_what_another_process_has_changed() {
        let folder = folder_with_settings("store-two");
        let mut old = Store::open(Some(folder.file()));
        let mut new = Store::open(Some(folder.file()));
        old.change(Change::CheckUpdates(true));
        new.change(Change::Animations(true));
        old.refresh();
        assert_eq!(old.settings(), new.settings());
        assert!(new.settings().check_updates && new.settings().animations);
    }

    /// Readable, but not to be replaced: the change must not get lost when
    /// the file is read the next time.
    #[test]
    fn a_change_that_could_not_be_saved_is_not_forgotten() {
        let folder = folder_with_settings("store-unsaved");
        let reader = {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 1;
            fs::File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(folder.file().path())
                .expect("an existing file")
        };
        let mut store = Store::open(Some(folder.file()));
        store.change(Change::Animations(true));
        assert_eq!(text(&folder), OURS);
        store.refresh();
        assert!(store.settings().animations);
        assert!(store.is_read() && !store.is_settled());
        drop(reader);
        store.refresh();
        assert!(store.is_settled());
        assert_eq!(
            text(&folder),
            OURS.replace("animations = off", "animations = on")
        );
    }

    #[test]
    fn without_a_file_everything_is_only_remembered() {
        let mut store = Store::open(None);
        assert!(store.is_read());
        store.change(Change::Animations(false));
        store.refresh();
        assert!(!store.settings().animations);
    }
}
