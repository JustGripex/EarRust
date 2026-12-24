//! The computer, as far as a setup is concerned.

use std::any::Any;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use earrust_update::{Removed, Result, Version};

use super::layout::{Folders, Registration};
use super::startup::{SavedStartup, StartupEntry};
use crate::platform::registry::RawValue;

/// What there is at the path of a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    Missing,
    /// Something without a version that makes sense. It was read completely.
    Damaged,
    Version(Version),
}

/// Everything that a setup sees and changes. Each method is one step that can
/// fail by itself.
///
/// Nothing that is asked to go away has to be there: that is a success. If a
/// change of several parts fails in the middle, some of them may be changed;
/// the caller then sets everything to what it was.
pub trait System: Send + Sync {
    /// The version of this program, the one to be installed.
    fn own_version(&self) -> Version;

    /// Known from the start, so that this cannot fail.
    fn folders(&self) -> &Folders;

    /// Today in local time, as in `20261224`.
    fn today(&self) -> String;

    /// Keeps other setups away until the result is dropped. `None` if there is
    /// one already.
    fn lock(&self) -> io::Result<Option<Box<dyn Any>>>;

    /// Whether the user whose folders and registry these are is the one whose
    /// desktop this process sees. Not so if somebody else's password was entered
    /// for it, nor for an account of Windows itself, which nobody signs in with.
    /// `true` for anybody else if there is no desktop.
    fn is_users_desktop(&self) -> io::Result<bool>;

    // Paths.

    /// Whether two paths lead to the same place, however they are written: a
    /// folder further up can be a link. Neither has to exist.
    fn is_same_place(&self, a: &Path, b: &Path) -> bool;

    /// Whether the program or its folder is a link, see
    /// [`earrust_update::is_linked`]. Neither [`Self::place`] nor
    /// [`Self::remove_program`] touches one.
    fn is_linked(&self, exe: &Path) -> bool;

    // The program.

    /// What is at `exe`. The program is read but not run. An error means that
    /// nobody can tell, for example because it is in use or because the drive is
    /// not there ([`NotFound`](io::ErrorKind::NotFound)); that is not the same
    /// as [`Program::Missing`].
    fn program(&self, exe: &Path) -> io::Result<Program>;

    /// In bytes.
    fn program_size(&self, exe: &Path) -> io::Result<u64>;

    /// Puts a verified copy of this very program next to `target`, see
    /// [`earrust_update::place`]. `copied` is told how much is done, from 0
    /// to 1.
    fn place(&self, target: &Path, copied: &mut dyn FnMut(f32)) -> Result<Box<dyn Placed>>;

    /// Puts the old program back that a failed exchange has left at `backup`, see
    /// [`earrust_update::put_back`].
    fn put_back(&self, target: &Path, backup: &Path) -> Result<()>;

    /// Takes the installed program away and moves it to `aside`, a path outside
    /// its folder, see [`earrust_update::remove`]. Then deletes the folder if
    /// it is empty (`FolderRule::DeleteIfEmpty`), which is why `target` is only
    /// ever in a [folder of ours](super::layout::installed_exe). This process
    /// must not have that folder as its working directory; seeing to that is
    /// part of it. That there is no program any more is a success.
    fn remove_program(&self, target: &Path, aside: &Path) -> Result<Removed>;

    // Running copies.

    /// The copies of EarRust that show an icon in this Windows session,
    /// wherever they were started from.
    fn running(&self) -> io::Result<Vec<Box<dyn Running>>>;

    /// Starts a program without arguments, and without administrator rights
    /// even if this process has them.
    fn start(&self, exe: &Path) -> io::Result<()>;

    // The shortcut in the start menu.

    /// The program it leads to. `None` if there is no shortcut.
    fn shortcut_target(&self) -> io::Result<Option<PathBuf>>;

    /// The shortcut as it is, to be put back with [`Self::restore_shortcut`].
    fn shortcut_file(&self) -> io::Result<Option<Vec<u8>>>;

    /// Replaces one that is there.
    fn create_shortcut(&self, exe: &Path) -> io::Result<()>;

    /// `None` for no shortcut.
    fn restore_shortcut(&self, file: Option<&[u8]>) -> io::Result<()>;

    // The Windows list of installed programs.

    /// The entry of EarRust. Values that are missing or of another type are
    /// empty; `None` only if the whole entry is missing.
    fn registration(&self) -> io::Result<Option<Registration>>;

    /// Creates or replaces the entry, with all of [`Registration::values`].
    fn register(&self, registration: &Registration) -> io::Result<()>;

    /// Changes the version and the size in the entry. Fails if there is none:
    /// this must never create one, not even an incomplete one.
    fn refresh_registration(&self, version: &str, size_kb: u32) -> io::Result<()>;

    fn unregister(&self) -> io::Result<()>;

    /// The entry with everything in it, ours or not, to be put back with
    /// [`Self::restore_registration`]. `None` if there is none.
    fn save_registration(&self) -> io::Result<Option<Vec<RawValue>>>;

    /// Makes the entry exactly what it was.
    fn restore_registration(&self, saved: Option<&[RawValue]>) -> io::Result<()>;

    // "Start with Windows".

    fn startup_entry(&self) -> io::Result<StartupEntry>;

    /// Makes both parts exactly what they are in `entry`.
    fn set_startup_entry(&self, entry: &StartupEntry) -> io::Result<()>;

    /// The same two values, to be put back with [`Self::restore_startup`].
    fn save_startup(&self) -> io::Result<SavedStartup>;

    fn restore_startup(&self, saved: &SavedStartup) -> io::Result<()>;

    // Files.

    fn delete_file(&self, path: &Path) -> io::Result<()>;

    /// Leaves a folder alone that has something in it, and says `false`.
    fn remove_empty_folder(&self, path: &Path) -> io::Result<bool>;

    /// Deletes programs that have uninstalled themselves from [where they
    /// go](Folders::with_asides): [`is_aside`](super::layout::is_aside) and
    /// nothing else.
    fn sweep_asides(&self) -> io::Result<()>;
}

/// A verified copy next to its place, see [`earrust_update::Placed`]. Dropping
/// it deletes it. As long as it exists, the installed program cannot update
/// itself.
#[must_use = "nothing is installed until `swap`"]
pub trait Placed {
    fn swap(self: Box<Self>) -> Result<Box<dyn Swapped>>;
}

/// The new program is in place, see [`earrust_update::Swapped`]. Always ends with
/// one of the two; dropping it is an `undo` that nobody learns the result of.
#[must_use = "dropping this puts the old program back"]
pub trait Swapped {
    fn commit(self: Box<Self>);
    fn undo(self: Box<Self>) -> Result<()>;
}

/// A running copy of EarRust. It is this process and no other, even if its id
/// is given to another one after its end.
pub trait Running {
    /// `None` if this user may not know.
    fn exe(&self) -> Option<&Path>;

    /// Asks it to quit, the way its own menu does. Never ends it by force.
    fn ask_to_quit(&self) -> io::Result<()>;

    /// Waits for its end, but no longer than `time`. Whether it has ended, or at
    /// least its window is gone if this user may not know more.
    fn wait(&self, time: Duration) -> io::Result<bool>;
}
