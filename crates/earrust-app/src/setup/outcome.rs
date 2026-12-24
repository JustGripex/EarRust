//! How it ended: what a window shows and what the process says at its end.

use std::io;
use std::path::PathBuf;

use earrust_update::{Error, Version};
use windows::Win32::Foundation::{
    ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL, ERROR_WRITE_PROTECT, WIN32_ERROR,
};

use super::progress::Step;

/// What the process ends with. Scripts and package managers rely on these
/// numbers, so they never change. Those above 1 are what Windows and its own
/// installer use for the same.
pub mod exit_code {
    /// Also when there was nothing to uninstall.
    pub const DONE: i32 = 0;
    pub const FAILED: i32 = 1;
    /// `ERROR_CANCELLED`: by the user.
    pub const CANCELLED: i32 = 1223;
    /// `ERROR_INSTALL_ALREADY_RUNNING`: another setup or an update is running.
    pub const BUSY: i32 = 1618;
    /// `ERROR_PRODUCT_VERSION`: a newer version is installed.
    pub const NEWER_INSTALLED: i32 = 1638;
}

/// Why something was not done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Cancelled,
    /// A higher version is installed. Going back means uninstalling it first.
    NewerInstalled(Version),
    /// Another setup is running, or the installed copy is updating itself and
    /// could not be stopped for it.
    Busy,
    /// A running EarRust was asked to quit and has not. Trying again makes
    /// sense, for example after the user has quit it.
    StillRunning,
    /// The program or its folder is a link to another place. Nothing was touched,
    /// because replacing or deleting it would only do that to the link; moving
    /// the folder back to where it was helps.
    Linked,
    /// This user may not change something there.
    NotWritable,
    DiskFull,
    /// The setup runs with the account of somebody else than the one who is
    /// signed in, which happens when an administrator enters their password. It
    /// would set the program up for that account. Nothing was touched; starting
    /// it without "Run as administrator" helps.
    OtherUser,
    /// Anything else. The message is for logs: Windows words it in its own
    /// language.
    Other {
        /// The Windows error code, if there is one.
        code: Option<i32>,
        message: String,
    },
}

impl From<io::Error> for Reason {
    fn from(error: io::Error) -> Self {
        let code = error.raw_os_error().map(plain_code);
        let is = |known: WIN32_ERROR| code == Some(known.0 as i32);
        let kind = code.map_or(error.kind(), |code| {
            io::Error::from_raw_os_error(code).kind()
        });
        if is(ERROR_DISK_FULL) || is(ERROR_HANDLE_DISK_FULL) || kind == io::ErrorKind::StorageFull {
            Self::DiskFull
        } else if is(ERROR_WRITE_PROTECT)
            || matches!(
                kind,
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
            )
        {
            Self::NotWritable
        } else {
            Self::Other {
                code,
                message: error.to_string(),
            }
        }
    }
}

impl From<Error> for Reason {
    fn from(error: Error) -> Self {
        match error {
            Error::Io(error) => error.into(),
            Error::NotWritable => Self::NotWritable,
            Error::Busy => Self::Busy,
            Error::Cancelled => Self::Cancelled,
            other => Self::Other {
                code: None,
                message: other.to_string(),
            },
        }
    }
}

/// COM wraps the codes of Windows in its own.
fn plain_code(code: i32) -> i32 {
    const FROM_WINDOWS: u32 = 0x8007_0000;
    let bits = code as u32;
    if bits & 0xffff_0000 == FROM_WINDOWS {
        (bits & 0xffff) as i32
    } else {
        code
    }
}

/// An installation that did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub reason: Reason,
    /// During which step.
    pub step: Step,
    pub recovery: Recovery,
}

/// Whether everything could be put back after a failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// Everything is as it was before, and a copy that was running does so
    /// again.
    Complete,
    /// Something is not. Installing again is the way to repair it.
    Incomplete {
        /// Where the old program is, if that could not be put back in its place
        /// and there is none there now.
        backup: Option<PathBuf>,
    },
}

impl Recovery {
    /// Notes that something could not be put back.
    pub(super) fn fail(&mut self, error: Error) {
        let found = match error {
            Error::RollbackFailed { backup } => Some(backup),
            _ => None,
        };
        let known = match self {
            Self::Complete => None,
            Self::Incomplete { backup } => backup.take(),
        };
        *self = Self::Incomplete {
            backup: known.or(found),
        };
    }
}

impl Failure {
    pub fn is_undone(&self) -> bool {
        self.recovery == Recovery::Complete
    }

    pub fn exit_code(&self) -> i32 {
        self.reason.exit_code()
    }
}

impl Reason {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Cancelled => exit_code::CANCELLED,
            Self::Busy => exit_code::BUSY,
            Self::NewerInstalled(_) => exit_code::NEWER_INSTALLED,
            Self::StillRunning
            | Self::Linked
            | Self::NotWritable
            | Self::DiskFull
            | Self::OtherUser
            | Self::Other { .. } => exit_code::FAILED,
        }
    }
}

/// How an uninstallation ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UninstallOutcome {
    Done,
    /// Some of it is still there; never empty. If [`Left::Program`] is among
    /// it, EarRust is still installed with everything that belongs to it, and
    /// uninstalling can be repeated. Otherwise it is gone apart from that.
    Incomplete(Vec<Left>),
    /// Windows does not list EarRust, and it is not in the usual place either.
    /// Nothing was touched; a portable copy is not an installed one.
    NotInstalled,
    /// Another setup is running. Nothing was touched.
    Busy,
}

/// Something that an uninstallation could not remove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Left {
    /// The program itself. Then nothing else was removed either: it still has
    /// its shortcut, its settings and its entry in Windows, from where
    /// uninstalling can be started again.
    ///
    /// If it had to quit for this, it was started again, unless
    /// [`Left::NotRestarted`] says otherwise. That is not tried together with
    /// [`Left::Running`]: another copy goes on running, or may do so.
    Program(Reason),
    /// Only together with the one before: it had quit for this, and could not
    /// be started again.
    NotRestarted(Reason),
    /// It is still running, although its file is gone, until the user quits it
    /// or signs out. Or it may be: a copy runs that says nothing about itself.
    Running,
    /// "Start with Windows".
    Startup(Reason),
    /// The shortcut in the start menu.
    Shortcut(Reason),
    /// The settings, although they were to be deleted.
    Settings(Reason),
    /// Files of ours next to the program that are in use, such as a previous
    /// version that still runs. They can be deleted once it does not.
    FilesInUse(Vec<PathBuf>),
    /// The folder of the program, because the user has files in it. Nobody but
    /// they may delete those.
    FolderWithFiles(PathBuf),
    /// The folder of the program. It is empty but in use.
    EmptyFolder(PathBuf),
    /// Only the entry in the Windows list of installed programs.
    Registration(Reason),
    /// The folder that the entry in Windows named. No setup creates one like
    /// this, so nothing in it was touched, and a shortcut to a program in it is
    /// still there. Only the entry is gone, and the program in the usual place
    /// if there was one.
    ForeignFolder(PathBuf),
}

impl UninstallOutcome {
    /// Whether there is no installed copy any more.
    #[cfg(test)]
    pub fn is_gone(&self) -> bool {
        match self {
            Self::Done | Self::NotInstalled => true,
            Self::Incomplete(left) => !left.iter().any(|it| matches!(it, Left::Program(_))),
            Self::Busy => false,
        }
    }

    /// A success as soon as Windows does not list the program any more, even if
    /// a file stayed behind.
    pub fn exit_code(&self) -> i32 {
        let failure = |left: &Left| match left {
            Left::Program(reason) | Left::Registration(reason) => Some(reason.exit_code()),
            _ => None,
        };
        match self {
            Self::Done | Self::NotInstalled => exit_code::DONE,
            Self::Incomplete(left) => left.iter().find_map(failure).unwrap_or(exit_code::DONE),
            Self::Busy => exit_code::BUSY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(code: i32) -> Reason {
        io::Error::from_raw_os_error(code).into()
    }

    #[test]
    fn errors_of_windows_have_their_reason() {
        for full in [112, 39, 0x8007_0070_u32 as i32] {
            assert_eq!(os(full), Reason::DiskFull, "{full}");
        }
        for denied in [5, 19, 0x8007_0005_u32 as i32] {
            assert_eq!(os(denied), Reason::NotWritable, "{denied}");
        }
        for (code, plain) in [(1392, 1392), (0x8007_0570_u32 as i32, 1392)] {
            assert!(matches!(os(code), Reason::Other { code: Some(it), .. } if it == plain));
        }
        // An error of COM itself.
        let com = 0x8004_0154_u32 as i32;
        assert!(matches!(os(com), Reason::Other { code: Some(it), .. } if it == com));
        let without = Reason::from(io::Error::other("test"));
        assert!(matches!(without, Reason::Other { code: None, .. }));
    }

    #[test]
    fn errors_of_the_updater_have_their_reason() {
        let full = Error::Io(io::Error::from_raw_os_error(112));
        assert_eq!(Reason::from(full), Reason::DiskFull);
        assert_eq!(Reason::from(Error::NotWritable), Reason::NotWritable);
        assert_eq!(Reason::from(Error::Busy), Reason::Busy);
        assert!(matches!(
            Reason::from(Error::DigestMismatch),
            Reason::Other { code: None, .. }
        ));
    }

    #[test]
    fn each_failed_installation_has_its_exit_code() {
        for (reason, code) in [
            (Reason::Cancelled, 1223),
            (Reason::Busy, 1618),
            (Reason::NewerInstalled(Version::new(9, 0, 0)), 1638),
            (Reason::StillRunning, 1),
            (Reason::Linked, 1),
            (Reason::NotWritable, 1),
            (Reason::DiskFull, 1),
            (Reason::OtherUser, 1),
            (os(1392), 1),
        ] {
            let failure = Failure {
                reason,
                step: Step::Copy,
                recovery: Recovery::Complete,
            };
            assert_eq!(failure.exit_code(), code, "{failure:?}");
        }
    }

    #[test]
    fn each_uninstallation_has_its_exit_code() {
        let incomplete = |left: &[Left]| UninstallOutcome::Incomplete(left.to_vec());
        for (outcome, code, is_gone) in [
            (UninstallOutcome::Done, 0, true),
            (UninstallOutcome::NotInstalled, 0, true),
            (UninstallOutcome::Busy, 1618, false),
            (incomplete(&[Left::Running]), 0, true),
            (incomplete(&[Left::Shortcut(Reason::NotWritable)]), 0, true),
            (incomplete(&[Left::Registration(os(1392))]), 1, true),
            (incomplete(&[Left::ForeignFolder("C:\\".into())]), 0, true),
            (
                incomplete(&[Left::Running, Left::Program(Reason::NotWritable)]),
                1,
                false,
            ),
            (
                incomplete(&[Left::Program(Reason::Busy), Left::NotRestarted(os(2))]),
                1618,
                false,
            ),
            // The program was updating itself.
            (incomplete(&[Left::Program(Reason::Busy)]), 1618, false),
        ] {
            assert_eq!(outcome.exit_code(), code, "{outcome:?}");
            assert_eq!(outcome.is_gone(), is_gone, "{outcome:?}");
        }
    }
}
