use super::fake::{Call, Trouble, When};
use super::layout::Registration;
use super::*;

#[test]
fn installing_and_uninstalling_leaves_nothing() {
    let fake = Fake::new();
    let before = fake.machine();
    let options = InstallOptions { autostart: true };
    let installed = install(&fake, options, &mut |_| {}, &Cancel::default());
    let installed = installed.expect("installed");
    open(&fake, &installed.exe).expect("started");
    assert_eq!(fake.machine().running, [fake.exe()]);

    let outcome = uninstall(&fake, UninstallOptions::default(), &mut |_| {});
    assert_eq!(outcome, UninstallOutcome::Done);
    assert_eq!(fake.machine(), before);
}

#[test]
fn after_an_update_the_entry_says_so() {
    let fake = Fake::new().installed("0.1.0");
    refresh(&fake, &fake.exe()).expect("writable");
    let expected = Registration {
        version: fake.own_version().to_string(),
        size_kb: 13_672,
        // What is not about the version stays.
        date: "20260102".into(),
        location: fake.folders().programs.join("EarRust"),
    };
    assert_eq!(fake.machine().registration, Some(expected));
    assert_eq!(fake.log().len(), 1);
    refresh(&fake, &fake.exe()).expect("writable");
    assert_eq!(fake.log().len(), 1, "it is right already");
}

#[test]
fn the_entry_of_another_copy_is_not_touched() {
    let fake = Fake::new()
        .installed("0.1.0")
        .running_from(Fake::portable());
    refresh(&fake, Fake::portable()).expect("nothing to do");
    assert!(fake.log().is_empty());
}

#[test]
fn a_copy_that_is_not_listed_does_not_list_itself() {
    let fake = Fake::new()
        .installed("0.1.0")
        .with(|machine, _| machine.registration = None);
    refresh(&fake, &fake.exe()).expect("nothing to do");
    assert_eq!(fake.machine().registration, None);
    assert!(fake.log().is_empty());
}

#[test]
fn the_entry_is_found_through_a_link_further_up() {
    let other = Path::new(r"C:\Link\EarRust\earrust.exe");
    let fake = Fake::new().installed("0.1.0");
    let fake = fake
        .with_alias(other, Fake::new().exe())
        .with(|machine, _| {
            machine.programs.insert(other.into(), None);
        });
    refresh(&fake, other).expect("writable");
    let version = fake.machine().registration.map(|it| it.version);
    assert_eq!(version, Some(fake.own_version().to_string()));
}

#[test]
fn a_start_that_is_denied_is_not_called_a_write_error() {
    let open_with = |trouble| {
        let fake = Fake::new().installed("0.1.0");
        let fake = fake.failing(Call::Start, When::Always, trouble);
        open(&fake, &fake.exe()).expect_err("the fault")
    };
    for code in [5, 1392] {
        let reason = open_with(Trouble::Os(code));
        assert!(
            matches!(reason, Reason::Other { code: Some(it), .. } if it == code),
            "{reason:?}"
        );
    }
}

/// What somebody sees who picks one of them for a preview.
#[test]
fn the_named_computers_do_what_they_are_called() {
    let install = |name: &str| {
        let fake = Fake::named(name).expect("listed");
        let options = InstallOptions::default();
        let result = install(&fake, options, &mut |_| {}, &Cancel::default());
        let was_running = result.as_ref().is_ok_and(|it| it.was_running);
        (inspect(&fake), result.map_err(|it| it.reason), was_running)
    };
    for name in ["fresh", "older", "same", "damaged"] {
        let (_, result, was_running) = install(name);
        assert!(result.is_ok() && !was_running, "{name}");
    }
    for name in ["running", "portable-running", "update-pending"] {
        assert!(install(name).2, "{name}");
    }
    assert!(matches!(install("newer").0.plan, Plan::Refuse { .. }));
    assert_eq!(install("still-running").1, Err(Reason::StillRunning));
    assert_eq!(install("no-space").1, Err(Reason::DiskFull));
    assert_eq!(install("not-writable").1, Err(Reason::NotWritable));
    assert_eq!(install("busy").1, Err(Reason::Busy));
    assert_eq!(install("linked").1, Err(Reason::Linked));
    let broken = install("broken").1;
    assert!(matches!(
        broken,
        Err(Reason::Other {
            code: Some(1392),
            ..
        })
    ));

    let fake = Fake::named("not-removable").expect("listed");
    let outcome = uninstall(&fake, UninstallOptions::default(), &mut |_| {});
    assert!(!outcome.is_gone());
}
