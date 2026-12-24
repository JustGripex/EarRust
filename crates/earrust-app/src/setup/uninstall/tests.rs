use super::super::fake::{Call, Fake, Machine, Trouble, When};
use super::super::layout::Folders;
use super::super::outcome::exit_code;
use super::*;

const KEEP: UninstallOptions = UninstallOptions {
    delete_settings: false,
};
const DELETE: UninstallOptions = UninstallOptions {
    delete_settings: true,
};

fn run(fake: &Fake, options: UninstallOptions) -> UninstallOutcome {
    uninstall(fake, options, &mut |_| {})
}

/// Installed, running, and starting with Windows.
fn installed() -> Fake {
    let exe = Fake::new().exe();
    Fake::new()
        .installed("0.1.0")
        .running_from(&exe)
        .starting_with_windows(StartupEntry::starting(&exe))
}

#[test]
fn everything_in_its_order() {
    let fake = installed().with(|machine, folders| {
        machine.files.extend(folders.settings_files());
    });
    let settings = fake.folders().settings.clone();
    assert_eq!(run(&fake, DELETE), UninstallOutcome::Done);

    let [aside, _] = fake.folders().asides();
    let exe = fake.exe();
    let exe = exe.display();
    let delete = |name: &str| format!("delete {}", settings.join(name).display());
    assert_eq!(
        fake.log(),
        [
            format!("ask {exe} to quit"),
            format!("{exe} quits"),
            "do not start with Windows".to_owned(),
            "delete shortcut".to_owned(),
            delete("settings.ini"),
            delete("settings.ini.tmp"),
            delete("settings.ini.last-check"),
            delete("settings.ini.last-check.tmp"),
            format!("remove folder {}", settings.display()),
            format!("remove {exe} to {}", aside.display()),
            format!("delete {}", aside.display()),
            "unregister".to_owned(),
        ]
    );
    assert_eq!(fake.machine(), Fake::new().machine(), "nothing is left");
    assert!(fake.is_at_rest());
}

#[test]
fn settings_stay_unless_they_are_to_go() {
    let fake = installed();
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let settings = fake.folders().settings.join("settings.ini");
    assert!(fake.machine().files.contains(&settings));
}

#[test]
fn only_known_files_are_deleted() {
    let own = |folders: &Folders| {
        [
            folders.settings.join("settings.ini.bak"),
            folders.settings.join("notes.txt"),
            folders.exe().with_file_name("notes.txt"),
        ]
    };
    let fake = installed().with(|machine, folders| machine.files.extend(own(folders)));
    let outcome = run(&fake, DELETE);
    let [backup, notes, in_program_folder] = own(fake.folders());
    let folder = in_program_folder.parent().expect("folder").to_path_buf();
    let left = Left::FolderWithFiles(folder);
    assert_eq!(outcome, UninstallOutcome::Incomplete(vec![left]));
    assert_eq!(outcome.exit_code(), exit_code::DONE);
    let mut expected = [backup, notes, in_program_folder];
    expected.sort();
    let files: Vec<_> = fake.machine().files.into_iter().collect();
    assert_eq!(files, expected);
}

#[test]
fn without_an_installed_copy_nothing_is_touched() {
    let relative = |machine: &mut Machine, _: &Folders| {
        if let Some(registration) = &mut machine.registration {
            registration.location = "EarRust".into();
        }
    };
    let elsewhere = |machine: &mut Machine, _: &Folders| {
        if let Some(registration) = &mut machine.registration {
            registration.location = r"C:\Elsewhere".into();
        }
    };
    for fake in [
        // A portable copy that was started with `--uninstall`.
        Fake::new()
            .running_from(Fake::portable())
            .starting_with_windows(StartupEntry::starting(Fake::portable())),
        // In the right place, but not listed.
        installed().with(|machine, _| machine.registration = None),
        installed().with(|machine, _| machine.programs.clear()),
        installed().with(relative),
        installed().with(elsewhere),
    ] {
        let before = fake.machine();
        assert_eq!(find_installation(&fake).expect("readable"), None);
        let outcome = run(&fake, DELETE);
        assert_eq!(outcome, UninstallOutcome::NotInstalled);
        assert_eq!(outcome.exit_code(), exit_code::DONE);
        assert_eq!(fake.machine(), before);
        assert!(fake.log().is_empty());
        assert!(fake.is_at_rest());
    }
}

#[test]
fn the_listed_copy_goes_wherever_it_is() {
    let exe = Path::new(r"C:\Apps\Mixer\earrust.exe");
    let fake = Fake::new().installed("0.1.0").with(|machine, _| {
        machine.programs.insert(exe.into(), None);
        if let Some(registration) = &mut machine.registration {
            registration.location = r"C:\Apps\Mixer\".into();
        }
    });
    assert_eq!(
        find_installation(&fake).expect("readable"),
        Some(Installation {
            exe: exe.into(),
            version: None
        })
    );
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let machine = fake.machine();
    let programs: Vec<_> = machine.programs.into_keys().collect();
    assert_eq!(programs, [fake.exe()], "not the listed one");
    assert_eq!(machine.shortcut, Some(fake.exe()), "leads to another one");
}

#[test]
fn what_belongs_to_a_portable_copy_stays() {
    let portable = Fake::portable();
    let fake = Fake::new()
        .installed("0.1.0")
        .running_from(portable)
        .starting_with_windows(StartupEntry::starting(portable))
        .with(|machine, _| machine.shortcut = Some(portable.into()));
    let before = fake.machine();
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let after = fake.machine();
    assert_eq!(after.running, before.running);
    assert_eq!(after.startup, before.startup);
    assert_eq!(after.shortcut, before.shortcut);
    assert!(after.programs.contains_key(portable));
    assert!(!after.programs.contains_key(&fake.exe()));
    assert!(!fake.log().iter().any(|entry| entry.starts_with("ask")));
}

#[test]
fn a_step_that_fails_does_not_stop_the_others() {
    const DENIED: Reason = Reason::NotWritable;
    for (call, expected) in [
        (Call::Running, Left::Running),
        (Call::AskToQuit, Left::Running),
        (Call::Wait, Left::Running),
        (Call::StartupEntry, Left::Startup(DENIED)),
        (Call::SetStartupEntry, Left::Startup(DENIED)),
        (Call::ShortcutTarget, Left::Shortcut(DENIED)),
        (Call::RestoreShortcut, Left::Shortcut(DENIED)),
        (Call::DeleteFile, Left::Settings(DENIED)),
        (Call::RemoveEmptyFolder, Left::Settings(DENIED)),
        (Call::RemoveProgram, Left::Program(DENIED)),
        (Call::Unregister, Left::Registration(DENIED)),
    ] {
        let fake = installed().failing(call, When::Always, Trouble::Os(5));
        let outcome = run(&fake, DELETE);
        assert_eq!(
            outcome,
            UninstallOutcome::Incomplete(vec![expected.clone()])
        );
        assert!(fake.is_at_rest());

        let machine = fake.machine();
        let is = |left: &[Left]| left.contains(&expected);
        assert_eq!(
            machine.running.is_empty(),
            !is(&[Left::Running]),
            "{call:?}"
        );
        assert_eq!(
            machine.startup == StartupEntry::default(),
            !is(&[Left::Startup(DENIED)]),
            "{call:?}"
        );
        assert_eq!(
            machine.shortcut.is_none(),
            !is(&[Left::Shortcut(DENIED)]),
            "{call:?}"
        );
        // As long as the program is there, uninstalling can be repeated.
        let is_gone = !is(&[Left::Program(DENIED)]);
        assert_eq!(machine.programs.is_empty(), is_gone, "{call:?}");
        assert_eq!(outcome.is_gone(), is_gone, "{call:?}");
        assert_eq!(
            machine.registration.is_none(),
            is_gone && call != Call::Unregister,
            "{call:?}"
        );
        let last = fake.log().pop();
        let ends_with_the_list = last.as_deref() == Some("unregister");
        assert_eq!(ends_with_the_list, machine.registration.is_none());
    }
}

#[test]
fn a_failed_uninstallation_can_be_repeated() {
    let fake = installed().failing(Call::RemoveProgram, When::Once, Trouble::Busy);
    let outcome = run(&fake, KEEP);
    assert_eq!(
        outcome,
        UninstallOutcome::Incomplete(vec![Left::Program(Reason::Busy)])
    );
    assert_eq!(outcome.exit_code(), exit_code::BUSY);
    assert!(find_installation(&fake).expect("readable").is_some());
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    assert_eq!(run(&fake, KEEP), UninstallOutcome::NotInstalled);
}

#[test]
fn when_nobody_knows_what_is_installed_nothing_is_touched() {
    // The last one is a drive that is missing.
    for call in [Call::Lock, Call::Registration, Call::Program] {
        let fake = installed().failing(call, When::Always, Trouble::Os(5));
        let before = fake.machine();
        let outcome = run(&fake, DELETE);
        assert_eq!(
            outcome,
            UninstallOutcome::Incomplete(vec![Left::Program(Reason::NotWritable)])
        );
        assert_eq!(outcome.exit_code(), exit_code::FAILED);
        assert_eq!(fake.machine(), before);
    }
    let fake = installed().locked();
    assert_eq!(run(&fake, DELETE), UninstallOutcome::Busy);
    assert!(fake.log().is_empty());
}

#[test]
fn a_program_on_another_volume_moves_within_its_own() {
    let fake = installed().with_temp_on_another_volume();
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let [_, aside] = fake.folders().asides();
    let moved = format!("remove {} to {}", fake.exe().display(), aside.display());
    assert!(fake.log().contains(&moved));
}

#[test]
fn a_program_is_not_moved_within_its_own_folder() {
    // Somebody has pointed the temporary folder there.
    let fake = installed().with(|machine, folders| {
        let exe = folders.temp.join("earrust.exe");
        machine.programs.insert(exe, None);
        if let Some(registration) = &mut machine.registration {
            registration.location = folders.temp.clone();
        }
    });
    let outcome = run(&fake, KEEP);
    assert!(!outcome.is_gone());
    assert!(!fake.log().iter().any(|entry| entry.starts_with("remove")));
}

#[test]
fn what_is_in_use_is_tried_again_and_then_named() {
    let exe = Fake::new().exe();
    let old = exe.with_extension("exe.update-old");
    let folder = exe.parent().expect("folder");
    let left = |left: Left| UninstallOutcome::Incomplete(vec![left]);
    for (path, tries, expected) in [
        (old.as_path(), 0, UninstallOutcome::Done),
        (&old, 1, UninstallOutcome::Done),
        (&old, 2, left(Left::FilesInUse(vec![old.clone()]))),
        (folder, 1, UninstallOutcome::Done),
        (folder, 2, left(Left::EmptyFolder(folder.into()))),
    ] {
        let fake = installed().holding(path, tries);
        let outcome = run(&fake, KEEP);
        assert_eq!(outcome, expected, "{path:?} {tries}");
        assert_eq!(outcome.exit_code(), exit_code::DONE);
        assert_eq!(fake.machine().registration, None);
    }
}

#[test]
fn a_running_copy_with_an_update_quits_first() {
    let fake = installed().with_downloaded_update();
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);

    // Otherwise it cannot be removed.
    let fake = installed().with_downloaded_update().refusing_to_quit();
    let left = vec![Left::Running, Left::Program(Reason::Busy)];
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Incomplete(left));
    assert!(fake.machine().registration.is_some());
}

#[test]
fn an_old_leftover_with_the_same_name_is_no_obstacle() {
    let fake = installed().with(|machine, folders| {
        let [aside, _] = folders.asides();
        machine.files.insert(aside);
    });
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let [aside, _] = fake.folders().asides();
    let log = fake.log();
    let position = |text: String| log.iter().position(|entry| *entry == text);
    let deleted = position(format!("delete {}", aside.display()));
    let moved = position(format!(
        "remove {} to {}",
        fake.exe().display(),
        aside.display()
    ));
    assert!(deleted.is_some() && deleted < moved, "{log:?}");
}

#[test]
fn progress_only_goes_forward_and_ends_complete() {
    let mut all = Vec::new();
    let fake = installed().quitting_after(9);
    uninstall(&fake, DELETE, &mut |progress| all.push(progress));
    assert!(all.is_sorted_by_key(|progress| progress.fraction));
    assert_eq!(all.last().map(|it| it.fraction), Some(1.0));
    all.dedup_by_key(|progress| progress.step);
    let steps: Vec<_> = all.iter().map(|progress| progress.step).collect();
    assert_eq!(
        steps,
        [
            Step::Prepare,
            Step::CloseApp,
            Step::Startup,
            Step::Shortcut,
            Step::DeleteSettings,
            Step::RemoveProgram,
            Step::Unregister,
        ]
    );
}
