//! A sandbox in which the last step of an installation fails.

use super::*;

/// Fails to set the startup entry, once, and only after having done it.
pub struct Late<'a> {
    system: &'a Windows,
    has_failed: std::sync::atomic::AtomicBool,
}

impl<'a> Late<'a> {
    pub fn new(system: &'a Windows) -> Self {
        Self {
            system,
            has_failed: false.into(),
        }
    }
}

impl System for Late<'_> {
    fn set_startup_entry(&self, entry: &StartupEntry) -> io::Result<()> {
        self.system.set_startup_entry(entry)?;
        if self
            .has_failed
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(1392))
        }
    }

    // Everything else as it is.

    fn own_version(&self) -> Version {
        self.system.own_version()
    }
    fn folders(&self) -> &Folders {
        self.system.folders()
    }
    fn today(&self) -> String {
        self.system.today()
    }
    fn lock(&self) -> io::Result<Option<Box<dyn Any>>> {
        self.system.lock()
    }
    fn is_users_desktop(&self) -> io::Result<bool> {
        self.system.is_users_desktop()
    }
    fn is_same_place(&self, a: &Path, b: &Path) -> bool {
        self.system.is_same_place(a, b)
    }
    fn is_linked(&self, exe: &Path) -> bool {
        self.system.is_linked(exe)
    }
    fn program(&self, exe: &Path) -> io::Result<Program> {
        self.system.program(exe)
    }
    fn program_size(&self, exe: &Path) -> io::Result<u64> {
        self.system.program_size(exe)
    }
    fn place(&self, target: &Path, copied: &mut dyn FnMut(f32)) -> Result<Box<dyn Placed>> {
        self.system.place(target, copied)
    }
    fn put_back(&self, target: &Path, backup: &Path) -> Result<()> {
        self.system.put_back(target, backup)
    }
    fn remove_program(&self, target: &Path, aside: &Path) -> Result<Removed> {
        self.system.remove_program(target, aside)
    }
    fn running(&self) -> io::Result<Vec<Box<dyn Running>>> {
        self.system.running()
    }
    fn start(&self, exe: &Path) -> io::Result<()> {
        self.system.start(exe)
    }
    fn shortcut_target(&self) -> io::Result<Option<PathBuf>> {
        self.system.shortcut_target()
    }
    fn shortcut_file(&self) -> io::Result<Option<Vec<u8>>> {
        self.system.shortcut_file()
    }
    fn create_shortcut(&self, exe: &Path) -> io::Result<()> {
        self.system.create_shortcut(exe)
    }
    fn restore_shortcut(&self, file: Option<&[u8]>) -> io::Result<()> {
        self.system.restore_shortcut(file)
    }
    fn registration(&self) -> io::Result<Option<Registration>> {
        self.system.registration()
    }
    fn register(&self, registration: &Registration) -> io::Result<()> {
        self.system.register(registration)
    }
    fn refresh_registration(&self, version: &str, size_kb: u32) -> io::Result<()> {
        self.system.refresh_registration(version, size_kb)
    }
    fn unregister(&self) -> io::Result<()> {
        self.system.unregister()
    }
    fn save_registration(&self) -> io::Result<Option<Vec<RawValue>>> {
        self.system.save_registration()
    }
    fn restore_registration(&self, saved: Option<&[RawValue]>) -> io::Result<()> {
        self.system.restore_registration(saved)
    }
    fn save_startup(&self) -> io::Result<SavedStartup> {
        self.system.save_startup()
    }
    fn restore_startup(&self, saved: &SavedStartup) -> io::Result<()> {
        self.system.restore_startup(saved)
    }
    fn startup_entry(&self) -> io::Result<StartupEntry> {
        self.system.startup_entry()
    }
    fn delete_file(&self, path: &Path) -> io::Result<()> {
        self.system.delete_file(path)
    }
    fn remove_empty_folder(&self, path: &Path) -> io::Result<bool> {
        self.system.remove_empty_folder(path)
    }
    fn sweep_asides(&self) -> io::Result<()> {
        self.system.sweep_asides()
    }
}
