use super::super::testing::{all_errors, release};
use super::*;

const OFFLINE: Failure = Some(Problem::Offline);

fn offer() -> Offer {
    Offer {
        release: release("0.2.0"),
        can_install: true,
    }
}

fn available() -> State {
    let mut state = State::new();
    let job = state.check().expect("a job");
    assert!(state.checked(job, Ok(Some(offer()))));
    state
}

fn downloading() -> (State, JobId) {
    let mut state = available();
    let (job, _) = state.download().expect("a job");
    (state, job)
}

fn ready() -> State {
    let (mut state, job) = downloading();
    assert!(state.downloaded(job, Ok(())));
    state
}

fn restarting() -> (State, JobId) {
    let mut state = ready();
    let job = state.restart().expect("a job");
    (state, job)
}

fn failed(problem: Problem) -> State {
    let (mut state, job) = downloading();
    assert!(state.downloaded(job, Err(Some(problem))));
    state
}

/// One state for every status, and its name.
fn every_status() -> Vec<State> {
    let mut checking = State::new();
    checking.check();
    let mut up_to_date = State::new();
    let job = up_to_date.check().expect("a job");
    up_to_date.checked(job, Ok(None));
    let mut restoring = failed(Problem::Broken);
    restoring.put_back();
    vec![
        State::new(),
        checking,
        up_to_date,
        available(),
        downloading().0,
        ready(),
        restarting().0,
        failed(Problem::Offline),
        failed(Problem::NotStarted),
        failed(Problem::Broken),
        failed(Problem::Superseded),
        restoring,
    ]
}

fn version(version: &'static str) -> Offer {
    Offer {
        release: release(version),
        can_install: true,
    }
}

#[test]
fn an_update_from_the_first_click_to_the_last() {
    let mut state = State::new();
    assert_eq!(state.status(), Status::Idle);

    let check = state.check().expect("a job");
    assert_eq!(state.status(), Status::Checking);
    assert!(state.checked(check, Ok(Some(offer()))));
    assert_eq!(state.status(), Status::Available);

    let (download, release) = state.download().expect("a job");
    assert_eq!(release, offer().release);
    assert_eq!(state.status(), Status::Downloading { percent: 0 });
    assert!(state.progress(download, 42));
    assert_eq!(state.status(), Status::Downloading { percent: 42 });
    assert!(!state.progress(download, 42));
    assert!(state.downloaded(download, Ok(())));
    assert_eq!(state.status(), Status::Ready);

    let restart = state.restart().expect("a job");
    assert_eq!(state.status(), Status::Restarting);
    assert!(!state.restarted(restart, Ok(())));
    assert_eq!(state.status(), Status::Restarting);
    assert_eq!(state.offer(), Some(&offer()));
}

#[test]
fn nothing_new() {
    let mut state = State::new();
    let job = state.check().expect("a job");
    assert!(state.checked(job, Ok(None)));
    assert_eq!(state.status(), Status::UpToDate);
    assert_eq!(state.offer(), None);
}

/// Everything the user can do, in every status.
#[test]
fn wishes_that_do_not_fit_are_ignored() {
    use Status::*;
    for mut state in every_status() {
        let status = state.status();
        let broken = status == Failed(Problem::Broken);
        let superseded = status == Failed(Problem::Superseded);
        let check = matches!(status, Idle | UpToDate | Failed(_)) && !broken;
        let download = matches!(status, Available | Failed(Problem::Offline));
        let cancel = matches!(status, Downloading { .. });
        let restart = status == Ready;

        if !check {
            assert_eq!(state.check(), None, "{status:?}");
        }
        if !download {
            assert_eq!(state.download(), None, "{status:?}");
        }
        if !cancel {
            assert!(!state.cancel(), "{status:?}");
        }
        if !restart {
            assert_eq!(state.restart(), None, "{status:?}");
        }
        assert_eq!(state.status(), status, "nothing may have changed");

        if !broken {
            assert_eq!(state.put_back(), None, "{status:?}");
        }
        let quietly = matches!(status, Available | Ready) || (check && !superseded);
        assert_eq!(state.may_check_quietly(), quietly, "{status:?}");
        // Exactly the ones that fit do something.
        if check {
            assert!(state.check().is_some(), "{status:?}");
        } else if download {
            assert!(state.download().is_some(), "{status:?}");
        } else if cancel {
            assert!(state.cancel(), "{status:?}");
        } else if restart {
            assert!(state.restart().is_some(), "{status:?}");
        } else if broken {
            assert!(state.put_back().is_some(), "{status:?}");
        }
    }
    assert!(failed(Problem::Offline).download().is_some());
}

#[test]
fn a_cancelled_download_can_be_started_again() {
    let (mut state, first) = downloading();
    state.progress(first, 50);
    assert!(state.cancel());
    assert_eq!(state.status(), Status::Available);

    // The worker did not notice in time.
    for late in [Ok(()), Err(None), Err(OFFLINE)] {
        assert!(!state.progress(first, 60));
        assert!(!state.downloaded(first, late));
        assert_eq!(state.status(), Status::Available);
    }

    let (second, _) = state.download().expect("a job");
    assert_ne!(first, second);
    assert!(!state.progress(first, 99));
    assert!(!state.downloaded(first, Ok(())));
    assert_eq!(state.status(), Status::Downloading { percent: 0 });
    assert!(state.progress(second, 1));
    assert!(state.downloaded(second, Ok(())));
    assert_eq!(state.status(), Status::Ready);
}

#[test]
fn answers_count_once() {
    let mut state = State::new();
    let check = state.check().expect("a job");
    assert!(state.checked(check, Ok(None)));
    assert!(!state.checked(check, Ok(Some(offer()))));
    assert!(!state.checked(check, Err(OFFLINE)));
    assert_eq!(state.status(), Status::UpToDate);

    let (mut state, download) = downloading();
    assert!(state.downloaded(download, Ok(())));
    assert!(!state.progress(download, 100));
    assert!(!state.downloaded(download, Err(OFFLINE)));
    assert_eq!(state.status(), Status::Ready);
}

#[test]
fn a_download_that_ends_as_cancelled_is_not_a_failure() {
    let (mut state, job) = downloading();
    assert!(state.downloaded(job, Err(None)));
    assert_eq!(state.status(), Status::Available);
}

#[test]
fn trying_again_continues_with_the_step_that_failed() {
    // A failed check forgets the release, so a check is all that is left.
    let mut state = failed(Problem::NotStarted);
    assert!(state.offer().is_some());
    let job = state.check().expect("a job");
    assert!(state.checked(job, Err(OFFLINE)));
    assert_eq!(state.status(), Status::Failed(Problem::Offline));
    assert_eq!(state.offer(), None);
    assert_eq!(state.download(), None);
    assert!(state.check().is_some());

    // A failed download remembers it.
    let mut state = failed(Problem::BadRelease);
    assert_eq!(state.offer(), Some(&offer()));
    assert!(state.download().is_some());
}

#[test]
fn a_failed_restart_keeps_the_app_going() {
    for problem in [Problem::NotStarted, Problem::Broken, Problem::Disk] {
        let (mut state, job) = restarting();
        assert!(state.restarted(job, Err(Some(problem))));
        assert_eq!(state.status(), Status::Failed(problem));
        assert!(state.offer().is_some());
        // The verified file is gone.
        assert_eq!(state.restart(), None);
        assert_eq!(state.download().is_some(), problem == Problem::Disk);
    }
}

#[test]
fn a_restart_that_was_called_off_leaves_the_release_on_offer() {
    let (mut state, job) = restarting();
    assert!(state.restarted(job, Err(None)));
    assert_eq!(state.status(), Status::Available);
    assert_eq!(state.offer(), Some(&offer()));
    assert!(!state.restarted(job, Err(OFFLINE)), "answers count once");
}

#[test]
fn quitting_waits_while_the_program_is_not_in_its_place() {
    for mut state in every_status() {
        let status = state.status();
        let waits = matches!(status, Status::Restarting | Status::Restoring);
        assert_eq!(state.quit(), waits, "{status:?}");
        assert_eq!(state.status(), status);
    }
}

#[test]
fn quitting_wins_over_a_new_version_that_came_up() {
    let (mut state, _) = restarting();
    assert_eq!(state.fate_of_successor(), Fate::TakeOver);
    assert!(state.quit());
    assert_eq!(state.fate_of_successor(), Fate::End);
}

#[test]
fn a_waiting_download_gives_way_only_to_a_higher_version() {
    let mut state = ready();
    let cannot = Offer {
        can_install: false,
        ..offer()
    };
    for found in [
        Err(OFFLINE),
        Ok(None),
        Ok(Some(offer())),
        Ok(Some(cannot)),
        Ok(Some(version("0.1.9"))),
    ] {
        let job = state.check_quietly().expect("a job");
        assert!(!state.checked(job, found));
        assert_eq!(state.status(), Status::Ready);
        assert_eq!(state.offer(), Some(&offer()));
    }
    let job = state.check_quietly().expect("a job");
    assert!(state.checked(job, Ok(Some(version("0.10.0")))));
    assert_eq!(state.status(), Status::Available);
    assert_eq!(state.offer(), Some(&version("0.10.0")));
    assert_eq!(state.restart(), None, "the download is not up to date");
}

#[test]
fn a_restart_overtakes_an_automatic_check() {
    let mut state = ready();
    let check = state.check_quietly().expect("a job");
    let restart = state.restart().expect("a job");
    assert!(!state.checked(check, Ok(Some(version("0.3.0")))));
    assert_eq!(state.status(), Status::Restarting);
    assert!(state.restarted(restart, Err(Some(Problem::NotStarted))));
}

#[test]
fn an_automatic_check_shows_only_what_it_finds() {
    let mut state = State::new();
    let job = state.check_quietly().expect("a job");
    assert_eq!(state.status(), Status::Idle);
    assert_eq!(state.check_quietly(), None, "one at a time");
    assert!(!state.checked(job, Err(OFFLINE)));
    assert_eq!(state.status(), Status::Idle);

    let job = state.check_quietly().expect("a job");
    assert!(state.checked(job, Ok(Some(offer()))));
    assert_eq!(state.status(), Status::Available);

    // The same release the next day is nothing new, another one is.
    let job = state.check_quietly().expect("a job");
    assert!(!state.checked(job, Ok(Some(offer()))));
    let job = state.check_quietly().expect("a job");
    let newer = Offer {
        release: release("0.3.0"),
        ..offer()
    };
    assert!(state.checked(job, Ok(Some(newer.clone()))));
    assert_eq!(state.offer(), Some(&newer));

    // A failure does not withdraw it; a release that was withdrawn does.
    let job = state.check_quietly().expect("a job");
    assert!(!state.checked(job, Err(OFFLINE)));
    assert_eq!(state.offer(), Some(&newer));
    let job = state.check_quietly().expect("a job");
    assert!(state.checked(job, Ok(None)));
    assert_eq!(state.status(), Status::UpToDate);
}

#[test]
fn a_click_makes_an_automatic_check_visible() {
    let mut state = State::new();
    let job = state.check_quietly().expect("a job");
    assert_eq!(state.check(), None, "it is already running");
    assert_eq!(state.status(), Status::Checking);
    assert!(state.checked(job, Err(OFFLINE)));
    assert_eq!(state.status(), Status::Failed(Problem::Offline));
}

#[test]
fn a_download_overtakes_an_automatic_check() {
    let mut state = available();
    let check = state.check_quietly().expect("a job");
    let (download, _) = state.download().expect("a job");
    assert!(!state.checked(check, Ok(None)));
    assert_eq!(state.status(), Status::Downloading { percent: 0 });
    assert_eq!(state.offer(), Some(&offer()));
    assert!(state.downloaded(download, Ok(())));
}

#[test]
fn a_broken_installation_stays_on_the_screen() {
    let mut state = failed(Problem::Broken);
    assert_eq!(state.check_quietly(), None);
    assert_eq!(state.check(), None);
    assert_eq!(state.download(), None);

    let first = state.put_back().expect("a job");
    assert_eq!(state.status(), Status::Restoring);
    assert_eq!(state.put_back(), None, "one at a time");
    assert!(state.was_put_back(first, false), "visibly in vain");
    assert_eq!(state.status(), Status::Failed(Problem::Broken));

    let second = state.put_back().expect("a job");
    assert!(!state.was_put_back(first, true), "a late answer");
    assert!(state.was_put_back(second, true));
    assert_eq!(state.status(), Status::Failed(Problem::NotStarted));
    assert!(state.check().is_some());
}

#[test]
fn a_newer_version_on_disk_is_not_covered_up() {
    let mut state = failed(Problem::Superseded);
    assert_eq!(state.check_quietly(), None);
    assert_eq!(state.download(), None);
    assert!(state.check().is_some(), "the user may still ask");
}

#[test]
fn without_the_right_to_install_there_is_no_download() {
    let mut state = State::new();
    let job = state.check().expect("a job");
    let offer = Offer {
        can_install: false,
        ..offer()
    };
    assert!(state.checked(job, Ok(Some(offer))));
    assert_eq!(state.download(), None);
    assert_eq!(state.status(), Status::Available);
}

#[test]
fn every_error_has_a_meaning_for_the_user() {
    use Problem::*;
    let problems: Vec<_> = all_errors().iter().map(Problem::of).collect();
    assert_eq!(
        problems,
        [
            Some(Offline),
            Some(TryLater),
            Some(BadRelease),
            Some(BadRelease),
            Some(BadRelease),
            Some(BadRelease),
            Some(BadRelease),
            Some(BadRelease),
            None,
            Some(NotWritable),
            Some(InProgress),
            Some(Disk),
            Some(NotStarted),
            Some(Broken),
            Some(Superseded),
        ]
    );
}
