use std::time::Duration;

use super::super::super::fake::{Call, Trouble, When};
use super::super::super::{Fake, Step};
use super::super::state::Action;
use super::*;
use earrust_update::Version;

/// Slow enough to be met in the middle of it.
const PACE: Duration = Duration::from_millis(40);

fn older() -> Fake {
    Fake::new().installed("0.1.0")
}

/// A window at work on `fake`, without the window.
fn at_work(fake: &Fake, mode: Mode) -> (Workers, Machine) {
    let workers = Workers::new(Arc::new(fake.clone().with_pace(PACE)));
    let now = Instant::now();
    let mut machine = Machine::new(mode, Version::new(9, 9, 9), now);
    machine.hold_work(Duration::from_secs(60));
    machine.found(look(fake, mode), now);
    let action = match mode {
        Mode::Install => Action::Install,
        Mode::Uninstall => Action::Uninstall,
    };
    workers.start(machine.press(action, now).expect("work"), mode);
    (workers, machine)
}

/// Passes on what the engine says until `is_reached`.
fn wait_for(workers: &Workers, machine: &mut Machine, is_reached: impl Fn(&Machine) -> bool) {
    while !is_reached(machine) {
        match workers.receiver.recv_blocking() {
            Ok(Signal::Engine(report)) => pass_on(machine, report, Instant::now()),
            _ => panic!("the engine has gone"),
        };
    }
}

fn is_at(machine: &Machine, step: Step) -> bool {
    matches!(machine.screen(), Screen::Installing(progress) if progress.step == step)
}

#[test]
fn the_end_of_the_session_cancels_what_can_be_cancelled() {
    let fake = older();
    let before = fake.machine();
    let (workers, mut machine) = at_work(&fake, Mode::Install);
    wait_for(&workers, &mut machine, |machine| is_at(machine, Step::Copy));
    assert_eq!(workers.finish(&mut machine), exit_code::CANCELLED);
    assert_eq!(fake.machine(), before);
    assert!(fake.is_at_rest());
}

#[test]
fn the_end_of_the_session_waits_for_everything_else() {
    let fake = older();
    let (workers, mut machine) = at_work(&fake, Mode::Install);
    // The new program is in its place, but Windows does not know it yet.
    wait_for(&workers, &mut machine, |machine| {
        is_at(machine, Step::Shortcut)
    });
    assert_eq!(workers.finish(&mut machine), exit_code::DONE);
    assert!(fake.is_at_rest());
    let after = fake.machine();
    let version = after.registration.map(|entry| entry.version);
    assert_eq!(version, Some(fake.own_version().to_string()));

    let fake = older();
    let (workers, mut machine) = at_work(&fake, Mode::Uninstall);
    assert_eq!(workers.finish(&mut machine), exit_code::DONE);
    assert!(fake.is_at_rest());
    assert_eq!(fake.machine().registration, None);
}

#[test]
fn the_end_of_the_session_finds_nothing_to_do_most_of_the_time() {
    let fake = older();
    let workers = Workers::new(Arc::new(fake.clone()));
    let now = Instant::now();
    let mut machine = Machine::new(Mode::Install, Version::new(9, 9, 9), now);
    machine.found(look(&fake, Mode::Install), now);
    assert_eq!(workers.finish(&mut machine), exit_code::CANCELLED);
    // The user has just clicked, but nobody has begun.
    assert!(machine.press(Action::Install, now).is_some());
    assert_eq!(workers.finish(&mut machine), exit_code::CANCELLED);
    assert!(fake.log().is_empty());
}

#[test]
fn only_a_copy_that_was_running_is_started_again() {
    let install = |fake: &Fake| {
        let options = InstallOptions::default();
        let result = install_and_restart(fake, options, &mut |_| {}, &Cancel::default());
        result.expect("installed")
    };
    let exe = Fake::new().exe();
    let starts = |fake: &Fake| {
        let is_start = |line: &&String| line.starts_with(r"start C:\");
        fake.log().iter().filter(is_start).count()
    };

    let fake = older();
    assert_eq!(install(&fake).restart, None);
    assert_eq!(starts(&fake), 0);
    for from in [&*exe, Fake::portable()] {
        let fake = older().running_from(from);
        assert_eq!(install(&fake).restart, Some(Ok(())));
        assert_eq!(starts(&fake), 1);
        assert_eq!(fake.machine().running, std::slice::from_ref(&exe));
    }
}

#[test]
fn a_copy_that_does_not_start_again_does_not_make_it_a_failure() {
    let fake =
        older()
            .running_from(Fake::new().exe())
            .failing(Call::Start, When::Once, Trouble::Os(1260));
    let options = InstallOptions::default();
    let result = install_and_restart(&fake, options, &mut |_| {}, &Cancel::default());
    let restart = result.expect("installed").restart;
    assert!(matches!(
        restart,
        Some(Err(Reason::Other {
            code: Some(1260),
            ..
        }))
    ));
}
