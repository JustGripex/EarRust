use super::super::fake::{Call, Fake, Trouble, When};
use super::super::outcome::exit_code;
use super::super::startup::StartupEntry;
use super::*;

const ON: InstallOptions = InstallOptions { autostart: true };
const OFF: InstallOptions = InstallOptions { autostart: false };

fn run(fake: &Fake, options: InstallOptions) -> Result<Installed, Failure> {
    install(fake, options, &mut |_| {}, &Cancel::default())
}

fn older() -> Fake {
    Fake::new().installed("0.1.0")
}

fn switched_off(exe: &Path) -> StartupEntry {
    StartupEntry {
        approval: Some(vec![3, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9]),
        ..StartupEntry::starting(exe)
    }
}

/// With everything there is to be put back.
fn busy_machine() -> Fake {
    older()
        .running_from(Fake::portable())
        .starting_with_windows(StartupEntry::starting(Fake::portable()))
        .with(|machine, _| {
            machine.shortcut = Some(Fake::portable().into());
            let name = "Comment".to_owned();
            machine.other_values.insert(name, "not ours".to_owned());
        })
}

#[test]
fn what_is_there_decides_what_is_done() {
    let own = Fake::new().own_version().to_string();
    for (fake, expected) in [
        (Fake::new(), Plan::Fresh),
        (
            older(),
            Plan::Update {
                from: Version::new(0, 1, 0),
            },
        ),
        (Fake::new().installed(&own), Plan::Reinstall),
        // Like the updater, which would not call this an update either.
        (
            Fake::new().installed(&format!("{own}+other")),
            Plan::Reinstall,
        ),
        (older().damaged(), Plan::Reinstall),
        (Fake::new().installed("99.0.0").damaged(), Plan::Reinstall),
        (
            Fake::new().installed("99.0.0"),
            Plan::Refuse {
                installed: Version::new(99, 0, 0),
            },
        ),
        // Windows still lists it, but somebody has deleted it.
        (
            older().with(|machine, _| machine.programs.clear()),
            Plan::Fresh,
        ),
    ] {
        let situation = inspect(&fake);
        assert_eq!(situation.plan, expected);
        assert_eq!(situation.exe, fake.exe());
        assert_eq!(situation.version, fake.own_version());
        assert!(fake.log().is_empty(), "only a look");

        let result = run(&fake, OFF);
        if let Plan::Refuse { installed } = expected {
            let failure = result.expect_err("refused");
            assert_eq!(failure.reason, Reason::NewerInstalled(installed));
            assert_eq!(failure.exit_code(), exit_code::NEWER_INSTALLED);
            assert!(failure.is_undone());
            assert!(fake.log().is_empty());
        } else {
            let installed = result.expect("installed");
            assert_eq!(installed.exe, fake.exe());
            assert_eq!(
                fake.machine().programs[&fake.exe()],
                Some(fake.own_version())
            );
        }
        assert!(fake.is_at_rest());
    }
}

#[test]
fn what_is_running_and_starting_is_seen_beforehand() {
    let nothing = inspect(&Fake::new());
    assert!(!nothing.is_running);
    assert_eq!(nothing.starts_with_windows, StartsWithWindows::No);

    let everything = inspect(&busy_machine());
    assert!(everything.is_running);
    assert_eq!(everything.starts_with_windows, StartsWithWindows::Yes);

    let off = older().starting_with_windows(switched_off(Fake::portable()));
    let off = inspect(&off).starts_with_windows;
    assert_eq!(off, StartsWithWindows::SwitchedOff);
}

#[test]
fn a_first_installation_in_its_order() {
    let fake = Fake::new().running_from(Fake::portable());
    let installed = run(&fake, ON).expect("installed");
    assert!(installed.was_running);
    assert!(installed.starts_with_windows);

    let exe = fake.exe();
    let own = fake.own_version();
    let (exe, portable) = (exe.display(), Fake::portable().display());
    assert_eq!(
        fake.log(),
        [
            format!("place {exe}"),
            format!("ask {portable} to quit"),
            format!("{portable} quits"),
            format!("swap in {own}"),
            format!("create shortcut to {exe}"),
            format!("register {own}"),
            format!("start with Windows: \"{exe}\""),
            "commit".to_owned(),
            "sweep temporary folders".to_owned(),
        ]
    );
    let machine = fake.machine();
    assert_eq!(machine.shortcut, Some(fake.exe()));
    assert_eq!(
        machine.registration,
        Some(Registration {
            version: own.to_string(),
            location: fake.folders().programs.join("EarRust"),
            date: "20261224".into(),
            size_kb: 13_672,
        })
    );
    assert!(machine.running.is_empty(), "that is up to the user");
    assert!(machine.files.is_empty(), "no settings");
}

#[test]
fn an_installation_keeps_the_settings_and_sweeps_the_leftovers() {
    let fake = older().with(|machine, folders| {
        for name in ["EarRust-uninstall-12.exe", "EarRust-uninstall-x.exe"] {
            machine.files.insert(folders.temp.join(name));
        }
    });
    run(&fake, OFF).expect("installed");
    let settings = fake.folders().settings.join("settings.ini");
    let foreign = fake.folders().temp.join("EarRust-uninstall-x.exe");
    let files: Vec<_> = fake.machine().files.into_iter().collect();
    assert_eq!(files, [foreign, settings]);
}

/// Everything that is called between the start and the point of no return.
const FALLIBLE: [Call; 17] = [
    Call::IsUsersDesktop,
    Call::Lock,
    Call::Program,
    Call::Place,
    Call::Running,
    Call::AskToQuit,
    Call::Wait,
    Call::Swap,
    Call::ShortcutFile,
    Call::CreateShortcut,
    Call::ProgramSize,
    Call::Registration,
    Call::SaveRegistration,
    Call::Register,
    Call::StartupEntry,
    Call::SaveStartup,
    Call::SetStartupEntry,
];

#[test]
fn a_fault_at_any_step_leaves_everything_as_it_was() {
    let installed_copy = || {
        let exe = Fake::new().exe();
        older()
            .running_from(&exe)
            .starting_with_windows(StartupEntry::starting(&exe))
    };
    let fresh = || Fake::new().running_from(Fake::portable());
    for call in FALLIBLE {
        for when in [When::Once, When::OnceAfterwards] {
            for start in [busy_machine(), installed_copy(), fresh()] {
                let fake = start.failing(call, when, Trouble::Os(1392));
                let before = fake.machine();
                let result = run(&fake, ON);
                let is_startup = [Call::SaveStartup, Call::SetStartupEntry].contains(&call);
                if is_startup && result.is_ok() {
                    // The entry was right already and was not touched.
                    assert_eq!(before.startup, fake.machine().startup);
                    continue;
                }
                let failure = result.expect_err("the fault");
                if call == Call::AskToQuit && when == When::Once {
                    assert_eq!(failure.reason, Reason::StillRunning);
                } else if call != Call::AskToQuit {
                    let code = match &failure.reason {
                        Reason::Other { code, .. } => *code,
                        other => panic!("{call:?}: {other:?}"),
                    };
                    assert_eq!(code, Some(1392), "{call:?}");
                }
                assert!(failure.is_undone(), "{call:?} {when:?}");
                assert_eq!(fake.machine(), before, "{call:?} {when:?}");
                assert!(fake.is_at_rest(), "{call:?} {when:?}");
            }
        }
    }
}

#[test]
fn a_fault_after_the_point_of_no_return_does_not_matter() {
    let fake = busy_machine().failing(Call::SweepAsides, When::Always, Trouble::Os(5));
    run(&fake, OFF).expect("installed");
}

#[test]
fn a_fault_while_putting_back_is_admitted_and_the_rest_put_back() {
    for call in [
        Call::UndoSwap,
        Call::RestoreShortcut,
        Call::RestoreRegistration,
        Call::RestoreStartup,
        Call::Start,
    ] {
        let fake = busy_machine()
            // Only after having done it, so that there is something to put back.
            .failing(
                Call::SetStartupEntry,
                When::OnceAfterwards,
                Trouble::Os(1392),
            )
            .failing(call, When::Always, Trouble::Os(5));
        let before = fake.machine();
        let failure = run(&fake, OFF).expect_err("the fault");
        let after = fake.machine();
        assert!(!failure.is_undone(), "{call:?}");
        assert_eq!(after.programs == before.programs, call != Call::UndoSwap);
        assert_eq!(
            after.shortcut == before.shortcut,
            call != Call::RestoreShortcut
        );
        assert_eq!(
            after.registration == before.registration,
            call != Call::RestoreRegistration
        );
        assert_eq!(
            after.startup == before.startup,
            call != Call::RestoreStartup
        );
        assert_eq!(after.running == before.running, call != Call::Start);
        assert!(fake.is_at_rest());
    }
}

#[test]
fn a_swap_that_cannot_be_taken_back_is_admitted() {
    let fake = busy_machine()
        .failing(Call::Swap, When::Once, Trouble::RollbackFailed)
        .failing(Call::PutBack, When::Always, Trouble::RollbackFailed);
    let failure = run(&fake, OFF).expect_err("the fault");
    assert_eq!(failure.step, Step::Replace);
    let backup = Some(fake.exe().with_extension("exe.update-old"));
    assert_eq!(failure.recovery, Recovery::Incomplete { backup });
    assert_eq!(fake.machine().running, [Fake::portable()], "again");
}

#[test]
fn what_could_not_be_taken_back_is_tried_once_more() {
    let start = || {
        let exe = Fake::new().exe();
        older()
            .running_from(&exe)
            .starting_with_windows(StartupEntry::starting(Fake::portable()))
    };
    for call in [Call::Swap, Call::UndoSwap] {
        let fake = start()
            .failing(call, When::Once, Trouble::RollbackFailed)
            .failing(Call::SetStartupEntry, When::Once, Trouble::Os(1392));
        let before = fake.machine();
        let failure = run(&fake, OFF).expect_err("the fault");
        assert!(failure.is_undone(), "{call:?}: {failure:?}");
        assert_eq!(fake.machine(), before, "{call:?}");
        let log = fake.log();
        let [.., put_back, started] = &log[..] else {
            panic!("{log:?}");
        };
        assert!(put_back.starts_with("put back"), "{log:?}");
        assert!(started.starts_with("start "), "{log:?}");
    }
}

/// It would delete the backup that the user has just been told about.
#[test]
fn a_new_program_that_could_not_be_taken_back_is_not_started() {
    let fake = older()
        .running_from(Fake::new().exe())
        .failing(Call::Register, When::Once, Trouble::Os(1392))
        .failing(Call::UndoSwap, When::Once, Trouble::RollbackFailed)
        .failing(Call::PutBack, When::Always, Trouble::RollbackFailed);
    let failure = run(&fake, OFF).expect_err("the fault");
    let backup = Some(fake.exe().with_extension("exe.update-old"));
    assert_eq!(failure.recovery, Recovery::Incomplete { backup });
    let machine = fake.machine();
    assert_eq!(machine.programs[&fake.exe()], Some(fake.own_version()));
    assert!(machine.running.is_empty(), "{:?}", fake.log());
}

#[test]
fn a_folder_that_is_a_link_is_named_before_anything_is_closed() {
    let fake = busy_machine().linked();
    let before = fake.machine();
    let failure = run(&fake, ON).expect_err("a link");
    assert_eq!(failure.reason, Reason::Linked);
    assert_eq!(failure.step, Step::Prepare);
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
    assert!(fake.log().is_empty());
}

/// With the drive that Windows lists it on, the program is gone for ever.
#[test]
fn without_its_drive_it_goes_to_the_usual_place() {
    let gone = r"D:\Programs\EarRust";
    let start = || {
        Fake::new()
            .installed("0.1.0")
            .with(|machine, folders| {
                machine.programs.remove(&folders.exe());
                if let Some(registration) = &mut machine.registration {
                    registration.location = gone.into();
                }
            })
            // The first question is about the listed one.
            .failing(Call::Program, When::Once, Trouble::Os(3))
    };
    let situation = inspect(&start());
    assert_eq!(situation.exe, Fake::new().exe());
    assert_eq!(situation.plan, Plan::Fresh);
    let fake = start();
    let installed = run(&fake, OFF).expect("installed");
    assert_eq!(installed.exe, fake.exe());
    let location = fake.machine().registration.expect("listed").location;
    assert_eq!(location, fake.folders().programs.join("EarRust"));

    // Any other error can be over in a moment, and would make two of them.
    let fake = older()
        .with(|machine, _| {
            if let Some(registration) = &mut machine.registration {
                registration.location = gone.into();
            }
        })
        .failing(Call::Program, When::Once, Trouble::Os(5));
    let failure = run(&fake, OFF).expect_err("nobody knows");
    assert_eq!(failure.reason, Reason::NotWritable);
    assert!(fake.log().is_empty());
}

#[test]
fn the_backup_is_named_when_the_old_program_stays_away() {
    let fake = busy_machine()
        .failing(Call::SetStartupEntry, When::Once, Trouble::Os(1392))
        .failing(Call::UndoSwap, When::Always, Trouble::RollbackFailed)
        .failing(Call::PutBack, When::Always, Trouble::RollbackFailed)
        // Neither of them hides the first one.
        .failing(Call::RestoreShortcut, When::Always, Trouble::Os(5))
        .failing(Call::Start, When::Always, Trouble::Os(5));
    let failure = run(&fake, OFF).expect_err("the fault");
    assert!(matches!(
        failure.reason,
        Reason::Other {
            code: Some(1392),
            ..
        }
    ));
    let backup = Some(fake.exe().with_extension("exe.update-old"));
    assert_eq!(failure.recovery, Recovery::Incomplete { backup });
}

/// Nobody knows what those values mean, but they were there.
#[test]
fn a_garbled_entry_is_put_back_as_it_was() {
    let fake = busy_machine()
        .with(|machine, _| {
            machine.registration = Some(Registration {
                location: "EarRust".into(),
                ..Registration::default()
            });
        })
        .failing(Call::SetStartupEntry, When::Once, Trouble::Os(1392));
    let before = fake.machine();
    let failure = run(&fake, ON).expect_err("the fault");
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
}

#[test]
fn another_program_than_this_one_is_not_registered() {
    let fake = busy_machine().replaced_by(Version::new(99, 0, 0));
    let before = fake.machine();
    let failure = run(&fake, ON).expect_err("replaced");
    assert_eq!(failure.step, Step::Replace);
    assert!(matches!(failure.reason, Reason::Other { code: None, .. }));
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
    let log = fake.log();
    assert!(!log.iter().any(|entry| entry.starts_with("register")));
}

#[test]
fn nobody_installs_for_the_account_of_somebody_else() {
    let fake = busy_machine().for_another_user();
    assert_eq!(check_user(&fake), Err(Reason::OtherUser));
    let before = fake.machine();
    let failure = run(&fake, ON).expect_err("another user");
    assert_eq!(failure.reason, Reason::OtherUser);
    assert_eq!(failure.step, Step::Prepare);
    assert_eq!(failure.exit_code(), exit_code::FAILED);
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
    assert!(fake.log().is_empty());
}

/// The folder for programs was moved after the installation.
#[test]
fn the_listed_copy_stays_where_it_is() {
    let listed = Path::new(r"C:\Old\EarRust\earrust.exe");
    let start = |version: &str| {
        let version = Version::parse(version).ok();
        older().with(|machine, folders| {
            machine.programs.remove(&folders.exe());
            machine.programs.insert(listed.into(), version);
            if let Some(registration) = &mut machine.registration {
                registration.location = r"C:\Old\EarRust".into();
            }
        })
    };
    let fake = start("0.1.0");
    let situation = inspect(&fake);
    assert_eq!(situation.exe, listed);
    let from = Version::new(0, 1, 0);
    assert_eq!(situation.plan, Plan::Update { from });
    let installed = run(&fake, ON).expect("installed");
    assert_eq!(installed.exe, listed);
    let machine = fake.machine();
    assert!(machine.programs.into_keys().eq([listed.to_path_buf()]));
    assert_eq!(machine.shortcut.as_deref(), Some(listed));
    assert!(machine.startup.is_for(listed));
    let location = machine.registration.expect("listed").location;
    assert_eq!(location, Path::new(r"C:\Old\EarRust"));

    let newer = Version::new(99, 0, 0);
    let failure = run(&start("99.0.0"), ON).expect_err("newer");
    assert_eq!(failure.reason, Reason::NewerInstalled(newer));
}

#[test]
fn an_entry_that_leads_nowhere_does_not_say_where_it_goes() {
    for location in ["", "EarRust", r"C:\Users\Test\Downloads", r"C:\Old\EarRust"] {
        // There is a program in the third one, but that is not ours.
        let fake = older().running_from(Fake::portable());
        let fake = fake.with(|machine, _| {
            if let Some(registration) = &mut machine.registration {
                registration.location = location.into();
            }
        });
        assert_eq!(inspect(&fake).exe, fake.exe(), "{location}");
        let installed = run(&fake, OFF).expect("installed");
        assert_eq!(installed.exe, fake.exe(), "{location}");
        let machine = fake.machine();
        assert!(machine.programs.contains_key(Fake::portable()));
        let registration = machine.registration.expect("listed");
        assert_eq!(
            registration.location,
            fake.folders().programs.join("EarRust")
        );
    }
}

#[test]
fn an_old_version_that_still_ran_is_not_started_again() {
    let portable_old = Fake::portable().with_extension("exe.update-old");
    let ours_old = Fake::new().exe().with_extension("exe.update-old");
    // One that did not start properly and was taken back all the same.
    let ours_new = Fake::new().exe().with_extension("exe.update-new");
    for (old, started) in [
        (ours_old, Fake::new().exe()),
        (ours_new, Fake::new().exe()),
        (portable_old, Fake::portable().to_path_buf()),
    ] {
        let fake = older()
            .running_from(&old)
            .with(|machine, _| {
                let own = Some(Version::new(0, 1, 0));
                machine.programs.insert(started.clone(), own);
            })
            .failing(Call::Register, When::Once, Trouble::Os(1392));
        let failure = run(&fake, OFF).expect_err("the fault");
        assert!(failure.is_undone());
        assert_eq!(fake.machine().running, [started]);
    }
}

#[test]
fn a_running_copy_with_an_update_quits_before_the_copying() {
    let start = || {
        let exe = Fake::new().exe();
        older().running_from(&exe).with_downloaded_update()
    };
    let fake = start();
    assert!(run(&fake, OFF).expect("installed").was_running);
    let log = fake.log();
    let position = |start: &str| log.iter().position(|entry| entry.starts_with(start));
    assert!(position("ask") < position("place"), "{log:?}");

    // And comes back if something fails.
    let fake = start().failing(Call::Swap, When::Once, Trouble::Os(1392));
    let before = fake.machine();
    let failure = run(&fake, OFF).expect_err("the fault");
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);

    let fake = start().refusing_to_quit();
    let failure = run(&fake, OFF).expect_err("still running");
    assert_eq!(failure.reason, Reason::StillRunning);
    assert_eq!(fake.machine(), before);
}

#[test]
fn copying_is_tried_again_only_once_and_only_if_that_can_help() {
    let exe = Fake::new().exe();
    let busy = || older().failing(Call::Place, When::Always, Trouble::Busy);
    let fake = busy().running_from(&exe);
    let before = fake.machine();
    let failure = run(&fake, OFF).expect_err("somebody else");
    assert_eq!(failure.reason, Reason::Busy);
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
    assert_eq!(fake.log().len(), 3, "asked, quit and started again");

    // A portable copy has nothing to do with it.
    let fake = busy().running_from(Fake::portable());
    let failure = run(&fake, OFF).expect_err("somebody else");
    assert_eq!(failure.reason, Reason::Busy);
    assert!(fake.log().is_empty());
}

#[test]
fn an_update_that_was_faster_is_not_reversed() {
    let newer = Version::new(99, 0, 0);
    let fake = busy_machine().updating_meanwhile(newer.clone());
    let failure = run(&fake, OFF).expect_err("newer");
    assert_eq!(failure.reason, Reason::NewerInstalled(newer.clone()));
    assert!(failure.is_undone());
    let machine = fake.machine();
    assert_eq!(machine.programs[&fake.exe()], Some(newer));
    assert_eq!(machine.running, [Fake::portable()], "never asked to quit");
    assert!(fake.is_at_rest());
}

#[test]
fn each_obstacle_has_its_name() {
    let place = |trouble| older().failing(Call::Place, When::Always, trouble);
    for (fake, reason, code) in [
        (place(Trouble::NotWritable), Reason::NotWritable, 1),
        (place(Trouble::Os(112)), Reason::DiskFull, 1),
        (place(Trouble::Os(39)), Reason::DiskFull, 1),
        (place(Trouble::Busy), Reason::Busy, 1618),
        (older().locked(), Reason::Busy, 1618),
    ] {
        let fake = fake.running_from(Fake::portable());
        let failure = run(&fake, OFF).expect_err("obstacle");
        assert_eq!(failure.reason, reason);
        assert_eq!(failure.exit_code(), code);
        assert!(failure.is_undone());
        assert!(fake.log().is_empty(), "nobody was asked to quit");
    }
}

#[test]
fn a_copy_that_does_not_quit_is_left_alone() {
    let fake = busy_machine().refusing_to_quit();
    let before = fake.machine();
    let mut last = 0.0;
    let mut report = |progress: Progress| last = progress.fraction;
    let failure = install(&fake, OFF, &mut report, &Cancel::default()).expect_err("still running");
    assert_eq!(failure.reason, Reason::StillRunning);
    assert_eq!(failure.step, Step::CloseApp);
    assert_eq!(failure.exit_code(), exit_code::FAILED);
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
    assert!(
        !fake.log().iter().any(|entry| entry.starts_with("start ")),
        "it is running already"
    );
    assert!(last > 0.7, "the bar moves while it waits: {last}");
}

#[test]
fn a_copy_that_quits_too_late_is_started_again() {
    let fake = busy_machine().quitting_after(40);
    let before = fake.machine();
    let failure = run(&fake, OFF).expect_err("too late");
    assert_eq!(failure.reason, Reason::StillRunning);
    assert_eq!(fake.machine(), before);
    let last = fake.log().pop();
    assert_eq!(last, Some(format!("start {}", Fake::portable().display())));

    // One look earlier is in time.
    run(&busy_machine().quitting_after(39), OFF).expect("installed");
}

#[test]
fn several_copies_quit_and_one_of_them_comes_back() {
    let start = || busy_machine().running_from(Fake::new().exe());
    let fake = start();
    assert!(run(&fake, OFF).expect("installed").was_running);
    assert!(fake.machine().running.is_empty());

    let fake = start().failing(Call::Register, When::Once, Trouble::Os(1392));
    let failure = run(&fake, OFF).expect_err("the fault");
    assert!(failure.is_undone());
    assert_eq!(fake.machine().running.len(), 1);
}

/// Cancels as soon as `step` is reported for the `nth` time.
fn cancel_at(fake: &Fake, step: Step, nth: u32) -> Result<Installed, Failure> {
    let cancel = Cancel::default();
    let mut seen = 0;
    let mut report = |progress: Progress| {
        if progress.step == step {
            seen += 1;
            if seen == nth {
                cancel.cancel();
            }
        }
    };
    install(fake, ON, &mut report, &cancel)
}

#[test]
fn cancelling_before_the_swap_puts_everything_back() {
    for (step, nth) in [
        (Step::Prepare, 1),
        (Step::Copy, 1),
        (Step::Copy, 5),
        (Step::CloseApp, 1),
        // While waiting for it to quit.
        (Step::CloseApp, 3),
        // Whoever clicked at that moment could not know yet.
        (Step::Replace, 1),
    ] {
        let fake = busy_machine().quitting_after(3);
        let before = fake.machine();
        let failure = cancel_at(&fake, step, nth).expect_err("cancelled");
        assert_eq!(failure.reason, Reason::Cancelled, "{step:?}");
        assert_eq!(failure.exit_code(), exit_code::CANCELLED);
        assert!(failure.is_undone());
        assert_eq!(fake.machine(), before, "{step:?}");
        assert!(fake.is_at_rest());
        assert!(!fake.log().iter().any(|entry| entry.starts_with("swap")));
        if step == Step::Prepare || step == Step::Copy {
            let log = fake.log();
            assert!(!log.iter().any(|entry| entry.starts_with("ask")), "{log:?}");
        }
    }
}

#[test]
fn a_copy_that_quits_only_after_cancelling_is_started_again() {
    let fake = busy_machine().quitting_after(30);
    let before = fake.machine();
    let failure = cancel_at(&fake, Step::CloseApp, 2).expect_err("cancelled");
    assert!(failure.is_undone());
    assert_eq!(fake.machine(), before);
    let last = fake.log().pop();
    assert_eq!(last, Some(format!("start {}", Fake::portable().display())));
}

#[test]
fn cancelling_after_the_swap_is_too_late() {
    for step in [Step::Shortcut, Step::Register, Step::Startup, Step::CleanUp] {
        assert!(!step.can_cancel());
        let fake = busy_machine();
        cancel_at(&fake, step, 1).expect("installed");
    }
}

#[test]
fn starting_with_windows() {
    let ours = Fake::new().exe();
    let portable = Fake::portable();
    let entry = StartupEntry::starting;
    let none = StartupEntry::default;
    let noted = StartupEntry {
        approval: Some(vec![2, 0, 0, 0]),
        ..entry(portable)
    };
    let noted_after = StartupEntry {
        approval: noted.approval.clone(),
        ..entry(&ours)
    };
    let foreign = StartupEntry {
        command: Some(r#""C:\Other\player.exe" /tray"#.to_owned()),
        approval: None,
    };
    for (name, before, options, after, starts) in [
        ("none", none(), OFF, none(), false),
        ("none, wanted", none(), ON, entry(&ours), true),
        ("ours", entry(&ours), OFF, entry(&ours), true),
        ("portable", entry(portable), OFF, entry(&ours), true),
        ("enabled in Task Manager", noted, OFF, noted_after, true),
        (
            "switched off",
            switched_off(portable),
            OFF,
            switched_off(portable),
            false,
        ),
        (
            "switched off, but wanted now",
            switched_off(portable),
            ON,
            entry(&ours),
            true,
        ),
        ("foreign", foreign.clone(), OFF, foreign.clone(), false),
        ("foreign, wanted", foreign.clone(), ON, foreign, false),
    ] {
        let fake = older().starting_with_windows(before.clone());
        let installed = run(&fake, options).expect("installed");
        assert_eq!(fake.machine().startup, after, "{name}");
        assert_eq!(installed.starts_with_windows, starts, "{name}");
        let is_written = fake.log().iter().any(|it| it.contains("with Windows"));
        assert_eq!(is_written, before != after, "{name}");
    }
}

#[test]
fn progress_only_goes_forward_and_ends_complete() {
    for fake in [busy_machine().quitting_after(9), Fake::new()] {
        let mut all = Vec::new();
        let mut report = |progress| all.push(progress);
        install(&fake, OFF, &mut report, &Cancel::default()).expect("installed");
        assert!(all.is_sorted_by_key(|progress| progress.fraction));
        assert_eq!(all.last().map(|it| it.fraction), Some(1.0));
        all.dedup_by_key(|progress| progress.step);
        let steps: Vec<_> = all.iter().map(|progress| progress.step).collect();
        assert_eq!(
            steps,
            [
                Step::Prepare,
                Step::Copy,
                Step::CloseApp,
                Step::Replace,
                Step::Shortcut,
                Step::Register,
                Step::Startup,
                Step::CleanUp,
            ]
        );
    }
}

#[test]
fn putting_back_keeps_the_bar_where_it_was() {
    let fake = busy_machine().failing(Call::Register, When::Once, Trouble::Os(1392));
    let mut all = Vec::new();
    let mut report = |progress| all.push(progress);
    let failure = install(&fake, OFF, &mut report, &Cancel::default()).expect_err("the fault");
    assert_eq!(failure.step, Step::Register);
    let [.., before, last] = all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(last.step, Step::Undo);
    assert_eq!(last.fraction, before.fraction);
}

#[test]
fn it_runs_on_another_thread() {
    let fake = Fake::new();
    let system: std::sync::Arc<dyn System> = std::sync::Arc::new(fake.clone());
    let cancel = Cancel::default();
    let (sender, steps) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        install(
            &*system,
            OFF,
            &mut |progress| {
                let _ = sender.send(progress);
            },
            &cancel,
        )
    });
    assert!(thread.join().expect("no panic").is_ok());
    assert!(steps.iter().count() > 5);
    assert_eq!(fake.machine().shortcut, Some(fake.exe()));
}
