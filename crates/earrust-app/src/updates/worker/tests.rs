use std::fs;
use std::io::Read;
use std::sync::mpsc;

use earrust_update::Transport;

use super::super::state::State;
use super::super::testing::{self, Installation, PROGRAM, Server, release, whole_program};
use super::*;
use crate::settings::testing::hold;

/// Job numbers only come from a state.
fn jobs() -> impl Iterator<Item = JobId> {
    let mut state = State::new();
    std::iter::from_fn(move || {
        let job = state.check_quietly()?;
        state.checked(job, Ok(None));
        Some(job)
    })
}

fn worker<T: Transport + 'static>(
    installation: &Installation,
    transport: impl Fn() -> T + Send + Sync + 'static,
) -> (Worker, Receiver<Report>) {
    logging_worker(installation, transport, None)
}

fn logging_worker<T: Transport + 'static>(
    installation: &Installation,
    transport: impl Fn() -> T + Send + Sync + 'static,
    last_check: Option<LastCheck>,
) -> (Worker, Receiver<Report>) {
    let exe = installation.exe();
    let target = exe.clone();
    Worker::with(
        move || testing::updater(exe.clone(), transport()),
        move || earrust_update::can_install(&target),
        last_check,
    )
}

fn server(version: &'static str) -> Server<fn() -> Box<dyn Read>> {
    Server {
        version,
        body: whole_program,
    }
}

/// The result of the next download, past all progress.
fn downloaded(reports: &Receiver<Report>) -> (JobId, Result<()>) {
    loop {
        match reports.recv_blocking().expect("a report") {
            Report::Progress(..) => {}
            Report::Downloaded(job, result) => return (job, result),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_check_says_what_can_be_done() {
    let installation = Installation::new("check");
    let job = jobs().next().expect("a job");

    let (newer, reports) = worker(&installation, || server("0.2.0"));
    newer.check(job);
    match reports.recv_blocking().expect("a report") {
        Report::Checked(answered, Ok(Some(offer))) => {
            assert_eq!(answered, job);
            assert_eq!(offer.release, release("0.2.0"));
            assert!(offer.can_install);
        }
        other => panic!("{other:?}"),
    }

    let (same, reports) = worker(&installation, || server("0.1.0"));
    same.check(job);
    let report = reports.recv_blocking().expect("a report");
    assert!(matches!(report, Report::Checked(_, Ok(None))), "{report:?}");
    assert_eq!(installation.files(), ["earrust.exe"]);
}

#[test]
fn only_a_complete_source_may_replace_the_program() {
    let installation = Installation::new("target");
    for complete in [true, false] {
        let source = Source {
            endpoint: earrust_update::Endpoint::github(),
            current: earrust_update::Version::new(0, 1, 0),
            complete,
        };
        let (worker, _) = Worker::new(source.clone(), Some(installation.exe()), None);
        assert_eq!((worker.shared.can_install)(), complete);
        let (worker, _) = Worker::new(source, None, None);
        assert!(!(worker.shared.can_install)());
    }
}

#[test]
fn a_download_waits_until_it_is_discarded() {
    let installation = Installation::new("discard");
    let (worker, reports) = worker(&installation, || server("0.2.0"));
    let [first, second] = std::array::from_fn(|index| jobs().nth(index).expect("a job"));
    let staged = [
        "earrust.exe",
        "earrust.exe.update-lock",
        "earrust.exe.update-new",
    ];

    worker.download(first, release("0.2.0"), Cancel::default());
    let (job, result) = downloaded(&reports);
    assert_eq!(job, first);
    result.expect("downloaded");
    assert_eq!(installation.files(), staged);

    // A late answer to another job does not concern it.
    worker.discard(second);
    assert_eq!(installation.files(), staged);
    worker.discard(first);
    assert_eq!(installation.files(), ["earrust.exe"]);

    worker.download(second, release("0.2.0"), Cancel::default());
    downloaded(&reports).1.expect("downloaded");
    worker.discard_all();
    assert_eq!(installation.files(), ["earrust.exe"]);
}

/// Hands out the program once it is told to.
struct Gate {
    open: mpsc::Receiver<()>,
    rest: &'static [u8],
}

impl Read for Gate {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // An error means that the other side is gone: open for good.
        let _ = self.open.recv();
        self.rest.read(buffer)
    }
}

#[test]
fn a_new_download_waits_for_a_cancelled_one_to_end() {
    let installation = Installation::new("again");
    let (opener, gate) = mpsc::channel();
    let gate = Mutex::new(Some(gate));
    let (began, begun) = mpsc::channel();
    let gate = Arc::new(move || -> Box<dyn Read> {
        let _ = began.send(());
        // The first one hangs, all others do not.
        match gate.lock().expect("gate").take() {
            Some(open) => Box::new(Gate {
                open,
                rest: &PROGRAM,
            }),
            None => whole_program(),
        }
    });
    let (worker, reports) = worker(&installation, move || {
        let gate = gate.clone();
        Server {
            version: "0.2.0",
            body: move || gate(),
        }
    });
    let [first, second] = std::array::from_fn(|index| jobs().nth(index).expect("a job"));

    let cancel = Cancel::default();
    worker.download(first, release("0.2.0"), cancel.clone());
    begun.recv().expect("the first download has begun");
    cancel.cancel();
    worker.download(second, release("0.2.0"), Cancel::default());
    // Must not block, although the files are in use.
    worker.discard_all();
    drop(opener);

    let (job, result) = downloaded(&reports);
    assert_eq!(job, first);
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    let (job, result) = downloaded(&reports);
    assert_eq!(job, second);
    result.expect("not hindered by the first one");
}

#[test]
fn a_version_that_does_not_start_is_undone() {
    let installation = Installation::new("undone");
    let (worker, reports) = worker(&installation, || server("0.2.0"));
    let job = jobs().next().expect("a job");
    worker.download(job, release("0.2.0"), Cancel::default());
    downloaded(&reports).1.expect("downloaded");

    worker.restart(job, Vec::new(), Cancel::default());
    let report = reports.recv_blocking().expect("a report");
    assert!(
        matches!(report, Report::Restarted(_, Err(Error::StartFailed(_)))),
        "{report:?}"
    );
    let contents = fs::read_to_string(installation.exe()).expect("readable");
    assert_eq!(contents, Installation::CONTENTS);

    // It has been used up.
    worker.restart(job, Vec::new(), Cancel::default());
    let report = reports.recv_blocking().expect("a report");
    assert!(
        matches!(report, Report::Restarted(_, Err(Error::Io(_)))),
        "{report:?}"
    );
}

#[test]
fn a_restart_that_was_called_off_changes_nothing() {
    let installation = Installation::new("called-off");
    let (worker, reports) = worker(&installation, || server("0.2.0"));
    let job = jobs().next().expect("a job");
    worker.download(job, release("0.2.0"), Cancel::default());
    downloaded(&reports).1.expect("downloaded");

    let cancel = Cancel::default();
    cancel.cancel();
    // Any attempt to replace the program would fail with another error.
    let held = hold(&installation.exe());
    worker.restart(job, Vec::new(), cancel);
    let report = reports.recv_blocking().expect("a report");
    drop(held);
    assert!(
        matches!(report, Report::Restarted(_, Err(Error::Cancelled))),
        "{report:?}"
    );
    let contents = fs::read_to_string(installation.exe()).expect("readable");
    assert_eq!(contents, Installation::CONTENTS);
    assert_eq!(installation.files(), ["earrust.exe"]);
}

#[test]
fn an_old_version_can_be_put_back_later() {
    let installation = Installation::new("put-back");
    let (exe, backup) = (
        installation.exe(),
        installation.exe().with_extension("exe.update-old"),
    );
    fs::rename(&exe, &backup).expect("renamed");
    let (worker, reports) = worker(&installation, || server("0.2.0"));
    let job = jobs().next().expect("a job");
    let put_back = || {
        worker.put_back(job, exe.clone(), backup.clone());
        reports.recv_blocking().expect("a report")
    };
    let report = put_back();
    assert!(matches!(report, Report::PutBack(_, Ok(()))), "{report:?}");
    assert_eq!(installation.files(), ["earrust.exe"]);
    // There is nothing left to put back.
    let report = put_back();
    assert!(matches!(report, Report::PutBack(_, Ok(()))), "{report:?}");
    assert_eq!(installation.files(), ["earrust.exe"]);
}

struct Unreachable;

impl Transport for Unreachable {
    fn get(&self, _: &earrust_update::Request) -> Result<earrust_update::Response> {
        Err(Error::Network("test".into()))
    }
}

#[test]
fn the_time_of_a_check_is_noted_if_a_server_was_reached() {
    let installation = Installation::new("noted");
    let file = LastCheck::next_to(&installation.exe());
    let job = jobs().next().expect("a job");

    let (offline, reports) = logging_worker(&installation, || Unreachable, Some(file.clone()));
    offline.check(job);
    reports.recv_blocking().expect("a report");
    assert_eq!(file.read(), None);

    let online = || server("0.1.0");
    let (online, reports) = logging_worker(&installation, online, Some(file.clone()));
    online.check(job);
    reports.recv_blocking().expect("a report");
    assert!(file.read().is_some());
}

#[test]
fn progress_is_reported_sparingly() {
    let start = Instant::now();
    let at = |millis| start + Duration::from_millis(millis);
    let of_1000 = |received| Progress {
        received,
        total: 1000,
    };
    let mut meter = Meter::new();
    assert_eq!(meter.read(of_1000(9), at(0)), None, "still zero");
    assert_eq!(meter.read(of_1000(10), at(1)), Some(1));
    assert_eq!(meter.read(of_1000(500), at(50)), None, "too soon");
    assert_eq!(meter.read(of_1000(509), at(101)), Some(50));
    assert_eq!(meter.read(of_1000(509), at(900)), None, "nothing new");
    assert_eq!(meter.read(of_1000(990), at(1001)), Some(99));
    assert_eq!(meter.read(of_1000(1000), at(1002)), Some(100));
    assert_eq!(meter.read(of_1000(1000), at(5000)), None);
}

#[test]
fn percentages_are_whole_and_within_bounds() {
    for (received, total, expected) in [
        (0, 100, 0),
        (999, 1000, 99),
        (1000, 1000, 100),
        (5, 0, 100),
        (u64::MAX, u64::MAX, 100),
        (u64::MAX, 1, 100),
    ] {
        assert_eq!(percent(Progress { received, total }), expected);
    }
}
