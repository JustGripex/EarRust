//! A computer that only exists in memory. For tests, and for looking at the
//! windows of the setup without installing anything. What only tests ask of it is
//! not in the program.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use earrust_update::{ASSET_NAME, Error, FolderOutcome, Removed, Result, Version};
use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;

use super::layout::{Folders, Registration, is_same_path, kilobytes};
use super::startup::{SavedStartup, StartupEntry};
use super::system::{Placed, Program, Running, Swapped, System};
use crate::platform::registry::RawValue;

/// In how many pieces a program is copied.
const PIECES: u32 = 20;
const PROGRAM_SIZE: u64 = 14_000_000;

/// Everything that can be changed about the computer. Two of them are equal if
/// nothing is different, which is how a test sees that all was put back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Machine {
    /// Copies of EarRust on the disk. `None` for a damaged one.
    pub programs: BTreeMap<PathBuf, Option<Version>>,
    /// All other files.
    pub files: BTreeSet<PathBuf>,
    /// What the shortcut leads to.
    pub shortcut: Option<PathBuf>,
    pub registration: Option<Registration>,
    /// Values in the entry that no setup has written. They go with it.
    pub other_values: BTreeMap<String, String>,
    pub startup: StartupEntry,
    /// The running copies, by what they were started from.
    pub running: Vec<PathBuf>,
}

/// The methods of a [`System`] and what it hands out: the places where
/// something can go wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Call {
    Lock,
    IsUsersDesktop,
    Program,
    ProgramSize,
    Place,
    Swap,
    UndoSwap,
    PutBack,
    RemoveProgram,
    Running,
    AskToQuit,
    Wait,
    Start,
    ShortcutTarget,
    ShortcutFile,
    CreateShortcut,
    RestoreShortcut,
    Registration,
    Register,
    RefreshRegistration,
    Unregister,
    SaveRegistration,
    RestoreRegistration,
    StartupEntry,
    SetStartupEntry,
    SaveStartup,
    RestoreStartup,
    DeleteFile,
    RemoveEmptyFolder,
    SweepAsides,
}

/// What goes wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// An error code of Windows, such as 112 for a full disk.
    Os(i32),
    /// [`Error::Busy`]. Only for the program itself, as is the next one.
    Busy,
    NotWritable,
    /// [`Error::RollbackFailed`].
    #[cfg(test)]
    RollbackFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Every time.
    Always,
    /// Only the first time.
    Once,
    /// Only the first time, and not before the change was made: a change of
    /// several parts that fails at the last. The calls that promise to do all
    /// or nothing, those about the program itself, still do nothing.
    OnceAfterwards,
}

/// A pretended computer. Clones are the same computer, so one of them can be
/// kept to look at while the other is in use.
///
/// Starts out with nothing installed; there are more under [`Self::named`],
/// and the other methods change the one there is.
#[derive(Clone, Debug)]
pub struct Fake {
    folders: Folders,
    own_version: Version,
    /// What is in the setup file by the time it is copied.
    copied_version: Version,
    pace: Duration,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    machine: Machine,
    /// Another setup, or this one.
    is_locked: bool,
    /// Copies waiting to be swapped in.
    placed: u32,
    /// The program that the last swap found, if any: its backup.
    before_swap: Option<Option<Option<Version>>>,
    is_other_user: bool,
    /// The folder of the program is a link.
    is_linked: bool,
    /// Pairs of paths that lead to the same place.
    #[cfg(test)]
    aliases: Vec<(PathBuf, PathBuf)>,
    /// This user may not know where running copies were started from.
    hides_exes: bool,
    refuses_to_quit: bool,
    /// How often a copy is waited for in vain after it was asked to quit.
    waits: u32,
    /// The copies that were, and how often it is still so.
    quitting: BTreeMap<PathBuf, u32>,
    /// A copy that runs from the place of the program has downloaded an update.
    has_update: bool,
    /// The version that an update installs just before a setup gets its turn.
    update_meanwhile: Option<Version>,
    /// Files and folders that cannot be deleted, and how often that is tried in
    /// vain.
    held: BTreeMap<PathBuf, u32>,
    troubles: Vec<(Call, When, Trouble)>,
    log: Vec<String>,
}

impl Fake {
    /// What [`Self::named`] knows, for a list of choices.
    pub const NAMES: [&str; 16] = [
        "fresh",
        "older",
        "same",
        "newer",
        "damaged",
        "running",
        "portable-running",
        "still-running",
        "update-pending",
        "no-space",
        "not-writable",
        "busy",
        "broken",
        "not-removable",
        "other-user",
        "linked",
    ];

    /// One of the [`NAMES`](Self::NAMES), for the command line of a preview.
    pub fn named(name: &str) -> Option<Self> {
        let older = || Self::new().installed("0.1.0");
        let exe = Self::new().exe();
        Some(match name {
            "fresh" => Self::new(),
            "older" => older(),
            "same" => {
                let version = Self::new().own_version.to_string();
                Self::new().installed(&version)
            }
            "newer" => Self::new().installed("99.0.0"),
            "damaged" => older().damaged(),
            "running" => older().running_from(&exe),
            "portable-running" => Self::new().running_from(Self::portable()),
            "still-running" => older().running_from(&exe).refusing_to_quit(),
            "update-pending" => older().running_from(&exe).with_downloaded_update(),
            "no-space" => Self::new().failing(Call::Place, When::Always, Trouble::Os(112)),
            "not-writable" => Self::new().failing(Call::Place, When::Always, Trouble::NotWritable),
            // Trying again helps, as it would after waiting for the other one.
            "busy" => older().failing(Call::Place, When::Once, Trouble::Busy),
            // An error without a name of its own, late in an installation.
            "broken" => older().failing(Call::CreateShortcut, When::Always, Trouble::Os(1392)),
            "not-removable" => {
                older().failing(Call::RemoveProgram, When::Always, Trouble::NotWritable)
            }
            "other-user" => older().for_another_user(),
            "linked" => older().linked(),
            _ => return None,
        })
    }

    pub fn new() -> Self {
        let user = Path::new(r"C:\Users\Test\AppData");
        let start_menu = r"Roaming\Microsoft\Windows\Start Menu\Programs";
        let version = Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0));
        Self {
            folders: Folders {
                programs: user.join(r"Local\Programs"),
                start_menu: user.join(start_menu),
                settings: user.join(r"Roaming\EarRust"),
                temp: user.join(r"Local\Temp"),
                local_temp: user.join(r"Local\Temp"),
            },
            own_version: version.clone(),
            copied_version: version,
            pace: Duration::ZERO,
            state: Arc::default(),
        }
    }

    /// Lets everything take its time: each change this long, and copying in
    /// many small pieces about as long as a few of them.
    pub fn with_pace(mut self, pace: Duration) -> Self {
        self.pace = pace;
        self
    }

    /// Installed properly some time ago, with its shortcut, its entry in
    /// Windows and settings.
    pub fn installed(self, version: &str) -> Self {
        let exe = self.exe();
        self.with(|machine, folders| {
            let number = Version::parse(version).ok();
            machine.programs.insert(exe.clone(), number);
            machine.shortcut = Some(exe.clone());
            machine.registration = Some(Registration {
                version: version.to_owned(),
                location: exe.parent().map(Path::to_path_buf).unwrap_or_default(),
                date: "20260102".to_owned(),
                size_kb: kilobytes(PROGRAM_SIZE) - 1,
            });
            machine.files.extend(folders.settings_files().take(1));
        })
    }

    /// Makes the installed program unreadable.
    pub fn damaged(self) -> Self {
        let exe = self.exe();
        self.with(|machine, _| {
            machine.programs.insert(exe, None);
        })
    }

    /// A copy that was started from `exe`, which is put there if necessary.
    pub fn running_from(self, exe: impl Into<PathBuf>) -> Self {
        let exe = exe.into();
        let version = self.own_version.clone();
        self.with(|machine, _| {
            let programs = &mut machine.programs;
            programs.entry(exe.clone()).or_insert(Some(version));
            machine.running.push(exe);
        })
    }

    /// Running copies stay whatever they are asked for.
    pub fn refusing_to_quit(self) -> Self {
        self.state().refuses_to_quit = true;
        self
    }

    /// Running copies take their time: they are waited for this often in vain.
    #[cfg(test)]
    pub fn quitting_after(self, waits: u32) -> Self {
        self.state().waits = waits;
        self
    }

    #[cfg(test)]
    pub fn starting_with_windows(self, entry: StartupEntry) -> Self {
        self.with(|machine, _| machine.startup = entry)
    }

    /// The installed program has downloaded an update. As long as it runs, it
    /// keeps everybody else away.
    pub fn with_downloaded_update(self) -> Self {
        self.state().has_update = true;
        self
    }

    /// The installed program updates itself at the last possible moment.
    #[cfg(test)]
    pub fn updating_meanwhile(self, version: Version) -> Self {
        self.state().update_meanwhile = Some(version);
        self
    }

    /// Somebody is using a file, which is created, or an empty folder: it can
    /// only be deleted after it was tried this often in vain.
    #[cfg(test)]
    pub fn holding(self, path: impl Into<PathBuf>, tries: u32) -> Self {
        let path = path.into();
        self.state().held.insert(path.clone(), tries);
        self.with(|machine, _| {
            if path.extension().is_some() {
                machine.files.insert(path);
            }
        })
    }

    /// Lets a call fail. Several of these can be combined, also for the same
    /// call.
    pub fn failing(self, call: Call, when: When, trouble: Trouble) -> Self {
        self.state().troubles.push((call, when, trouble));
        self
    }

    /// Moves the temporary folder to where an installed program cannot go.
    #[cfg(test)]
    pub fn with_temp_on_another_volume(mut self) -> Self {
        self.folders.temp = PathBuf::from(r"D:\Temp");
        self
    }

    /// Somebody has chosen the folder of the program as the temporary one.
    #[cfg(test)]
    pub fn with_temp_next_to_the_program(mut self) -> Self {
        self.folders.temp = self.folders.programs.join("EarRust");
        self
    }

    /// The folder for programs is on another drive, unlike the temporary ones.
    /// Before anything is installed.
    #[cfg(test)]
    pub fn with_programs_on_another_volume(mut self) -> Self {
        self.folders.programs = PathBuf::from(r"D:\Programs");
        self
    }

    /// Somebody else's password was entered for the setup.
    pub fn for_another_user(self) -> Self {
        self.state().is_other_user = true;
        self
    }

    /// The user has moved the folder of the program and left a link to it.
    pub fn linked(self) -> Self {
        self.state().is_linked = true;
        self
    }

    /// Two paths lead to the same place, because of a link further up.
    #[cfg(test)]
    pub fn with_alias(self, one: impl Into<PathBuf>, other: impl Into<PathBuf>) -> Self {
        self.state().aliases.push((one.into(), other.into()));
        self
    }

    /// Nobody can tell where the running copies were started from.
    #[cfg(test)]
    pub fn hiding_exes(self) -> Self {
        self.state().hides_exes = true;
        self
    }

    /// The setup file was replaced after it was started.
    #[cfg(test)]
    pub fn replaced_by(mut self, version: Version) -> Self {
        self.copied_version = version;
        self
    }

    /// As if another setup were running.
    #[cfg(test)]
    pub fn locked(self) -> Self {
        self.state().is_locked = true;
        self
    }

    /// Changes anything else.
    pub fn with(self, change: impl FnOnce(&mut Machine, &Folders)) -> Self {
        change(&mut self.state().machine, &self.folders);
        self
    }

    /// The path of the installed program.
    pub fn exe(&self) -> PathBuf {
        self.folders.exe()
    }

    /// The path of a copy that was only downloaded.
    pub fn portable() -> &'static Path {
        Path::new(r"C:\Users\Test\Downloads\earrust.exe")
    }

    /// Everything as it is now.
    pub fn machine(&self) -> Machine {
        self.state().machine.clone()
    }

    /// All changes so far, in the order in which they were made. Looking at
    /// something is not one.
    #[cfg(test)]
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    /// Whether nothing is left open: no lock and no copy waiting to be used.
    #[cfg(test)]
    pub fn is_at_rest(&self) -> bool {
        let state = self.state();
        !state.is_locked && state.placed == 0
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn trouble(&self, call: Call, is_afterwards: bool) -> Result<()> {
        let mut state = self.state();
        let index = state.troubles.iter().position(|(failing, when, _)| {
            *failing == call && (*when == When::OnceAfterwards) == is_afterwards
        });
        let Some(index) = index else {
            return Ok(());
        };
        let (_, when, trouble) = state.troubles[index];
        if when != When::Always {
            state.troubles.remove(index);
        }
        Err(match trouble {
            Trouble::Os(code) => io::Error::from_raw_os_error(code).into(),
            Trouble::Busy => Error::Busy,
            Trouble::NotWritable => Error::NotWritable,
            #[cfg(test)]
            Trouble::RollbackFailed => Error::RollbackFailed {
                backup: self.exe().with_extension("exe.update-old"),
            },
        })
    }

    /// Something that only looks.
    fn look<T>(&self, call: Call, look: impl FnOnce(&mut State) -> T) -> io::Result<T> {
        self.trouble(call, false).map_err(plain)?;
        self.trouble(call, true).map_err(plain)?;
        Ok(look(&mut self.state()))
    }

    /// Something that changes a part of the computer other than the program.
    fn change<T>(
        &self,
        call: Call,
        what: impl Into<String>,
        change: impl FnOnce(&mut Machine) -> T,
    ) -> io::Result<T> {
        thread::sleep(self.pace);
        self.trouble(call, false).map_err(plain)?;
        let result = self.log_and_change(what, change);
        self.trouble(call, true).map_err(plain)?;
        Ok(result)
    }

    /// Something that is done completely or not at all.
    fn exchange<T>(
        &self,
        call: Call,
        what: impl Into<String>,
        change: impl FnOnce(&mut Machine) -> T,
    ) -> Result<T> {
        thread::sleep(self.pace);
        self.trouble(call, false)?;
        self.trouble(call, true)?;
        Ok(self.log_and_change(what, change))
    }

    /// Whether the updater of a running copy keeps the program at `target`.
    fn is_updating(&self, target: &Path) -> bool {
        let state = self.state();
        let running = &state.machine.running;
        state.has_update && running.iter().any(|exe| exe.parent() == target.parent())
    }

    /// One try to delete something.
    fn is_held(&self, path: &Path) -> bool {
        match self.state().held.get_mut(path) {
            None | Some(0) => false,
            Some(tries) => {
                *tries -= 1;
                true
            }
        }
    }

    fn log_and_change<T>(
        &self,
        what: impl Into<String>,
        change: impl FnOnce(&mut Machine) -> T,
    ) -> T {
        let mut state = self.state();
        state.log.push(what.into());
        change(&mut state.machine)
    }
}

/// For calls that only know the errors of Windows.
fn plain(error: Error) -> io::Error {
    match error {
        Error::Io(error) => error,
        Error::NotWritable => io::ErrorKind::PermissionDenied.into(),
        other => io::Error::other(other),
    }
}

fn in_use() -> io::Error {
    io::Error::from_raw_os_error(ERROR_SHARING_VIOLATION.0 as i32)
}

impl System for Fake {
    fn own_version(&self) -> Version {
        self.own_version.clone()
    }

    fn folders(&self) -> &Folders {
        &self.folders
    }

    fn today(&self) -> String {
        "20261224".to_owned()
    }

    fn lock(&self) -> io::Result<Option<Box<dyn Any>>> {
        let is_free = self.look(Call::Lock, |state| {
            !std::mem::replace(&mut state.is_locked, true)
        })?;
        Ok(is_free.then(|| Box::new(FakeLock(self.clone())) as Box<dyn Any>))
    }

    fn is_users_desktop(&self) -> io::Result<bool> {
        self.look(Call::IsUsersDesktop, |state| !state.is_other_user)
    }

    fn is_same_place(&self, a: &Path, b: &Path) -> bool {
        #[cfg(test)]
        {
            let is_pair = |(one, other): &(PathBuf, PathBuf)| {
                (is_same_path(one, a) && is_same_path(other, b))
                    || (is_same_path(one, b) && is_same_path(other, a))
            };
            if self.state().aliases.iter().any(is_pair) {
                return true;
            }
        }
        is_same_path(a, b)
    }

    fn is_linked(&self, _exe: &Path) -> bool {
        self.state().is_linked
    }

    fn program(&self, exe: &Path) -> io::Result<Program> {
        self.look(Call::Program, |state| {
            match state.machine.programs.get(exe) {
                None => Program::Missing,
                Some(None) => Program::Damaged,
                Some(Some(version)) => Program::Version(version.clone()),
            }
        })
    }

    fn program_size(&self, exe: &Path) -> io::Result<u64> {
        let is_there = self.look(Call::ProgramSize, |state| {
            state.machine.programs.contains_key(exe)
        })?;
        if is_there {
            Ok(PROGRAM_SIZE)
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }

    fn place(&self, target: &Path, copied: &mut dyn FnMut(f32)) -> Result<Box<dyn Placed>> {
        if self.is_updating(target) {
            return Err(Error::Busy);
        }
        for piece in 0..PIECES {
            copied(piece as f32 / PIECES as f32);
            thread::sleep(self.pace / 4);
        }
        let what = format!("place {}", target.display());
        self.exchange(Call::Place, what, |_| {})?;
        copied(1.0);
        let mut state = self.state();
        state.placed += 1;
        if let Some(version) = state.update_meanwhile.take() {
            let programs = &mut state.machine.programs;
            programs.insert(target.to_path_buf(), Some(version));
        }
        Ok(Box::new(FakePlaced {
            fake: self.clone(),
            target: target.to_path_buf(),
        }))
    }

    fn put_back(&self, target: &Path, backup: &Path) -> Result<()> {
        let what = format!("put back {}", backup.display());
        self.exchange(Call::PutBack, what, |_| ())?;
        let mut state = self.state();
        let before = state.before_swap.take().flatten();
        let programs = &mut state.machine.programs;
        match before {
            Some(program) => programs.insert(target.to_path_buf(), program),
            None => programs.remove(target),
        };
        Ok(())
    }

    fn remove_program(&self, target: &Path, aside: &Path) -> Result<Removed> {
        if self.is_updating(target) {
            return Err(Error::Busy);
        }
        if aside.components().next() != target.components().next() {
            return Err(io::Error::from(io::ErrorKind::CrossesDevices).into());
        }
        if self.machine().files.contains(aside) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
        }
        let folder = target.parent().unwrap_or(target);
        let has_program = self.machine().programs.contains_key(target);
        if has_program {
            let what = format!("remove {} to {}", target.display(), aside.display());
            self.exchange(Call::RemoveProgram, what, |machine| {
                machine.programs.remove(target);
                machine.files.insert(aside.to_path_buf());
            })?;
        } else {
            self.trouble(Call::RemoveProgram, false)?;
        }

        let update_files = format!("{ASSET_NAME}.update-");
        let is_ours = |file: &Path| {
            let name = file.file_name().and_then(|name| name.to_str());
            file.parent() == Some(folder) && name.is_some_and(|it| it.starts_with(&update_files))
        };
        let mut in_use: Vec<_> = self.machine().files.into_iter().collect();
        in_use.retain(|file| is_ours(file) && self.is_held(file));
        let is_empty = {
            let files = &mut self.state().machine.files;
            files.retain(|file| !is_ours(file) || in_use.contains(file));
            !files.iter().any(|file| file.starts_with(folder))
        };
        let folder = if !has_program {
            FolderOutcome::Untouched
        } else if !is_empty {
            FolderOutcome::NotEmpty
        } else if self.is_held(folder) {
            FolderOutcome::Empty
        } else {
            FolderOutcome::Deleted
        };
        Ok(Removed { in_use, folder })
    }

    fn running(&self) -> io::Result<Vec<Box<dyn Running>>> {
        let copies = self.look(Call::Running, |state| state.machine.running.clone())?;
        Ok(copies
            .into_iter()
            .map(|exe| {
                let fake = self.clone();
                Box::new(FakeRunning { fake, exe }) as Box<dyn Running>
            })
            .collect())
    }

    fn start(&self, exe: &Path) -> io::Result<()> {
        if !self.machine().programs.contains_key(exe) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let what = format!("start {}", exe.display());
        self.change(Call::Start, what, |machine| {
            machine.running.push(exe.to_path_buf());
        })
    }

    fn shortcut_target(&self) -> io::Result<Option<PathBuf>> {
        self.look(Call::ShortcutTarget, |state| state.machine.shortcut.clone())
    }

    fn shortcut_file(&self) -> io::Result<Option<Vec<u8>>> {
        self.look(Call::ShortcutFile, |state| {
            let target = state.machine.shortcut.as_ref();
            target.map(|target| target.to_string_lossy().into_owned().into_bytes())
        })
    }

    fn create_shortcut(&self, exe: &Path) -> io::Result<()> {
        let what = format!("create shortcut to {}", exe.display());
        self.change(Call::CreateShortcut, what, |machine| {
            machine.shortcut = Some(exe.to_path_buf());
        })
    }

    fn restore_shortcut(&self, file: Option<&[u8]>) -> io::Result<()> {
        let what = match file {
            Some(_) => "restore shortcut",
            None => "delete shortcut",
        };
        self.change(Call::RestoreShortcut, what, |machine| {
            machine.shortcut = file.map(|file| String::from_utf8_lossy(file).into_owned().into());
        })
    }

    fn registration(&self) -> io::Result<Option<Registration>> {
        self.look(Call::Registration, |state| {
            state.machine.registration.clone()
        })
    }

    fn register(&self, registration: &Registration) -> io::Result<()> {
        let what = format!("register {}", registration.version);
        self.change(Call::Register, what, |machine| {
            machine.registration = Some(registration.clone());
        })
    }

    fn refresh_registration(&self, version: &str, size_kb: u32) -> io::Result<()> {
        if self.state().machine.registration.is_none() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let what = format!("refresh registration to {version}");
        self.change(Call::RefreshRegistration, what, |machine| {
            if let Some(registration) = &mut machine.registration {
                registration.version = version.to_owned();
                registration.size_kb = size_kb;
            }
        })
    }

    fn unregister(&self) -> io::Result<()> {
        self.change(Call::Unregister, "unregister", |machine| {
            machine.registration = None;
            machine.other_values.clear();
        })
    }

    fn save_registration(&self) -> io::Result<Option<Vec<RawValue>>> {
        self.look(Call::SaveRegistration, |state| {
            let Machine {
                registration,
                other_values,
                ..
            } = &state.machine;
            let registration = registration.as_ref()?;
            let size = registration.size_kb.to_string();
            let location = registration.location.to_string_lossy();
            let known = [&*registration.version, &location, &registration.date, &size];
            let known = REGISTRATION.into_iter().zip(known);
            let others = other_values.iter().map(|(name, text)| (&**name, &**text));
            Some(known.chain(others).map(as_raw).collect())
        })
    }

    fn restore_registration(&self, saved: Option<&[RawValue]>) -> io::Result<()> {
        let mut values: BTreeMap<_, _> = saved.unwrap_or_default().iter().map(from_raw).collect();
        let [version, location, date, size] =
            REGISTRATION.map(|name| values.remove(name).unwrap_or_default());
        self.change(Call::RestoreRegistration, "restore registration", |it| {
            it.registration = saved.is_some().then(|| Registration {
                version,
                location: location.into(),
                date,
                size_kb: size.parse().unwrap_or_default(),
            });
            it.other_values = values;
        })
    }

    fn startup_entry(&self) -> io::Result<StartupEntry> {
        self.look(Call::StartupEntry, |state| state.machine.startup.clone())
    }

    fn set_startup_entry(&self, entry: &StartupEntry) -> io::Result<()> {
        let what = match &entry.command {
            Some(command) => format!("start with Windows: {command}"),
            None => "do not start with Windows".to_owned(),
        };
        self.change(Call::SetStartupEntry, what, |machine| {
            machine.startup = entry.clone();
        })
    }

    fn save_startup(&self) -> io::Result<SavedStartup> {
        self.look(Call::SaveStartup, |state| {
            let StartupEntry { command, approval } = &state.machine.startup;
            SavedStartup {
                command: command.as_deref().map(|text| as_raw(("command", text))),
                approval: approval.as_ref().map(|bytes| RawValue {
                    bytes: bytes.clone(),
                    ..as_raw(("approval", ""))
                }),
            }
        })
    }

    fn restore_startup(&self, saved: &SavedStartup) -> io::Result<()> {
        self.change(Call::RestoreStartup, "restore startup", |machine| {
            machine.startup = StartupEntry {
                command: saved.command.as_ref().map(|value| from_raw(value).1),
                approval: saved.approval.as_ref().map(|value| value.bytes.clone()),
            };
        })
    }

    fn delete_file(&self, path: &Path) -> io::Result<()> {
        if !self.state().machine.files.contains(path) {
            // Can fail all the same, but there is nothing to log.
            return self.look(Call::DeleteFile, |_| ());
        }
        if self.is_held(path) {
            return Err(in_use());
        }
        let what = format!("delete {}", path.display());
        self.change(Call::DeleteFile, what, |machine| {
            machine.files.remove(path);
        })
    }

    fn remove_empty_folder(&self, path: &Path) -> io::Result<bool> {
        let machine = self.machine();
        if machine.files.iter().any(|file| file.starts_with(path)) {
            return Ok(false);
        }
        if self.is_held(path) {
            return Err(in_use());
        }
        let what = format!("remove folder {}", path.display());
        self.change(Call::RemoveEmptyFolder, what, |_| true)
    }

    fn sweep_asides(&self) -> io::Result<()> {
        self.change(Call::SweepAsides, "sweep temporary folders", |machine| {
            machine.files.retain(|file| {
                let name = file.file_name().and_then(|name| name.to_str());
                let folder = file.parent().unwrap_or(file);
                let is_swept = self.folders.with_asides().contains(&folder);
                !(is_swept && name.is_some_and(super::layout::is_aside))
            });
        })
    }
}

/// The parts of a [`Registration`] in the order of its fields. How they are
/// written is a matter between the two methods that save and restore them.
const REGISTRATION: [&str; 4] = [
    "DisplayVersion",
    "InstallLocation",
    "InstallDate",
    "EstimatedSize",
];

fn as_raw((name, text): (&str, &str)) -> RawValue {
    RawValue {
        name: name.into(),
        kind: 1,
        bytes: text.as_bytes().to_vec(),
    }
}

fn from_raw(value: &RawValue) -> (String, String) {
    let text = String::from_utf8_lossy(&value.bytes).into_owned();
    (value.name.to_string_lossy(), text)
}

struct FakeLock(Fake);

impl Drop for FakeLock {
    fn drop(&mut self) {
        self.0.state().is_locked = false;
    }
}

struct FakePlaced {
    fake: Fake,
    target: PathBuf,
}

impl Placed for FakePlaced {
    fn swap(self: Box<Self>) -> Result<Box<dyn Swapped>> {
        let version = self.fake.copied_version.clone();
        {
            let mut state = self.fake.state();
            let before = state.machine.programs.get(&self.target).cloned();
            state.before_swap = Some(before);
        }
        let what = format!("swap in {version}");
        let before = self.fake.exchange(Call::Swap, what, |machine| {
            machine.programs.insert(self.target.clone(), Some(version))
        })?;
        Ok(Box::new(FakeSwapped {
            fake: self.fake.clone(),
            target: self.target.clone(),
            before: Some(before),
        }))
    }
}

impl Drop for FakePlaced {
    fn drop(&mut self) {
        self.fake.state().placed -= 1;
    }
}

struct FakeSwapped {
    fake: Fake,
    target: PathBuf,
    /// What was there. The outer one is `None` once it is decided.
    before: Option<Option<Option<Version>>>,
}

impl FakeSwapped {
    fn put_back(&mut self) -> Result<()> {
        let Some(before) = self.before.take() else {
            return Ok(());
        };
        let target = self.target.clone();
        self.fake
            .exchange(Call::UndoSwap, "swap back", |machine| match before {
                Some(program) => machine.programs.insert(target, program),
                None => machine.programs.remove(&target),
            })?;
        Ok(())
    }
}

impl Swapped for FakeSwapped {
    fn commit(mut self: Box<Self>) {
        self.before = None;
        self.fake.log_and_change("commit", |_| ());
    }

    fn undo(mut self: Box<Self>) -> Result<()> {
        self.put_back()
    }
}

impl Drop for FakeSwapped {
    fn drop(&mut self) {
        let _ = self.put_back();
    }
}

struct FakeRunning {
    fake: Fake,
    exe: PathBuf,
}

impl Running for FakeRunning {
    fn exe(&self) -> Option<&Path> {
        (!self.fake.state().hides_exes).then_some(&self.exe)
    }

    fn ask_to_quit(&self) -> io::Result<()> {
        let what = format!("ask {} to quit", self.exe.display());
        self.fake.change(Call::AskToQuit, what, |_| ())?;
        let mut state = self.fake.state();
        if !state.refuses_to_quit {
            let waits = state.waits;
            state.quitting.insert(self.exe.clone(), waits);
        }
        Ok(())
    }

    fn wait(&self, time: Duration) -> io::Result<bool> {
        let has_ended = self.fake.look(Call::Wait, |state| {
            let running = &mut state.machine.running;
            if !running.contains(&self.exe) {
                return true;
            }
            match state.quitting.get_mut(&self.exe) {
                Some(0) => {
                    running.retain(|exe| *exe != self.exe);
                    state.quitting.remove(&self.exe);
                    state.log.push(format!("{} quits", self.exe.display()));
                    true
                }
                Some(waits) => {
                    *waits -= 1;
                    false
                }
                None => false,
            }
        })?;
        if !has_ended && !self.fake.pace.is_zero() {
            thread::sleep(time);
        }
        Ok(has_ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_known() {
        for name in Fake::NAMES {
            assert!(Fake::named(name).is_some(), "{name}");
        }
        assert!(Fake::named("other").is_none());
    }

    #[test]
    fn a_swap_that_is_dropped_is_undone() {
        let fake = Fake::new().installed("0.1.0");
        let before = fake.machine();
        let exe = fake.exe();
        let placed = fake.place(&exe, &mut |_| {}).expect("placed");
        assert!(!fake.is_at_rest());
        let swapped = placed.swap().expect("swapped");
        assert_ne!(fake.machine(), before);
        drop(swapped);
        assert_eq!(fake.machine(), before);
        assert!(fake.is_at_rest());
    }
}
