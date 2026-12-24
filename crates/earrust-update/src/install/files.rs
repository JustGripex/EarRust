//! The file operations of an update.

use std::fmt::Debug;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::mem::offset_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::Duration;
use std::{io, thread};

use windows::Win32::Foundation::{ERROR_SHARING_VIOLATION, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_INFO_BY_HANDLE_CLASS, FILE_RENAME_INFO,
    FILE_RENAME_INFO_0, FILE_SHARE_DELETE, FILE_SHARE_READ, FileRenameInfo, FileRenameInfoEx,
    SetFileInformationByHandle,
};

/// `FILE_RENAME_FLAG_REPLACE_IF_EXISTS`, `.._POSIX_SEMANTICS` and
/// `.._IGNORE_READONLY_ATTRIBUTE`.
const REPLACE_POSIX_IGNORE_READONLY: u32 = 0x1 | 0x2 | 0x40;

const IN_USE_ATTEMPTS: u32 = 25;
const DENIED_ATTEMPTS: u32 = 100;
const RETRY_PAUSE: Duration = Duration::from_millis(20);

/// Everything an update changes on disk goes through here, one call per step,
/// so that tests can make each step fail.
pub(super) trait Files: Debug + Send + Sync {
    /// Creates a file that only the returned handle can write to.
    fn create(&self, path: &Path) -> io::Result<File>;
    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()>;
    /// Returns once the contents are on the disk.
    fn sync(&self, file: &File) -> io::Result<()>;
    /// Opens a file for reading and renaming. While it is open, nobody else
    /// can open it for writing, rename it or delete it.
    fn open_guarded(&self, path: &Path) -> io::Result<File>;
    fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Renames in one step; an existing file at `to` is replaced.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Like `rename`, for a file from `open_guarded`.
    fn rename_open(&self, file: &File, to: &Path) -> io::Result<()>;
    /// Like `rename_open`, but fails when there is something at `to`.
    fn move_open(&self, file: &File, to: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path) -> io::Result<()>;
    /// Creates one folder in an existing one.
    fn create_folder(&self, path: &Path) -> io::Result<()>;
    /// Deletes an empty folder; any other stays, and that is an error.
    fn remove_folder(&self, path: &Path) -> io::Result<()>;
}

/// The real file system.
#[derive(Debug)]
pub(super) struct Disk;

impl Files for Disk {
    fn create(&self, path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            // Deleting stays possible while the file is open, so that giving
            // up does not depend on who closes what first.
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            .open(path)
    }

    fn write(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        file.write_all(bytes)
    }

    fn sync(&self, file: &File) -> io::Result<()> {
        file.sync_all()
    }

    fn open_guarded(&self, path: &Path) -> io::Result<File> {
        while_in_use(|| {
            OpenOptions::new()
                .access_mode(GENERIC_READ.0 | DELETE.0)
                .share_mode(FILE_SHARE_READ.0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(path)
        })
    }

    fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::hard_link(from, to)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let file = while_in_use(|| open_for_rename(from))?;
        self.rename_open(&file, to)
    }

    fn rename_open(&self, file: &File, to: &Path) -> io::Result<()> {
        while_in_use(|| {
            // Only the first kind can replace a program that is running (and
            // has a second name). File systems that do not know it get the
            // second kind.
            rename_handle(
                file,
                to,
                FileRenameInfoEx,
                FILE_RENAME_INFO_0 {
                    Flags: REPLACE_POSIX_IGNORE_READONLY,
                },
            )
            .or_else(|_| {
                let replace = FILE_RENAME_INFO_0 { ReplaceIfExists: 1 };
                rename_handle(file, to, FileRenameInfo, replace)
            })
        })
    }

    fn move_open(&self, file: &File, to: &Path) -> io::Result<()> {
        let keep = FILE_RENAME_INFO_0 { ReplaceIfExists: 0 };
        while_in_use(|| rename_handle(file, to, FileRenameInfo, keep))
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn create_folder(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }

    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        fs::remove_dir(path)
    }
}

/// Whether this user may rename the file at `path`.
pub(super) fn is_renamable(path: &Path) -> bool {
    check_renamable(path).is_ok()
}

/// Fails with the reason why this user may not rename the file at `path`.
pub(super) fn check_renamable(path: &Path) -> io::Result<()> {
    while_in_use(|| open_for_rename(path)).map(drop)
}

/// Deletes a folder if there is nothing in it, and says whether it is gone. A
/// file that was deleted just now can keep its name for a moment, so that a
/// folder which is not empty is given half a second.
///
/// An error means that the folder is empty and cannot be deleted. Windows alone
/// does not say so: when a process works in the folder, the answer is "in use"
/// whether it is empty or not.
pub(super) fn remove_if_empty(files: &dyn Files, folder: &Path) -> io::Result<bool> {
    let removed = retry(
        IN_USE_ATTEMPTS,
        || files.remove_folder(folder),
        |error| is_not_empty(error) || is_in_use(error),
    );
    match removed {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) if is_certainly_empty(folder) => Err(error),
        Err(_) => Ok(false),
    }
}

fn is_certainly_empty(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
}

fn is_not_empty(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::DirectoryNotEmpty
}

fn is_in_use(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32)
}

fn open_for_rename(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(DELETE.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
}

/// Virus scanners and the search indexer open new files for a moment.
fn while_in_use<T>(attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry(IN_USE_ATTEMPTS, attempt, is_in_use)
}

/// Repeats a replacement for about two seconds as long as access is denied.
/// Windows says so when the program to be replaced is still running, which it
/// can be for a moment after its process has ended, and also when somebody just
/// has it open.
pub(super) fn while_denied<T>(attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry(DENIED_ATTEMPTS, attempt, |error| {
        error.kind() == io::ErrorKind::PermissionDenied
    })
}

/// Repeats `attempt` with short pauses as long as its error `may_pass`.
pub(super) fn retry<T>(
    attempts: u32,
    mut attempt: impl FnMut() -> io::Result<T>,
    may_pass: impl Fn(&io::Error) -> bool,
) -> io::Result<T> {
    for _ in 1..attempts {
        match attempt() {
            Err(error) if may_pass(&error) => thread::sleep(RETRY_PAUSE),
            result => return result,
        }
    }
    attempt()
}

fn rename_handle(
    file: &File,
    to: &Path,
    class: FILE_INFO_BY_HANDLE_CLASS,
    mode: FILE_RENAME_INFO_0,
) -> io::Result<()> {
    let name: Vec<u16> = to.as_os_str().encode_wide().collect();
    let name_offset = offset_of!(FILE_RENAME_INFO, FileName);
    // The structure ends in a terminated string of any length.
    let size = size_of::<FILE_RENAME_INFO>().max(name_offset + (name.len() + 1) * 2);
    let mut buffer = vec![0u64; size.div_ceil(size_of::<u64>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: the zeroed buffer is aligned for the structure and has room for
    // it and for the name with its terminator. The handle is open, and the
    // buffer outlives the call.
    unsafe {
        (*info).Anonymous = mode;
        (*info).FileNameLength = (name.len() * 2) as u32;
        let target = info.byte_add(name_offset).cast::<u16>();
        target.copy_from_nonoverlapping(name.as_ptr(), name.len());
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            class,
            info.cast(),
            size as u32,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::testing::{Folder, OLD, newer};

    #[test]
    fn both_kinds_of_rename_replace_a_file() {
        for (class, mode) in [
            (
                FileRenameInfoEx,
                FILE_RENAME_INFO_0 {
                    Flags: REPLACE_POSIX_IGNORE_READONLY,
                },
            ),
            (FileRenameInfo, FILE_RENAME_INFO_0 { ReplaceIfExists: 1 }),
        ] {
            let folder = Folder::new("rename");
            let from = folder.file("yeni sürüm", newer());
            let to = folder.file("ç.exe", OLD);
            let file = open_for_rename(&from).expect("open");
            rename_handle(&file, &to, class, mode).expect("renamed");
            drop(file);
            assert_eq!(folder.list(), ["ç.exe"]);
            assert_eq!(fs::read(&to).expect("readable"), newer());
        }
    }

    #[test]
    fn a_read_only_file_is_replaced_in_one_step() {
        let folder = Folder::new("rename-read-only");
        let from = folder.file("new", newer());
        let to = folder.file("a.exe", OLD);
        let mut permissions = fs::metadata(&to).expect("metadata").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&to, permissions).expect("read-only");
        Disk.rename(&from, &to).expect("renamed");
        assert_eq!(fs::read(&to).expect("readable"), newer());
    }
}
