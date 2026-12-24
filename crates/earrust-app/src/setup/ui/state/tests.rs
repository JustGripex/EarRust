use std::path::Path;

use super::super::super::exit_code;
use super::*;

const EXE: &str = r"C:\Programs\EarRust\earrust.exe";

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn situation(plan: Plan, starts_with_windows: StartsWithWindows) -> Situation {
    Situation {
        plan,
        version: Version::new(2, 0, 0),
        exe: EXE.into(),
        starts_with_windows,
        is_running: false,
    }
}

/// Whatever became of a copy that was running.
fn installed_and(restart: Option<Result<(), Reason>>) -> Outcome {
    Outcome::Install(Ok(Success {
        installed: Installed {
            exe: EXE.into(),
            version: Version::new(2, 0, 0),
            was_running: restart.is_some(),
            starts_with_windows: true,
        },
        restart,
    }))
}

fn installed() -> Outcome {
    installed_and(None)
}

fn failure(reason: Reason) -> Failure {
    Failure {
        reason,
        step: Step::Copy,
        recovery: Recovery::Complete,
    }
}

fn not_removed(reason: Reason) -> Screen {
    Screen::NotRemoved(Kept {
        reason: Some(reason),
        not_restarted: None,
    })
}

fn incomplete(left: &[Left]) -> Outcome {
    Outcome::Uninstall(UninstallOutcome::Incomplete(left.to_vec()))
}

/// A machine with a clock of its own, which only goes when it is told to.
struct Bench {
    machine: Machine,
    now: Instant,
}

impl Bench {
    fn new(mode: Mode) -> Self {
        let now = Instant::now();
        let mut machine = Machine::new(mode, Version::new(2, 0, 0), now);
        machine.hold_work(HOLD);
        Self { machine, now }
    }

    fn install(plan: Plan) -> Self {
        let mut bench = Self::new(Mode::Install);
        let found = situation(plan, StartsWithWindows::No);
        bench.machine.found(Found::Situation(found), bench.now);
        bench
    }

    /// Already going on.
    fn installing() -> Self {
        let mut bench = Self::install(Plan::Fresh);
        bench.start(Action::Install);
        bench
    }

    fn uninstall() -> Self {
        let mut bench = Self::new(Mode::Uninstall);
        let installation = Installation {
            exe: EXE.into(),
            version: None,
        };
        let found = Found::Installation(Ok(Some(installation)));
        bench.machine.found(found, bench.now);
        bench
    }

    fn uninstalling() -> Self {
        let mut bench = Self::uninstall();
        assert!(matches!(
            bench.press(Action::Uninstall),
            Some(Command::Uninstall(_))
        ));
        bench
    }

    fn press(&mut self, action: Action) -> Option<Command> {
        self.machine.press(action, self.now)
    }

    fn escape(&mut self) -> Option<Command> {
        self.machine.escape(self.now)
    }

    fn start(&mut self, action: Action) -> (InstallOptions, Cancel) {
        match self.press(action) {
            Some(Command::Install(options, cancel)) => (options, cancel),
            other => panic!("{action:?} led to {other:?}"),
        }
    }

    fn at(&mut self, step: Step, fraction: f32) {
        self.machine.progress(Progress { step, fraction });
    }

    fn wait(&mut self, time: Duration) {
        self.now += time;
    }

    /// Ends the work after more than enough time.
    fn end(&mut self, outcome: Outcome) -> Option<Command> {
        self.wait(ms(2000));
        let command = self.machine.finished(outcome, self.now);
        self.wait(ms(2000));
        command
    }

    fn fail(&mut self, reason: Reason) -> Option<Command> {
        self.end(Outcome::Install(Err(failure(reason))))
    }

    fn screen(&self) -> &Screen {
        self.machine.screen()
    }

    fn is_installed(&self) -> bool {
        matches!(self.screen(), Screen::Installed { .. })
    }

    fn code(&self) -> i32 {
        self.machine.exit_code()
    }
}

fn is_close(command: Option<Command>) -> bool {
    matches!(command, Some(Command::Close))
}

#[test]
fn what_is_found_decides_about_the_first_screen() {
    let from = Version::new(1, 0, 0);
    for plan in [Plan::Fresh, Plan::Update { from }, Plan::Reinstall] {
        let bench = Bench::install(plan);
        assert_eq!(*bench.screen(), Screen::Ready);
        assert_eq!(bench.code(), exit_code::CANCELLED);
    }
    let newer = Version::new(3, 0, 0);
    let bench = Bench::install(Plan::Refuse {
        installed: newer.clone(),
    });
    assert_eq!(*bench.screen(), Screen::Refused(newer));
    assert_eq!(bench.code(), exit_code::NEWER_INSTALLED);

    let bench = Bench::uninstall();
    assert!(matches!(bench.screen(), Screen::Confirm(_)));
    assert_eq!(bench.code(), exit_code::CANCELLED);
    let mut bench = Bench::new(Mode::Uninstall);
    let nothing = Found::Installation(Ok(None));
    bench.machine.found(nothing, bench.now);
    assert_eq!(*bench.screen(), Screen::NotInstalled);
    assert_eq!(bench.code(), exit_code::DONE);
    let mut bench = Bench::new(Mode::Uninstall);
    let error = io::Error::from_raw_os_error(5);
    bench
        .machine
        .found(Found::Installation(Err(error)), bench.now);
    assert_eq!(*bench.screen(), Screen::Rejected(Reason::NotWritable));
    assert_eq!(bench.code(), exit_code::FAILED);
}

#[test]
fn only_a_first_installation_asks_about_starting_with_windows() {
    use StartsWithWindows::{No, SwitchedOff, Yes};
    let from = Version::new(1, 0, 0);
    for (plan, starts, asked) in [
        (Plan::Fresh, No, Some(true)),
        (Plan::Fresh, SwitchedOff, Some(false)),
        (Plan::Fresh, Yes, None),
        (Plan::Update { from }, No, None),
        (Plan::Reinstall, SwitchedOff, None),
    ] {
        let mut bench = Bench::new(Mode::Install);
        let found = Found::Situation(situation(plan.clone(), starts));
        bench.machine.found(found, bench.now);
        assert_eq!(bench.machine.autostart(), asked, "{plan:?} {starts:?}");
        let (options, _) = bench.start(Action::Install);
        assert_eq!(options.autostart, asked == Some(true));
    }
}

#[test]
fn the_switches_are_passed_on_and_stay_for_another_try() {
    let mut bench = Bench::install(Plan::Fresh);
    bench.machine.toggle_autostart();
    assert!(!bench.start(Action::Install).0.autostart);
    // Not any more.
    bench.machine.toggle_autostart();
    bench.fail(Reason::DiskFull);
    assert!(!bench.start(Action::Retry).0.autostart);

    let mut bench = Bench::uninstall();
    assert!(!bench.machine.delete_settings(), "only if asked for");
    bench.machine.toggle_delete_settings();
    for action in [Action::Uninstall, Action::Retry] {
        match bench.press(action) {
            Some(Command::Uninstall(options)) => assert!(options.delete_settings),
            other => panic!("{other:?}"),
        }
        bench.end(Outcome::Uninstall(UninstallOutcome::Busy));
    }
}

#[test]
fn an_installation_goes_through_to_opening_the_program() {
    let mut bench = Bench::installing();
    assert!(matches!(bench.screen(), Screen::Installing(_)));
    bench.at(Step::Replace, 0.6);
    assert!(bench.end(installed()).is_none());
    assert!(bench.is_installed());
    assert_eq!(bench.code(), exit_code::DONE);
    match bench.press(Action::Open) {
        Some(Command::Open(exe)) => assert_eq!(exe, Path::new(EXE)),
        other => panic!("{other:?}"),
    }
    assert!(bench.press(Action::Open).is_none(), "once is enough");
    assert!(bench.machine.leave().is_none(), "it is being started");
    assert!(is_close(bench.machine.opened(Ok(()))));
    assert_eq!(bench.code(), exit_code::DONE);
}

#[test]
fn a_program_that_cannot_be_opened_is_not_a_reason_to_close() {
    let mut bench = Bench::install(Plan::Refuse {
        installed: Version::new(3, 0, 0),
    });
    assert!(matches!(bench.press(Action::Open), Some(Command::Open(_))));
    assert!(bench.machine.opened(Err(Reason::NotWritable)).is_none());
    assert_eq!(bench.machine.problem(), Some(&Reason::NotWritable));
    assert!(matches!(bench.press(Action::Open), Some(Command::Open(_))));
    assert_eq!(bench.machine.problem(), None);
    bench.machine.opened(Err(Reason::NotWritable));
    assert!(is_close(bench.press(Action::Close)));
    assert_eq!(bench.code(), exit_code::NEWER_INSTALLED);
}

#[test]
fn the_exit_code_is_that_of_the_last_attempt() {
    for (reason, code) in [
        (Reason::Busy, exit_code::BUSY),
        (Reason::DiskFull, exit_code::FAILED),
        (Reason::StillRunning, exit_code::FAILED),
        (Reason::Cancelled, exit_code::CANCELLED),
    ] {
        let mut bench = Bench::installing();
        bench.fail(reason.clone());
        assert_eq!(bench.code(), code, "{reason:?}");
    }
    let mut bench = Bench::installing();
    bench.fail(Reason::Busy);
    bench.start(Action::Retry);
    bench.end(installed());
    assert_eq!(bench.code(), exit_code::DONE);

    let left = || vec![Left::Running];
    for (outcome, screen) in [
        (UninstallOutcome::Done, Screen::Removed(None)),
        (
            UninstallOutcome::Incomplete(left()),
            Screen::Incomplete(left()),
        ),
        (UninstallOutcome::NotInstalled, Screen::NotInstalled),
        (UninstallOutcome::Busy, Screen::Busy),
    ] {
        let mut bench = Bench::uninstalling();
        bench.end(Outcome::Uninstall(outcome.clone()));
        assert_eq!(*bench.screen(), screen);
        assert_eq!(bench.code(), outcome.exit_code());
    }
}

#[test]
fn a_newer_version_that_comes_in_between_is_refused_as_well() {
    let mut bench = Bench::installing();
    let newer = Version::new(3, 0, 0);
    bench.fail(Reason::NewerInstalled(newer.clone()));
    assert_eq!(*bench.screen(), Screen::Refused(newer));
    assert_eq!(bench.code(), exit_code::NEWER_INSTALLED);
}

#[test]
fn cancelling_leads_back_to_the_beginning() {
    let mut bench = Bench::install(Plan::Fresh);
    let (_, cancel) = bench.start(Action::Install);
    bench.at(Step::Copy, 0.2);
    bench.wait(SETTLE);
    assert!(bench.machine.shows_cancel(bench.now) && bench.machine.can_cancel());
    assert!(bench.press(Action::Cancel).is_none());
    assert!(cancel.is_cancelled());
    assert!(!bench.machine.can_cancel(), "it has been");
    assert!(bench.machine.shows_cancel(bench.now), "but it stays there");
    bench.at(Step::Undo, 0.2);
    assert!(!bench.machine.shows_cancel(bench.now));
    assert!(bench.fail(Reason::Cancelled).is_none());
    assert_eq!(*bench.screen(), Screen::Ready);
    assert_eq!(bench.code(), exit_code::CANCELLED);
    // The next one is not cancelled before it has begun.
    let (_, fresh) = bench.start(Action::Install);
    assert!(!fresh.is_cancelled());
}

#[test]
fn another_try_has_a_cancel_of_its_own() {
    let mut bench = Bench::install(Plan::Fresh);
    let (_, first) = bench.start(Action::Install);
    bench.wait(SETTLE);
    bench.press(Action::Cancel);
    // It failed before anybody looked at that.
    bench.fail(Reason::DiskFull);
    let (_, second) = bench.start(Action::Retry);
    assert!(first.is_cancelled() && !second.is_cancelled());
    assert!(bench.machine.can_cancel());
}

#[test]
fn a_click_that_comes_too_late_ends_in_a_success() {
    let mut bench = Bench::install(Plan::Fresh);
    let (_, cancel) = bench.start(Action::Install);
    bench.at(Step::Copy, 0.4);
    bench.wait(SETTLE);
    bench.press(Action::Cancel);
    bench.at(Step::Replace, 0.5);
    assert!(cancel.is_cancelled());
    bench.end(installed());
    assert!(bench.is_installed());
    assert_eq!(bench.code(), exit_code::DONE);

    // After the last moment, there is nothing to click.
    let (_, cancel) = {
        let mut bench = Bench::install(Plan::Fresh);
        let started = bench.start(Action::Install);
        bench.wait(SETTLE);
        bench.at(Step::Replace, 0.5);
        assert!(!bench.machine.shows_cancel(bench.now));
        bench.press(Action::Cancel);
        assert!(bench.escape().is_none());
        started
    };
    assert!(!cancel.is_cancelled());
}

#[test]
fn a_cancelled_installation_that_could_not_be_undone_says_so() {
    let mut bench = Bench::installing();
    let failure = Failure {
        recovery: Recovery::Incomplete { backup: None },
        ..failure(Reason::Cancelled)
    };
    bench.end(Outcome::Install(Err(failure.clone())));
    assert_eq!(*bench.screen(), Screen::InstallFailed(failure));
}

#[test]
fn the_window_never_goes_while_something_is_being_changed() {
    let mut bench = Bench::install(Plan::Fresh);
    let (_, cancel) = bench.start(Action::Install);
    assert!(bench.machine.leave().is_none());
    assert!(cancel.is_cancelled());
    assert!(
        bench.machine.leave().is_none(),
        "not on the second try either"
    );
    // But as soon as everything is as it was.
    assert!(is_close(bench.fail(Reason::Cancelled)));
    assert_eq!(bench.code(), exit_code::CANCELLED);

    // First cancelled, then closed.
    let mut bench = Bench::installing();
    bench.wait(SETTLE);
    bench.escape();
    assert!(bench.machine.leave().is_none());
    assert!(is_close(bench.fail(Reason::Cancelled)));

    // Something else went wrong: that has to be seen.
    let mut bench = Bench::installing();
    bench.machine.leave();
    assert!(bench.fail(Reason::DiskFull).is_none());
    assert!(matches!(bench.screen(), Screen::InstallFailed(_)));

    for step in [Step::Replace, Step::Register, Step::Undo] {
        let mut bench = Bench::installing();
        bench.at(step, 0.5);
        bench.wait(SETTLE);
        assert!(bench.machine.leave().is_none());
        assert!(bench.escape().is_none());
        assert!(bench.end(installed()).is_none());
    }
    let mut bench = Bench::uninstalling();
    bench.wait(SETTLE);
    assert!(bench.machine.leave().is_none());
    assert!(bench.escape().is_none());
    assert!(!bench.machine.can_cancel());
    assert!(!bench.machine.shows_cancel(bench.now + ms(5000)));
}

#[test]
fn escape_cancels_first_and_closes_otherwise() {
    assert!(is_close(Bench::install(Plan::Fresh).escape()));
    assert!(is_close(Bench::uninstall().escape()));
    let mut bench = Bench::install(Plan::Fresh);
    let (_, cancel) = bench.start(Action::Install);
    bench.wait(SETTLE);
    assert!(bench.escape().is_none());
    assert!(cancel.is_cancelled());
    assert!(bench.fail(Reason::Cancelled).is_none(), "it only cancels");
    assert_eq!(*bench.screen(), Screen::Ready);
}

#[test]
fn escape_does_not_close_what_nobody_has_seen() {
    let mut bench = Bench::install(Plan::Fresh);
    let (_, cancel) = bench.start(Action::Install);
    assert!(bench.escape().is_none());
    assert!(!cancel.is_cancelled(), "no more than a button would");
    bench.machine.hold_work(Duration::ZERO);
    let outcome = Outcome::Install(Err(failure(Reason::DiskFull)));
    bench.machine.finished(outcome, bench.now);
    bench.wait(SETTLE - ms(1));
    assert!(bench.escape().is_none());
    bench.wait(ms(1));
    assert!(is_close(bench.escape()));
}

#[test]
fn a_double_click_on_trying_again_does_not_answer_the_question() {
    for (mode, action) in [
        (Mode::Install, Action::Install),
        (Mode::Uninstall, Action::Uninstall),
    ] {
        let mut bench = Bench::new(mode);
        let found = Found::Nothing(Reason::NotWritable);
        bench.machine.found(found, bench.now);
        // Only this one is there from the start.
        assert!(matches!(bench.press(Action::Retry), Some(Command::Look)));
        bench.wait(ms(20));
        let found = match mode {
            Mode::Install => Found::Situation(situation(Plan::Fresh, StartsWithWindows::No)),
            Mode::Uninstall => Found::Installation(Ok(Some(Installation {
                exe: EXE.into(),
                version: None,
            }))),
        };
        bench.machine.found(found, bench.now);
        assert!(bench.press(action).is_none(), "{action:?}");
        assert!(bench.escape().is_none());
        assert!(!bench.machine.is_working());
        bench.wait(SETTLE);
        assert!(bench.press(action).is_some(), "{action:?}");
    }
}

#[test]
fn a_copy_that_was_running_does_so_again() {
    let mut bench = Bench::installing();
    bench.end(installed_and(Some(Ok(()))));
    let is_running = |bench: &Bench| {
        matches!(
            bench.screen(),
            Screen::Installed {
                is_running: true,
                ..
            }
        )
    };
    assert!(is_running(&bench));
    assert!(bench.press(Action::Open).is_none(), "never a second one");
    assert!(is_close(bench.press(Action::Close)));
    assert_eq!(bench.code(), exit_code::DONE);

    let mut bench = Bench::installing();
    bench.end(installed_and(Some(Err(Reason::NotWritable))));
    assert!(bench.is_installed() && !is_running(&bench));
    assert_eq!(bench.machine.problem(), Some(&Reason::NotWritable));
    assert_eq!(bench.code(), exit_code::DONE, "it is installed");
    assert!(matches!(bench.press(Action::Open), Some(Command::Open(_))));
    assert!(is_close(bench.machine.opened(Ok(()))));
}

#[test]
fn what_could_not_be_undone_is_shown_until_it_is_repaired() {
    let broken = |reason, backup: Option<&str>| Failure {
        recovery: Recovery::Incomplete {
            backup: backup.map(Into::into),
        },
        ..failure(reason)
    };
    let failed = |failure| Outcome::Install(Err(failure));
    let first = || broken(Reason::DiskFull, Some("old.exe"));
    let mut bench = Bench::installing();
    bench.end(failed(first()));
    bench.start(Action::Retry);
    assert!(bench.fail(Reason::Cancelled).is_none());
    assert_eq!(*bench.screen(), Screen::InstallFailed(first()));
    assert_eq!(bench.code(), exit_code::CANCELLED);

    // Neither do other failures hide it, whether they add to it or not.
    for next in [
        failure(Reason::StillRunning),
        broken(Reason::StillRunning, None),
    ] {
        bench.start(Action::Retry);
        bench.end(failed(next));
        let both = broken(Reason::StillRunning, Some("old.exe"));
        assert_eq!(*bench.screen(), Screen::InstallFailed(both));
    }
    bench.start(Action::Retry);
    bench.end(installed());
    assert!(bench.is_installed());

    // Closing the window goes on being possible.
    let mut bench = Bench::installing();
    bench.end(failed(first()));
    bench.start(Action::Retry);
    bench.machine.leave();
    assert!(is_close(bench.fail(Reason::Cancelled)));
}

#[test]
fn only_the_engine_at_work_speaks_against_the_end_of_the_session() {
    let mut bench = Bench::install(Plan::Fresh);
    assert!(!bench.machine.is_changing());
    let (_, cancel) = bench.start(Action::Install);
    assert!(bench.machine.is_changing());
    bench.machine.hurry();
    assert!(cancel.is_cancelled());
    bench.machine.hold_work(HOLD);
    bench.machine.finished(installed(), bench.now);
    assert!(bench.machine.is_working() && !bench.machine.is_changing());

    let mut bench = Bench::install(Plan::Fresh);
    let (_, cancel) = bench.start(Action::Install);
    bench.at(Step::Replace, 0.7);
    bench.machine.hurry();
    assert!(!cancel.is_cancelled(), "it is too late for that");
    bench.machine.finished(installed(), bench.now);
    assert!(bench.is_installed(), "nothing is held back any more");
    assert!(Bench::uninstalling().machine.is_changing());
}

#[test]
fn a_double_click_does_not_press_what_comes_next() {
    let mut bench = Bench::installing();
    bench.machine.hold_work(Duration::ZERO);
    bench.machine.finished(installed(), bench.now);
    assert!(bench.is_installed());
    bench.wait(SETTLE - ms(1));
    assert!(bench.press(Action::Open).is_none());
    assert!(bench.press(Action::Close).is_none());
    bench.wait(ms(1));
    assert!(bench.press(Action::Open).is_some());
}

#[test]
fn buttons_of_other_screens_do_nothing() {
    let mut bench = Bench::install(Plan::Fresh);
    for action in [
        Action::Uninstall,
        Action::Open,
        Action::Retry,
        Action::Cancel,
    ] {
        assert!(bench.press(action).is_none(), "{action:?}");
    }
    let mut bench = Bench::uninstall();
    for action in [Action::Install, Action::Open, Action::Retry] {
        assert!(bench.press(action).is_none(), "{action:?}");
    }
}

#[test]
fn short_work_is_shown_for_a_moment() {
    let mut bench = Bench::installing();
    bench.at(Step::CleanUp, 1.0);
    bench.wait(ms(100));
    let started = bench.now - ms(100);
    let outcome = installed();
    assert!(bench.machine.finished(outcome, bench.now).is_none());
    assert!(matches!(bench.screen(), Screen::Installing(_)));
    assert_eq!(bench.machine.wake(bench.now), Some(started + HOLD));
    assert!(!bench.machine.can_cancel(), "it is over");

    // Meanwhile the bar fills evenly.
    let done = |bench: &Bench| bench.machine.done(bench.now);
    assert!((done(&bench) - 100.0 / 700.0).abs() < 1e-3);
    bench.wait(ms(250));
    assert!((done(&bench) - 0.5).abs() < 1e-3);
    bench.wait(ms(349));
    bench.machine.tick(bench.now);
    assert!(matches!(bench.screen(), Screen::Installing(_)));
    bench.wait(ms(1));
    assert_eq!(done(&bench), 1.0);
    bench.machine.tick(bench.now);
    assert!(bench.is_installed());
    assert_eq!(bench.machine.wake(bench.now), None);
}

#[test]
fn without_animations_nothing_is_held_back() {
    let mut bench = Bench::installing();
    bench.machine.hold_work(Duration::ZERO);
    bench.at(Step::Copy, 0.4);
    assert_eq!(bench.machine.done(bench.now), 0.4);
    let outcome = installed();
    bench.machine.finished(outcome, bench.now);
    assert!(bench.is_installed());
}

#[test]
fn the_cancel_button_only_appears_when_it_works() {
    let mut bench = Bench::installing();
    assert!(!bench.machine.shows_cancel(bench.now));
    let due = bench.machine.wake(bench.now).expect("to show it");
    assert!(bench.machine.shows_cancel(due));
    bench.wait(due - bench.now);
    assert_eq!(bench.machine.wake(bench.now), None);
}

#[test]
fn each_screen_has_a_turn_of_its_own() {
    let mut bench = Bench::uninstalling();
    let turn = bench.machine.turn();
    bench.at(Step::RemoveProgram, 0.6);
    assert_eq!(bench.machine.turn(), turn);
    bench.end(Outcome::Uninstall(UninstallOutcome::Busy));
    bench.press(Action::Retry);
    assert_eq!(bench.machine.turn(), turn + 2);
}

#[test]
fn late_reports_change_nothing() {
    let mut bench = Bench::install(Plan::Fresh);
    bench.at(Step::Copy, 0.5);
    let outcome = installed();
    assert!(bench.machine.finished(outcome, bench.now).is_none());
    let found = situation(Plan::Reinstall, StartsWithWindows::No);
    bench.machine.found(Found::Situation(found), bench.now);
    assert_eq!(*bench.screen(), Screen::Ready);
    assert_eq!(
        bench.machine.situation().map(|it| &it.plan),
        Some(&Plan::Fresh)
    );
}

#[test]
fn the_wrong_user_is_told_at_once_and_cannot_try_again() {
    for mode in [Mode::Install, Mode::Uninstall] {
        let mut bench = Bench::new(mode);
        let found = Found::Nothing(Reason::OtherUser);
        bench.machine.found(found, bench.now);
        assert_eq!(*bench.screen(), Screen::Rejected(Reason::OtherUser));
        assert_eq!(bench.code(), exit_code::FAILED);
        for action in [Action::Retry, Action::Install, Action::Uninstall] {
            assert!(bench.press(action).is_none(), "{action:?}");
        }
        assert!(matches!(bench.press(Action::Close), Some(Command::Close)));
    }
    // Should it only turn out later.
    let mut bench = Bench::installing();
    bench.fail(Reason::OtherUser);
    assert!(matches!(bench.screen(), Screen::InstallFailed(_)));
    assert!(bench.press(Action::Retry).is_none());
    let mut bench = Bench::uninstalling();
    bench.end(incomplete(&[Left::Program(Reason::OtherUser)]));
    assert_eq!(*bench.screen(), not_removed(Reason::OtherUser));
    assert!(bench.press(Action::Retry).is_none());
}

#[test]
fn trying_again_before_the_beginning_looks_again() {
    let mut bench = Bench::new(Mode::Uninstall);
    let found = Found::Nothing(Reason::NotWritable);
    bench.machine.found(found, bench.now);
    assert!(matches!(bench.press(Action::Retry), Some(Command::Look)));
    assert_eq!(*bench.screen(), Screen::Loading);
    let found = Found::Installation(Ok(None));
    bench.machine.found(found, bench.now);
    assert_eq!(*bench.screen(), Screen::NotInstalled);
    assert_eq!(bench.code(), exit_code::DONE);
}

#[test]
fn a_program_that_had_to_quit_for_nothing_is_not_forgotten() {
    let mut bench = Bench::uninstalling();
    bench.end(incomplete(&[
        Left::Program(Reason::NotWritable),
        Left::NotRestarted(Reason::DiskFull),
    ]));
    let kept = Kept {
        reason: Some(Reason::NotWritable),
        not_restarted: Some(Reason::DiskFull),
    };
    assert_eq!(*bench.screen(), Screen::NotRemoved(kept));
    assert!(bench.machine.can_retry());
}

#[test]
fn a_folder_that_is_not_ours_does_not_count_as_left() {
    let foreign = || Left::ForeignFolder(r"D:\Tools".into());
    let mut bench = Bench::uninstalling();
    bench.end(incomplete(&[foreign()]));
    assert_eq!(*bench.screen(), Screen::Removed(Some(r"D:\Tools".into())));
    assert_eq!(bench.code(), exit_code::DONE);

    let mut bench = Bench::uninstalling();
    let left = [Left::Running, foreign()];
    bench.end(incomplete(&left));
    assert_eq!(*bench.screen(), Screen::Incomplete(left.to_vec()));
}

#[test]
fn only_a_program_that_is_still_there_can_be_removed_once_more() {
    let mut bench = Bench::uninstalling();
    bench.end(incomplete(&[
        Left::Running,
        Left::Program(Reason::NotWritable),
    ]));
    assert_eq!(*bench.screen(), not_removed(Reason::NotWritable));
    assert_eq!(bench.code(), exit_code::FAILED);
    assert!(matches!(
        bench.press(Action::Retry),
        Some(Command::Uninstall(_))
    ));
    bench.end(Outcome::Uninstall(UninstallOutcome::Done));
    assert_eq!(*bench.screen(), Screen::Removed(None));
    assert_eq!(bench.code(), exit_code::DONE);

    let mut bench = Bench::uninstalling();
    bench.end(incomplete(&[Left::Shortcut(Reason::NotWritable)]));
    assert!(bench.press(Action::Retry).is_none());
}
