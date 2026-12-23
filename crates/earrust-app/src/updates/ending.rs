//! What this process says when it ends. Usually nobody listens, but the
//! version before it does until it has ended itself: from the exit code it
//! learns whether this one was any good.

use std::cell::Cell;
use std::process;

use earrust_update::QUIT_BY_USER;

/// Belongs to the UI thread.
#[derive(Debug)]
pub struct Ending {
    has_started: Cell<bool>,
    /// Whether the version before this one is still around.
    is_watched: Cell<bool>,
    was_quit_on_trial: Cell<bool>,
}

impl Ending {
    /// `is_watched` if an old version waits for this one to come up.
    pub fn new(is_watched: bool) -> Self {
        Self {
            has_started: Cell::new(false),
            is_watched: Cell::new(is_watched),
            was_quit_on_trial: Cell::new(false),
        }
    }

    /// The app has been set up. Without this, the end is a failure.
    pub fn started(&self) {
        self.has_started.set(true);
    }

    pub fn predecessor_ended(&self) {
        self.is_watched.set(false);
    }

    /// The user has asked for the end. Whoever can do that has a version that
    /// works, however short it ran.
    pub fn quit_by_user(&self) {
        if self.is_watched.get() {
            self.was_quit_on_trial.set(true);
        }
    }

    pub fn code(&self) -> i32 {
        match (self.has_started.get(), self.was_quit_on_trial.get()) {
            (false, _) => 1,
            (true, true) => QUIT_BY_USER,
            (true, false) => 0,
        }
    }

    /// Ends the process, once the event loop has. Like returning from `main`,
    /// which however could only pass on codes up to 255.
    pub fn exit(&self) -> ! {
        process::exit(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_that_failed_is_a_failure_in_any_case() {
        for is_watched in [true, false] {
            assert_eq!(Ending::new(is_watched).code(), 1);
        }
    }

    #[test]
    fn only_a_predecessor_hears_that_the_user_quit() {
        let ending = Ending::new(true);
        ending.started();
        assert_eq!(ending.code(), 0, "an end that nobody asked for");
        ending.quit_by_user();
        assert_eq!(ending.code(), QUIT_BY_USER);

        let ending = Ending::new(true);
        ending.started();
        ending.predecessor_ended();
        ending.quit_by_user();
        assert_eq!(ending.code(), 0);

        let ending = Ending::new(false);
        ending.started();
        ending.quit_by_user();
        assert_eq!(ending.code(), 0);
    }

    #[test]
    fn what_was_said_stays_said() {
        let ending = Ending::new(true);
        ending.started();
        ending.quit_by_user();
        ending.predecessor_ended();
        assert_eq!(ending.code(), QUIT_BY_USER);
    }
}
