//! How far an installation or uninstallation has got.

/// What is being done. Some only happen in one of the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// Looks at what is there.
    Prepare,
    /// Copies the program to the disk and verifies the copy.
    Copy,
    /// Waits for a running EarRust to quit, for up to ten seconds.
    CloseApp,
    /// Puts the new program in the place of the old one.
    Replace,
    /// Creates or removes the shortcut in the start menu.
    Shortcut,
    /// Adds the program to the Windows list of installed programs.
    Register,
    /// Adjusts or removes "start with Windows".
    Startup,
    /// Removes what is not needed any more.
    CleanUp,
    /// Something has failed or was cancelled: puts everything back.
    Undo,
    /// Deletes the settings, if that is wanted.
    DeleteSettings,
    /// Takes the installed program away.
    RemoveProgram,
    /// Removes the program from the Windows list of installed programs.
    Unregister,
}

impl Step {
    /// Whether an installation can still be cancelled during this step. It is
    /// looked at once more after the first step that says no was reported, so
    /// that a click just before that counts.
    pub fn can_cancel(self) -> bool {
        matches!(self, Self::Prepare | Self::Copy | Self::CloseApp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub step: Step,
    /// How much of the whole is done, from 0 to 1. Never goes back; stays where
    /// it is during [`Step::Undo`].
    pub fraction: f32,
}

/// Passes on progress and knows what was passed on last.
pub(super) struct Reporter<'a> {
    report: &'a mut dyn FnMut(Progress),
    last: Progress,
}

impl<'a> Reporter<'a> {
    pub fn new(report: &'a mut dyn FnMut(Progress)) -> Self {
        let last = Progress {
            step: Step::Prepare,
            fraction: 0.0,
        };
        report(last);
        Self { report, last }
    }

    pub fn step(&self) -> Step {
        self.last.step
    }

    pub fn at(&mut self, step: Step, fraction: f32) {
        self.last = Progress {
            step,
            fraction: fraction.clamp(self.last.fraction, 1.0),
        };
        (self.report)(self.last);
    }

    pub fn undoing(&mut self) {
        self.at(Step::Undo, 0.0);
    }

    pub fn finished(&mut self) {
        self.at(self.last.step, 1.0);
    }
}
