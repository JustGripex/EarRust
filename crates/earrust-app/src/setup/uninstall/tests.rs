use super::super::fake::{Call, Fake, Trouble, When};
use super::super::layout::Folders;
use super::super::outcome::Reason;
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
            format!("remove {exe} to {}", aside.display()),
            format!("delete {}", aside.display()),
            "do not start with Windows".to_owned(),
            "delete shortcut".to_owned(),
            delete("settings.ini"),
            delete("settings.ini.tmp"),
            delete("settings.ini.last-check"),
            delete("settings.ini.last-check.tmp"),
            format!("remove folder {}", settings.display()),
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
    let unlisted = || installed().with(|machine, _| machine.registration = None);
    for fake in [
        // A portable copy that was started with `--uninstall`.
        Fake::new()
            .running_from(Fake::portable())
            .starting_with_windows(StartupEntry::starting(Fake::portable())),
        // In the right place, but nobody can tell whether it is ours.
        unlisted().damaged(),
        unlisted().with(|machine, _| machine.programs.clear()),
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

/// The setup was ended before writing the entry, or somebody has deleted it.
/// An older setup refuses to replace it, so there must be a way to remove it.
#[test]
fn a_program_in_the_usual_place_needs_no_entry() {
    let start = || {
        let fake = installed().with(|machine, _| machine.registration = None);
        fake.with(|machine, folders| {
            machine
                .programs
                .insert(folders.exe(), Some(Version::new(99, 0, 0)));
        })
    };
    let fake = start();
    let found = find_installation(&fake).expect("readable").expect("found");
    assert_eq!(found.exe, fake.exe());
    assert_eq!(found.version, Some(Version::new(99, 0, 0)));
    let outcome = run(&fake, DELETE);
    assert_eq!(outcome, UninstallOutcome::Done);
    assert_eq!(fake.machine(), Fake::new().machine(), "nothing is left");

    // What leads to another copy stays as always.
    let portable = Fake::portable();
    let fake = start()
        .starting_with_windows(StartupEntry::starting(portable))
        .with(|machine, _| machine.shortcut = Some(portable.into()));
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let machine = fake.machine();
    assert!(machine.startup.is_for(portable));
    assert_eq!(machine.shortcut.as_deref(), Some(portable));

    // Without its drive there is none, and with any other error nobody knows.
    let without_drive = start().failing(Call::Program, When::Always, Trouble::Os(3));
    assert_eq!(run(&without_drive, KEEP), UninstallOutcome::NotInstalled);
    let unreadable = start().failing(Call::Program, When::Always, Trouble::Os(5));
    let left = vec![Left::Program(Reason::NotWritable)];
    assert_eq!(run(&unreadable, KEEP), UninstallOutcome::Incomplete(left));
}

#[test]
fn a_folder_that_is_a_link_is_named_before_anything_is_closed() {
    let fake = installed().linked();
    let before = fake.machine();
    let outcome = run(&fake, DELETE);
    let left = vec![Left::Program(Reason::Linked)];
    assert_eq!(outcome, UninstallOutcome::Incomplete(left));
    assert_eq!(outcome.exit_code(), exit_code::FAILED);
    assert_eq!(fake.machine(), before);
    assert!(fake.log().is_empty());
}

/// A folder further up is a link, and the program was started through it.
#[test]
fn what_is_written_in_another_way_goes_too() {
    let other = Path::new(r"C:\Link\EarRust\earrust.exe");
    let fake = Fake::new()
        .installed("0.1.0")
        .starting_with_windows(StartupEntry::starting(other))
        .with(|machine, _| machine.shortcut = Some(other.into()));
    let fake = fake.with_alias(other, Fake::new().exe());
    assert_eq!(run(&fake, DELETE), UninstallOutcome::Done);
    assert_eq!(fake.machine(), Fake::new().machine(), "nothing is left");
}

/// The same with another folder in the entry.
fn listed_in(fake: Fake, location: &str) -> Fake {
    fake.with(|machine, _| {
        if let Some(registration) = &mut machine.registration {
            registration.location = location.into();
        }
    })
}

#[test]
fn a_folder_that_no_setup_creates_is_never_touched() {
    let desktop = r"C:\Users\Test\Desktop";
    let exe = Path::new(r"C:\Users\Test\Desktop\earrust.exe");
    let left = || Left::ForeignFolder(desktop.into());
    let gone = [exe.to_path_buf()];

    // The user's own copy is there, with a shortcut and all.
    let start = || {
        listed_in(installed(), desktop)
            .running_from(exe)
            .starting_with_windows(StartupEntry::starting(exe))
            .with(|machine, _| machine.shortcut = Some(exe.into()))
    };
    for has_usual in [true, false] {
        let fake = start().with(|machine, folders| {
            if !has_usual {
                machine.programs.remove(&folders.exe());
                machine.running.retain(|running| running == exe);
            }
        });
        let before = fake.machine();
        let found = find_installation(&fake).expect("readable").expect("listed");
        assert_eq!(found.exe, fake.exe(), "never the one on the desktop");
        assert_eq!(found.version.is_some(), has_usual);

        let outcome = run(&fake, KEEP);
        assert_eq!(outcome, UninstallOutcome::Incomplete(vec![left()]));
        assert_eq!(outcome.exit_code(), exit_code::DONE);
        assert!(outcome.is_gone());
        let after = fake.machine();
        assert_eq!(after.registration, None);
        assert!(after.programs.into_keys().eq(gone.clone()));
        assert_eq!(after.running, gone);
        assert_eq!(after.shortcut, before.shortcut);
        assert_eq!(after.startup, before.startup);
        assert_eq!(after.files, before.files);
        assert!(!fake.log().iter().any(|entry| entry.contains(desktop)));
    }
}

#[test]
fn an_unfinished_entry_leads_to_the_usual_place() {
    // The setup was ended while writing it.
    for location in ["", "EarRust"] {
        let fake = listed_in(installed(), location);
        assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
        let machine = fake.machine();
        assert!(machine.programs.is_empty());
        assert_eq!(machine.registration, None);
        assert_eq!(machine.shortcut, None);
        assert_eq!(machine.startup, StartupEntry::default());
    }
}

#[test]
fn without_the_program_the_rest_goes() {
    let without = || {
        installed().with(|machine, _| {
            machine.programs.clear();
            machine.running.clear();
        })
    };
    let fake = without();
    let found = find_installation(&fake).expect("readable").expect("listed");
    assert_eq!((found.exe, found.version), (fake.exe(), None));
    let outcome = run(&fake, DELETE);
    assert_eq!(outcome, UninstallOutcome::Done);
    assert_eq!(fake.machine(), Fake::new().machine(), "nothing is left");

    // And what is not about that program stays.
    let portable = Fake::portable();
    let fake = without()
        .starting_with_windows(StartupEntry::starting(portable))
        .with(|machine, _| machine.shortcut = Some(portable.into()));
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let machine = fake.machine();
    assert_eq!(machine.shortcut.as_deref(), Some(portable));
    assert!(machine.startup.is_for(portable));
    assert_eq!(machine.registration, None);
}

#[test]
fn an_entry_that_stays_is_a_failure_every_time() {
    let fake = installed().failing(Call::Unregister, When::Always, Trouble::Os(5));
    let left = UninstallOutcome::Incomplete(vec![Left::Registration(Reason::NotWritable)]);
    for _ in 0..2 {
        let outcome = run(&fake, KEEP);
        assert_eq!(outcome, left);
        assert_eq!(outcome.exit_code(), exit_code::FAILED);
    }
}

#[test]
fn a_copy_in_another_folder_of_ours_is_the_listed_one() {
    let exe = Path::new(r"C:\Apps\earrust\earrust.exe");
    let fake = Fake::new().installed("0.1.0").with(|machine, _| {
        machine.programs.insert(exe.into(), None);
    });
    let fake = listed_in(fake, r"C:\Apps\earrust\");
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
fn a_later_step_that_fails_does_not_stop_the_others() {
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
        assert!(machine.programs.is_empty() && outcome.is_gone());
        assert_eq!(
            machine.registration.is_none(),
            call != Call::Unregister,
            "{call:?}"
        );
        let last = fake.log().pop();
        let ends_with_the_list = last.as_deref() == Some("unregister");
        assert_eq!(ends_with_the_list, machine.registration.is_none());
    }
}

#[test]
fn a_program_that_cannot_be_removed_keeps_everything() {
    for (trouble, reason) in [
        (Trouble::Os(5), Reason::NotWritable),
        (Trouble::NotWritable, Reason::NotWritable),
        (Trouble::Busy, Reason::Busy),
    ] {
        let fake = installed().failing(Call::RemoveProgram, When::Always, trouble);
        let before = fake.machine();
        let outcome = run(&fake, DELETE);
        let left = vec![Left::Program(reason)];
        assert_eq!(outcome, UninstallOutcome::Incomplete(left));
        assert_ne!(outcome.exit_code(), exit_code::DONE);
        assert!(!outcome.is_gone());
        assert_eq!(fake.machine(), before, "it runs again");
        assert!(fake.is_at_rest());
    }
}

#[test]
fn a_program_that_stays_is_only_started_if_it_had_quit() {
    let stays = |fake: Fake| fake.failing(Call::RemoveProgram, When::Always, Trouble::Os(5));
    let started = |fake: &Fake| fake.log().iter().any(|it| it.starts_with("start "));
    let program = || Left::Program(Reason::NotWritable);

    let fake = stays(
        Fake::new()
            .installed("0.1.0")
            .running_from(Fake::portable()),
    );
    assert_eq!(
        run(&fake, KEEP),
        UninstallOutcome::Incomplete(vec![program()])
    );
    assert!(!started(&fake), "nobody was asked to quit");

    let fake = stays(installed().refusing_to_quit());
    let left = vec![Left::Running, program()];
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Incomplete(left));
    assert!(!started(&fake), "it is running already");

    let fake = stays(installed()).failing(Call::Start, When::Always, Trouble::Os(5));
    let outcome = run(&fake, KEEP);
    let UninstallOutcome::Incomplete(left) = &outcome else {
        panic!("{outcome:?}");
    };
    // Not that something could not be written.
    let denied = |it: &Reason| matches!(it, Reason::Other { code: Some(5), .. });
    assert!(
        matches!(&left[..], [it, Left::NotRestarted(why)] if *it == program() && denied(why)),
        "{left:?}"
    );
    assert_eq!(outcome.exit_code(), exit_code::FAILED);
}

#[test]
fn a_copy_that_says_nothing_about_itself_may_be_running() {
    let fake = installed().hiding_exes();
    let running = fake.machine().running;
    let left = vec![Left::Running];
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Incomplete(left));
    assert_eq!(fake.machine().running, running, "never asked to quit");
}

#[test]
fn an_old_version_that_still_runs_quits_too() {
    let old = Fake::new().exe().with_extension("exe.update-old");
    let fake = Fake::new().installed("0.1.0").running_from(&old);
    let fake = fake.with(|machine, _| {
        machine.programs.remove(&old);
    });
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    assert!(fake.machine().running.is_empty());
}

#[test]
fn nobody_uninstalls_with_the_account_of_somebody_else() {
    let fake = installed().for_another_user();
    let before = fake.machine();
    let outcome = run(&fake, DELETE);
    let left = vec![Left::Program(Reason::OtherUser)];
    assert_eq!(outcome, UninstallOutcome::Incomplete(left));
    assert_eq!(outcome.exit_code(), exit_code::FAILED);
    assert_eq!(fake.machine(), before);
    assert!(fake.log().is_empty());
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
fn a_program_alone_on_its_volume_moves_next_to_its_folder() {
    let start = || {
        Fake::new()
            .with_programs_on_another_volume()
            .installed("0.1.0")
    };
    let fake = start();
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let aside = aside_next_to(&fake.exe()).expect("not a drive");
    assert_eq!(aside.parent(), Some(&*fake.folders().programs));
    let moved = format!("remove {} to {}", fake.exe().display(), aside.display());
    assert!(fake.log().contains(&moved));

    // The next setup looks for it there.
    let fake = start().with(|machine, _| {
        machine.files.insert(aside.clone());
    });
    fake.sweep_asides().expect("swept");
    assert!(!fake.machine().files.contains(&aside));
}

#[test]
fn a_program_is_not_moved_within_its_own_folder() {
    // Somebody has pointed the temporary folder there.
    let fake = installed().with_temp_next_to_the_program();
    assert_eq!(run(&fake, KEEP), UninstallOutcome::Done);
    let aside = &fake.folders().asides()[0].display().to_string();
    assert!(!fake.log().iter().any(|entry| entry.ends_with(aside)));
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
            Step::RemoveProgram,
            Step::Startup,
            Step::Shortcut,
            Step::DeleteSettings,
            Step::Unregister,
        ]
    );
}
