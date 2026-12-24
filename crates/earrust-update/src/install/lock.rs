//! Makes sure that one process at a time touches the update files.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;

use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_NONE,
};

use super::files::retry;
use super::names::Names;
use crate::{Error, Result};

const ATTEMPTS: u32 = 6;

/// Held until drop. The lock is the open handle and not the file: Windows
/// closes it with the process, whatever happened to that, and a file that
/// survived a power loss is simply opened again.
#[derive(Debug)]
pub(super) struct Lock {
    _file: File,
}

impl Lock {
    pub fn acquire(names: &Names) -> Result<Self> {
        let open = || {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(FILE_SHARE_NONE.0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(&names.lock)
        };
        // `can_install` holds it for an instant, and a file that is just being
        // deleted answers with "access denied".
        match retry(ATTEMPTS, open, |error| is_held(error) || is_denied(error)) {
            Ok(file) => Ok(Self { _file: file }),
            Err(error) if is_held(&error) => Err(Error::Busy),
            Err(error) if is_denied(&error) => Err(Error::NotWritable),
            Err(error) => Err(error.into()),
        }
    }
}

fn is_held(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32)
}

pub(super) fn is_denied(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    )
}
