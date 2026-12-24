use std::path::Path;
use std::time::Instant;

use earrust_update::Version;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::UI::Shell::CommandLineToArgvW;
use windows::core::HSTRING;

use super::super::fake::{Call, Fake, Trouble, When};
use super::super::layout::{Registration, Value};
use super::super::startup::StartupEntry;
use super::super::ui::state::{Action, Command, Machine};
use super::super::ui::window::look;
use super::*;
use crate::cli::{Options, Task};
use crate::settings::testing::{Folder, language};

fn quiet_install(fake: &Fake) -> i32 {
    let code = run_quietly(fake, Mode::Install);
    assert!(fake.is_at_rest());
    code
}

fn quiet_uninstall(fake: &Fake) -> i32 {
    let code = run_quietly(fake, Mode::Uninstall);
    assert!(fake.is_at_rest());
    code
}

fn switched_off(fake: &Fake) -> StartupEntry {
    StartupEntry {
        approval: Some(vec![3, 0, 0]),
        ..StartupEntry::starting(&fake.exe())
    }
}

#[test]
fn a_first_quiet_installation_starts_with_windows_but_not_now() {
    let fake = Fake::new();
    assert_eq!(quiet_install(&fake), 0);
    let machine = fake.machine();
    assert_eq!(
        machine.programs.get(&fake.exe()),
        Some(&Some(fake.own_version()))
    );
    assert!(machine.registration.is_some());
    assert_eq!(machine.shortcut, Some(fake.exe()));
    assert_eq!(machine.startup, StartupEntry::starting(&fake.exe()));
    assert!(machine.running.is_empty());
}

#[test]
fn a_quiet_update_leaves_the_choice_and_starts_what_was_running() {
    let exe = Fake::new().exe();
    let fake = Fake::new().installed("0.1.0").running_from(&exe);
    assert_eq!(quiet_install(&fake), 0);
    let machine = fake.machine();
    assert_eq!(machine.programs.get(&exe), Some(&Some(fake.own_version())));
    assert_eq!(machine.startup, StartupEntry::default(), "it was off");
    assert_eq!(machine.running, [exe]);
    let quits = fake.log().iter().filter(|it| it.ends_with("quits")).count();
    assert_eq!(quits, 1, "it is another process now");

    let fake = Fake::new().installed("0.1.0");
    let off = switched_off(&fake);
    let fake = fake.starting_with_windows(off.clone());
    assert_eq!(quiet_install(&fake), 0);
    assert_eq!(fake.machine().startup, off);
    assert!(fake.machine().running.is_empty());
}

#[test]
fn a_copy_that_cannot_be_started_again_is_no_failure() {
    // Denied, and because Windows is shutting down.
    for code in [5, 1115] {
        let fake = Fake::new().installed("0.1.0");
        let exe = fake.exe();
        let fake = fake
            .running_from(exe)
            .failing(Call::Start, When::Always, Trouble::Os(code));
        assert_eq!(quiet_install(&fake), 0, "{code}");
    }
}

/// The two are described as the same.
#[test]
fn quietly_happens_what_the_window_suggests() {
    for name in Fake::NAMES {
        for has_switched_off in [false, true] {
            let new = || {
                let fake = Fake::named(name).expect("listed");
                let off = switched_off(&fake);
                if has_switched_off {
                    fake.starting_with_windows(off)
                } else {
                    fake
                }
            };
            let (quiet, shown) = (new(), new());
            let code = quiet_install(&quiet);

            let now = Instant::now();
            let mut machine = Machine::new(Mode::Install, shown.own_version(), now);
            machine.found(look(&shown, Mode::Install), now);
            let Some(Command::Install(options, cancel)) = machine.press(Action::Install, now)
            else {
                assert_ne!(code, 0, "{name}");
                continue;
            };
            let result = install(&shown, options, &mut |_| {}, &cancel);
            let expected = result.map_or_else(|failure| failure.exit_code(), |_| 0);
            assert_eq!(code, expected, "{name}");
            assert_eq!(quiet.machine().startup, shown.machine().startup, "{name}");
        }
    }
}

#[test]
fn a_quiet_installation_says_why_it_did_not_happen() {
    let locked = || Fake::new().installed("0.1.0").locked();
    assert_eq!(run_quietly(&locked(), Mode::Install), 1618);
    for (name, code) in [
        ("newer", 1638),
        ("busy", 1618),
        ("other-user", 1),
        ("no-space", 1),
        ("not-writable", 1),
        ("still-running", 1),
    ] {
        let fake = Fake::named(name).expect("listed");
        let before = fake.machine();
        assert_eq!(quiet_install(&fake), code, "{name}");
        assert_eq!(fake.machine(), before, "{name}");
    }
}

#[test]
fn quiet_uninstalling_keeps_the_settings() {
    let fake = Fake::new().installed("0.1.0");
    let exe = fake.exe();
    let settings = fake.folders().settings_file();
    let fake = fake.running_from(exe);
    assert_eq!(quiet_uninstall(&fake), 0);
    let machine = fake.machine();
    assert!(machine.programs.is_empty() && machine.running.is_empty());
    assert_eq!(machine.registration, None);
    assert_eq!(machine.shortcut, None);
    assert!(machine.files.contains(&settings));
}

#[test]
fn a_quiet_uninstallation_has_its_exit_codes() {
    let locked = Fake::new().installed("0.1.0").locked();
    assert_eq!(run_quietly(&locked, Mode::Uninstall), 1618);
    let gone =
        Fake::new()
            .installed("0.1.0")
            .failing(Call::Registration, When::Always, Trouble::Os(1392));
    assert_eq!(quiet_uninstall(&gone), 1);
    for (name, code) in [
        // There is nothing to uninstall, which is what was wanted.
        ("fresh", 0),
        ("portable-running", 0),
        ("not-removable", 1),
        ("other-user", 1),
        ("damaged", 0),
    ] {
        let fake = Fake::named(name).expect("listed");
        let before = fake.machine();
        assert_eq!(quiet_uninstall(&fake), code, "{name}");
        let is_unchanged = fake.machine() == before;
        assert_eq!(is_unchanged, name != "damaged", "{name}");
    }
}

#[test]
fn settings_are_read_where_they_are_and_never_created() {
    let folder = Folder::new("setup-command");
    let system = Windows::sandbox(folder.path()).expect("a sandbox");
    let file = system.folders().settings_file();
    assert_eq!(settings_in(system.folders()), Settings::default());
    assert!(!file.exists());

    let text = "animations = off\nlanguage = tr\n";
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("writable");
    std::fs::write(&file, text).expect("writable");
    let settings = settings_in(system.folders());
    assert!(!settings.animations);
    assert_eq!(settings.language, language("tr"));
    assert_eq!(std::fs::read_to_string(&file).expect("there"), text);
    drop(system);
}

#[test]
fn the_file_of_a_setup_can_be_replaced_while_it_runs() {
    let fake = Fake::new()
        .installed("0.1.0")
        .replaced_by(Version::new(9, 9, 9));
    assert_eq!(quiet_install(&fake), 1);
}

/// The arguments of a command line, as Windows passes them on.
fn arguments_of(line: &str) -> Vec<String> {
    let mut count = 0;
    // SAFETY: the line is a terminated string. The result is an array of
    // `count` such strings, which are copied before all of it is freed.
    unsafe {
        let arguments = CommandLineToArgvW(&HSTRING::from(line), &mut count);
        assert!(!arguments.is_null());
        let texts = std::slice::from_raw_parts(arguments, count as usize);
        let texts = texts.iter().map(|text| text.to_string().expect("text"));
        let texts = texts.skip(1).collect();
        LocalFree(Some(HLOCAL(arguments.cast())));
        texts
    }
}

/// Windows starts what an installation has written down, perhaps years ago.
#[test]
fn what_windows_was_told_uninstalls() {
    let registration = Registration {
        location: r"C:\Try it\Programs\EarRust".into(),
        ..Registration::default()
    };
    for sandbox in [None, Some(r"C:\Try it"), Some(r"C:\Try it\")] {
        let values = registration.values(sandbox.map(Path::new));
        for (name, is_quiet) in [("UninstallString", false), ("QuietUninstallString", true)] {
            let found = values.iter().find(|(it, _)| *it == name);
            let Some((_, Value::Text(line))) = found else {
                panic!("no {name}");
            };
            let options = Options::parse(arguments_of(line)).expect("valid");
            let expected = Setup {
                mode: Mode::Uninstall,
                is_quiet,
                computer: sandbox.map_or(Computer::Real, |it| Computer::Sandbox(it.into())),
            };
            assert_eq!(options.task, Task::Setup(expected), "{line}");
        }
    }
}
