use super::super::super::Fake;
use super::super::super::fake::{Call, Trouble, When};
use super::*;

fn older() -> Fake {
    Fake::new().installed("0.1.0")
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
