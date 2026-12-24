//! The real computer, and a sandbox: a folder that stands in for it.
//!
//! Both are the same code. What differs is only where things are, so that what
//! was tried in a sandbox is what happens for real. The real one is made in a
//! single place, [`Windows::real`], which no test can use.

mod desktop;
mod processes;
mod sandbox;

use std::any::Any;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use earrust_update::{FolderRule, Removed, Result, Version};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_SHARING_VIOLATION, GetLastError, HANDLE,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Programs, FOLDERID_UserProgramFiles, KF_FLAG_DONT_VERIFY,
    SHGetKnownFolderPath,
};
use windows::core::{GUID, HSTRING, PCWSTR, w};

use super::layout::{Folders, Registration, Value, installed_exe, is_aside};
use super::startup::{SavedStartup, StartupEntry};
use super::system::{Placed, Program, Running, Swapped, System};
use crate::platform::instance::Identity;
use crate::platform::registry::{RawValue, Registry};
use crate::platform::{run_key, shortcut};
use crate::settings::{SettingsFile, replace_file};

const UNINSTALL: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\EarRust");

/// How often it is looked how much is copied.
const LOOK: Duration = Duration::from_millis(20);
/// How often a folder that is in use is tried to be deleted, and the pause in
/// between.
const ATTEMPTS: u32 = 25;
const PAUSE: Duration = Duration::from_millis(20);

pub struct Windows {
    folders: Folders,
    /// Stands for `HKEY_CURRENT_USER`.
    registry: Registry,
    /// Exists while a setup is at work.
    mutex: HSTRING,
    /// Class of the window that a running copy can be found by.
    window_class: HSTRING,
    /// The program to install: this one.
    source: PathBuf,
    /// What a program is started with. Nothing, except in a sandbox.
    arguments: Vec<OsString>,
    /// Everything is in this folder, and what runs from anywhere else does not
    /// exist.
    sandbox: Option<PathBuf>,
    /// Who is signed in matters, and so do their rights. Only tests do without:
    /// what they do must not depend on that, nor reach the desktop.
    uses_desktop: bool,
}

impl Windows {
    /// The computer of the user. The only place where this is made; everything
    /// else is in a [`sandbox`](Self::sandbox).
    pub fn real() -> io::Result<Self> {
        if cfg!(test) {
            panic!("tests must not touch the real computer");
        }
        Ok(Self {
            folders: real_folders()?,
            registry: Registry::current_user(),
            mutex: HSTRING::from("Local\\EarRust.Setup"),
            window_class: class_of(Identity::of(false)),
            source: std::env::current_exe()?,
            arguments: Vec::new(),
            sandbox: None,
            uses_desktop: true,
        })
    }

    /// Refuses a path outside of the sandbox. Within it things can be made to
    /// say anything, for example by copying one that names another.
    fn guard(&self, path: &Path) -> io::Result<()> {
        match &self.sandbox {
            Some(sandbox) if !sandbox::contains(sandbox, path) => {
                let why = format!("{} is not in the sandbox", path.display());
                Err(io::Error::new(io::ErrorKind::InvalidInput, why))
            }
            _ => Ok(()),
        }
    }

    fn guarded_shortcut(&self) -> io::Result<PathBuf> {
        let shortcut = self.folders.shortcut();
        self.guard(&shortcut)?;
        Ok(shortcut)
    }
}

fn class_of(identity: Identity) -> HSTRING {
    // SAFETY: the names of an identity are literals.
    HSTRING::from_wide(unsafe { identity.window_class.as_wide() })
}

/// Where Windows has these folders. Creates none of them.
fn real_folders() -> io::Result<Folders> {
    let local = known_folder(&FOLDERID_LocalAppData)?;
    let settings = SettingsFile::in_app_data();
    let settings = settings.as_ref().and_then(|file| file.path().parent());
    Ok(Folders {
        programs: known_folder(&FOLDERID_UserProgramFiles)
            .unwrap_or_else(|_| local.join("Programs")),
        start_menu: known_folder(&FOLDERID_Programs)?,
        // The very folder that the program uses.
        settings: settings.ok_or(io::ErrorKind::NotFound)?.to_path_buf(),
        temp: std::env::temp_dir(),
        local_temp: local.join("Temp"),
    })
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: the result is a terminated string, which is copied and then freed
    // the way Windows wants it.
    unsafe {
        // It need not exist yet.
        let path = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None)?;
        let copy = HSTRING::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.as_ptr().cast()));
        Ok(copy.to_os_string().into())
    }
}

/// Whether there is certainly nothing at `path`: what is there of the way to it
/// is a folder. Not so if it leads to a drive that is missing.
fn is_surely_missing(path: &Path) -> bool {
    let is_free = |path: &Path| {
        fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    };
    let there = path.ancestors().find(|place| !is_free(place));
    is_free(path) && there.is_some_and(Path::is_dir)
}

/// What is not there any more is a success.
fn unless_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn is_in_use(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32)
}

impl System for Windows {
    fn own_version(&self) -> Version {
        // Cargo accepts nothing but such versions, so this never falls back.
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
    }

    fn folders(&self) -> &Folders {
        &self.folders
    }

    fn today(&self) -> String {
        // SAFETY: only returns a value.
        let now = unsafe { GetLocalTime() };
        format!("{:04}{:02}{:02}", now.wYear, now.wMonth, now.wDay)
    }

    fn lock(&self) -> io::Result<Option<Box<dyn Any>>> {
        // SAFETY: the name is a terminated string. The handle is valid and
        // nobody else's, and the error is that of the call just before.
        let (mutex, exists) = unsafe {
            let mutex = match CreateMutexW(None, false, &self.mutex) {
                Ok(HANDLE(mutex)) => OwnedHandle::from_raw_handle(mutex),
                // That of a setup with other rights.
                Err(error) if error.code() == windows::Win32::Foundation::E_ACCESSDENIED => {
                    return Ok(None);
                }
                Err(error) => return Err(error.into()),
            };
            (mutex, GetLastError() == ERROR_ALREADY_EXISTS)
        };
        Ok((!exists).then(|| Box::new(mutex) as Box<dyn Any>))
    }

    fn is_users_desktop(&self) -> io::Result<bool> {
        if self.uses_desktop {
            desktop::is_own()
        } else {
            Ok(true)
        }
    }

    fn is_same_place(&self, a: &Path, b: &Path) -> bool {
        sandbox::is_same_place(a, b)
    }

    fn is_linked(&self, exe: &Path) -> bool {
        earrust_update::is_linked(exe)
    }

    fn program(&self, exe: &Path) -> io::Result<Program> {
        if is_surely_missing(exe) {
            return Ok(Program::Missing);
        }
        if exe.is_dir() {
            return Ok(Program::Damaged);
        }
        // Read to its end first. Whoever takes a program for damaged replaces
        // it, whatever its version, so that must not be said because somebody
        // has it open for a moment or because the drive is missing.
        // As long as it is open here, nobody can keep others from reading it.
        let mut file = File::open(exe)?;
        io::copy(&mut file, &mut io::sink())?;
        Ok(earrust_update::embedded_version(exe).map_or(Program::Damaged, Program::Version))
    }

    fn program_size(&self, exe: &Path) -> io::Result<u64> {
        Ok(fs::metadata(exe)?.len())
    }

    fn place(&self, target: &Path, copied: &mut dyn FnMut(f32)) -> Result<Box<dyn Placed>> {
        /// The rest is for verifying the copy.
        const COPYING: f32 = 0.9;

        self.guard(target)?;
        let mut source = File::open(&self.source)?;
        let size = source.metadata()?.len().max(1);
        let mut part = target.as_os_str().to_owned();
        part.push(".update-part");
        let placed = thread::scope(|scope| {
            let work = || earrust_update::place(target, &mut source);
            let worker = thread::Builder::new().spawn_scoped(scope, work)?;
            while !worker.is_finished() {
                if let Ok(part) = fs::metadata(&part) {
                    copied(part.len() as f32 / size as f32 * COPYING);
                }
                thread::sleep(LOOK);
            }
            io::Result::Ok(worker.join())
        })?;
        let placed = placed.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
        copied(1.0);
        Ok(Box::new(placed))
    }

    fn put_back(&self, target: &Path, backup: &Path) -> Result<()> {
        self.guard(target)?;
        self.guard(backup)?;
        earrust_update::put_back(target, backup)
    }

    fn remove_program(&self, target: &Path, aside: &Path) -> Result<Removed> {
        self.guard(target)?;
        self.guard(aside)?;
        // Windows does not delete a folder that a process works in, and this one
        // may have been started there. If it cannot leave, only the empty folder
        // stays.
        if let Some(drive) = target.ancestors().last() {
            let _ = std::env::set_current_dir(drive);
        }
        earrust_update::remove(target, aside, FolderRule::DeleteIfEmpty)
    }

    fn running(&self) -> io::Result<Vec<Box<dyn Running>>> {
        let registered = self.registration().ok().flatten();
        let registered = registered.as_ref().and_then(installed_exe);
        let known = registered.into_iter().chain([self.folders.exe()]);
        let known = known.filter_map(|exe| exe.parent().map(Path::to_path_buf));
        let known: Vec<_> = known.collect();
        let copies = processes::find(&self.window_class, &known);
        Ok(copies
            .into_iter()
            .filter(|copy| self.sandbox.as_deref().is_none_or(|it| copy.is_in(it)))
            .map(|copy| Box::new(copy) as Box<dyn Running>)
            .collect())
    }

    fn start(&self, exe: &Path) -> io::Result<()> {
        self.guard(exe)?;
        if self.uses_desktop {
            desktop::start(exe, &self.arguments)
        } else {
            processes::start(exe, &self.arguments)
        }
    }

    fn shortcut_target(&self) -> io::Result<Option<PathBuf>> {
        let file = self.folders.shortcut();
        if is_surely_missing(&file) {
            return Ok(None);
        }
        shortcut::target(&file).map(Some)
    }

    fn shortcut_file(&self) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.folders.shortcut()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            bytes => bytes.map(Some),
        }
    }

    fn create_shortcut(&self, exe: &Path) -> io::Result<()> {
        self.guard(exe)?;
        let shortcut = self.guarded_shortcut()?;
        fs::create_dir_all(&self.folders.start_menu)?;
        // As it would be started from here: in a sandbox not as the real one.
        let arguments = processes::command_line(&self.arguments);
        shortcut::create(&shortcut, exe, &arguments)
    }

    fn restore_shortcut(&self, file: Option<&[u8]>) -> io::Result<()> {
        let shortcut = self.guarded_shortcut()?;
        match file {
            Some(bytes) => replace_file(&shortcut, bytes),
            None => self.delete_file(&shortcut),
        }
    }

    fn registration(&self) -> io::Result<Option<Registration>> {
        if !self.registry.has_key(UNINSTALL)? {
            return Ok(None);
        }
        let text =
            |name| Ok::<_, io::Error>(self.registry.text(UNINSTALL, name)?.unwrap_or_default());
        Ok(Some(Registration {
            version: text(w!("DisplayVersion"))?,
            location: text(w!("InstallLocation"))?.into(),
            date: text(w!("InstallDate"))?,
            size_kb: self
                .registry
                .number(UNINSTALL, w!("EstimatedSize"))?
                .unwrap_or_default(),
        }))
    }

    fn register(&self, registration: &Registration) -> io::Result<()> {
        for (name, value) in registration.values(self.sandbox.as_deref()) {
            let name = HSTRING::from(name);
            let name = PCWSTR(name.as_ptr());
            match value {
                Value::Text(text) => self.registry.set_text(UNINSTALL, name, &text)?,
                Value::Number(number) => self.registry.set_number(UNINSTALL, name, number)?,
            }
        }
        Ok(())
    }

    fn refresh_registration(&self, version: &str, size_kb: u32) -> io::Result<()> {
        // Values of a key that is open: if it is deleted meanwhile, this fails
        // and does not create it anew.
        let entry = self.registry.existing(UNINSTALL)?;
        let entry = entry.ok_or(io::ErrorKind::NotFound)?;
        entry.set_text(PCWSTR::null(), w!("DisplayVersion"), version)?;
        entry.set_number(PCWSTR::null(), w!("EstimatedSize"), size_kb)
    }

    fn unregister(&self) -> io::Result<()> {
        self.registry.delete_key(UNINSTALL)
    }

    fn save_registration(&self) -> io::Result<Option<Vec<RawValue>>> {
        self.registry.raw_values(UNINSTALL)
    }

    fn restore_registration(&self, saved: Option<&[RawValue]>) -> io::Result<()> {
        self.registry.restore_values(UNINSTALL, saved)
    }

    fn startup_entry(&self) -> io::Result<StartupEntry> {
        run_key::entry(&self.registry)
    }

    fn set_startup_entry(&self, entry: &StartupEntry) -> io::Result<()> {
        run_key::set_entry(&self.registry, entry)
    }

    fn save_startup(&self) -> io::Result<SavedStartup> {
        run_key::save(&self.registry)
    }

    fn restore_startup(&self, saved: &SavedStartup) -> io::Result<()> {
        run_key::restore(&self.registry, saved)
    }

    fn delete_file(&self, path: &Path) -> io::Result<()> {
        self.guard(path)?;
        unless_missing(fs::remove_file(path))
    }

    fn remove_empty_folder(&self, path: &Path) -> io::Result<bool> {
        self.guard(path)?;
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
            // Somebody keeps the folder elsewhere. Deleting this would not
            // delete that, only the way to it.
            Ok(folder) if !folder.is_dir() => return Ok(false),
            _ => {}
        }
        for attempt in 1.. {
            match fs::remove_dir(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => return Ok(false),
                Err(error) if is_in_use(&error) && attempt < ATTEMPTS => thread::sleep(PAUSE),
                // Windows says the same whether it is empty or not.
                Err(_) if fs::read_dir(path).is_ok_and(|mut it| it.next().is_some()) => {
                    return Ok(false);
                }
                result => {
                    result?;
                    break;
                }
            }
        }
        Ok(true)
    }

    fn sweep_asides(&self) -> io::Result<()> {
        for folder in self.folders.with_asides() {
            self.guard(folder)?;
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let is_ours = entry.file_name().to_str().is_some_and(is_aside)
                    && entry.file_type().is_ok_and(|it| it.is_file());
                if is_ours {
                    // One that still runs is left to the next setup.
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(())
    }
}

impl Placed for earrust_update::Placed {
    fn swap(self: Box<Self>) -> Result<Box<dyn Swapped>> {
        Ok(Box::new((*self).swap()?))
    }
}

impl Swapped for earrust_update::Swapped {
    fn commit(self: Box<Self>) {
        (*self).commit();
    }

    fn undo(self: Box<Self>) -> Result<()> {
        (*self).undo()
    }
}

#[cfg(test)]
mod tests;
