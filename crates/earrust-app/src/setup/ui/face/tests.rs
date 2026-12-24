use std::time::Duration;

use earrust_update::Version;

use super::super::super::{Fake, Installed, Progress, UninstallOutcome};
use super::super::state::{Outcome, Success};
use super::super::window::look;
use super::*;
use crate::strings::LANGUAGES;

fn english() -> &'static Strings {
    LANGUAGES[0].strings
}

struct Shown {
    machine: Machine,
    now: Instant,
}

impl Shown {
    fn new(mode: Mode, preset: &str) -> Self {
        Self::on(mode, &Fake::named(preset).expect("a preset"))
    }

    fn on(mode: Mode, system: &Fake) -> Self {
        let now = Instant::now();
        let mut machine = Machine::new(mode, Version::new(9, 9, 9), now);
        machine.found(look(system, mode), now);
        Self { machine, now }
    }

    fn press(mut self, action: Action) -> Self {
        assert!(self.machine.press(action, self.now).is_some());
        self
    }

    fn end(mut self, outcome: Outcome) -> Self {
        self.machine.finished(outcome, self.now);
        self.now += Duration::from_secs(1);
        self
    }

    fn face(&self) -> Face {
        Face::of(&self.machine, english(), self.now)
    }

    fn failed(reason: Reason, recovery: Recovery) -> Self {
        let step = Step::Copy;
        Self::new(Mode::Install, "fresh")
            .press(Action::Install)
            .end(Outcome::Install(Err(Failure {
                reason,
                step,
                recovery,
            })))
    }

    fn left(left: Vec<Left>) -> Self {
        Self::new(Mode::Uninstall, "same")
            .press(Action::Uninstall)
            .end(Outcome::Uninstall(UninstallOutcome::Incomplete(left)))
    }
}

fn labels(face: &Face) -> [Option<&str>; 2] {
    [&face.foot.primary, &face.foot.secondary].map(|button| button.map(|button| button.label))
}

fn lines(face: &Face) -> Vec<String> {
    face.head
        .lines
        .iter()
        .map(|line| line.full().into())
        .collect()
}

#[test]
fn a_first_installation_says_where_and_asks_about_starting() {
    let face = Shown::new(Mode::Install, "fresh").face();
    assert!(face.head.is_name);
    assert_eq!(labels(&face), [Some("Install"), None]);
    let line = face.foot.line.expect("the folder").full();
    assert_eq!(
        line,
        r"Installs to C:\Users\Test\AppData\Local\Programs\EarRust"
    );
    assert!(matches!(
        face.body,
        Body::Switch(SwitchFace { on: true, .. })
    ));
}

#[test]
fn an_update_names_both_versions_and_asks_nothing() {
    let shown = Shown::new(Mode::Install, "older");
    let own = shown.machine.version().to_string();
    let face = shown.face();
    assert_eq!(labels(&face), [Some("Update"), None]);
    assert_eq!(face.body, Body::Nothing);
    assert_eq!(
        face.head.versions,
        Versions::Change("0.1.0".into(), own.into())
    );
    let line = face.foot.line.expect("the version").full();
    assert_eq!(line, "Version 0.1.0 is installed");
    let face = Shown::new(Mode::Install, "same").face();
    assert_eq!(labels(&face), [Some("Reinstall"), None]);
}

#[test]
fn nobody_claims_to_know_the_version_of_a_damaged_program() {
    let shown = Shown::new(Mode::Install, "damaged");
    let own = shown.machine.version().to_string();
    let face = shown.face();
    assert_eq!(labels(&face), [Some("Repair"), None]);
    // That is the one to be installed.
    assert_eq!(face.head.versions, Versions::One(own.into()));
    let line = face.foot.line.expect("what is there").full();
    assert_eq!(line, "The installed EarRust is damaged");
}

#[test]
fn a_success_says_where_to_find_what_runs() {
    let done = |restart| {
        let system = Fake::new();
        let installed = Installed {
            exe: system.exe(),
            version: Version::new(9, 9, 9),
            was_running: false,
            starts_with_windows: false,
        };
        Shown::on(Mode::Install, &system)
            .press(Action::Install)
            .end(Outcome::Install(Ok(Success { installed, restart })))
            .face()
    };
    let face = done(None);
    assert_eq!(face.head.title, english().setup_done);
    assert_eq!(lines(&face), [english().setup_open_hint]);
    assert_eq!(labels(&face), [Some("Open EarRust"), Some("Close")]);
    let face = done(Some(Ok(())));
    assert_eq!(face.head.title, english().setup_done);
    assert_eq!(lines(&face), [english().setup_done_hint]);
    assert_eq!(labels(&face), [Some("Close"), None]);

    let blocked = Reason::Other {
        code: Some(1260),
        message: String::new(),
    };
    let face = done(Some(Err(blocked)));
    assert_eq!(face.head.title, "EarRust is installed");
    assert_eq!(
        lines(&face),
        [
            "EarRust couldn't be started",
            "Windows reported an error (1260)"
        ]
    );
    assert_eq!(labels(&face), [Some("Open EarRust"), Some("Close")]);
    // Nothing about a folder.
    let face = done(Some(Err(Reason::NotWritable)));
    assert_eq!(lines(&face), ["EarRust couldn't be started"]);
}

#[test]
fn a_program_that_had_to_quit_for_nothing_is_not_unchanged() {
    let kept = |not_restarted| Kept {
        reason: Some(Reason::NotWritable),
        not_restarted,
    };
    let texts = |kept| {
        let lines = still_there(&kept, english()).into_iter();
        lines.map(|line| line.full()).collect::<Vec<_>>()
    };
    assert_eq!(
        texts(kept(None)),
        [english().not_writable, english().uninstall_unchanged]
    );
    assert_eq!(
        texts(kept(Some(Reason::NotWritable))),
        [english().not_writable, english().setup_not_started]
    );
}

#[test]
fn a_folder_that_was_moved_can_be_moved_back() {
    let linked = Reason::Linked;
    let install = Shown::failed(linked.clone(), Recovery::Complete).face();
    assert_eq!(install.head.title, english().setup_failed);
    assert_eq!(lines(&install), [english().setup_linked]);
    let uninstall = Shown::left(vec![Left::Program(linked)]).face();
    assert_eq!(uninstall.head.title, english().uninstall_refused);
    assert_eq!(
        lines(&uninstall),
        [english().setup_linked, english().uninstall_unchanged]
    );
    for face in [install, uninstall] {
        assert_eq!(labels(&face), [Some("Try again"), Some("Close")]);
    }
}

#[test]
fn windows_is_told_what_it_waits_for() {
    let mut shown = Shown::new(Mode::Install, "fresh");
    assert_eq!(block_reason(&shown.machine, english()), None);
    shown = shown.press(Action::Install);
    let reason = block_reason(&shown.machine, english());
    assert_eq!(reason, Some("Installing EarRust…"));
    shown = Shown::new(Mode::Uninstall, "same").press(Action::Uninstall);
    let reason = block_reason(&shown.machine, english());
    assert_eq!(reason, Some("Removing EarRust…"));
}

#[test]
fn every_reason_has_a_text() {
    let other = |code| Reason::Other {
        code,
        message: "for the log".into(),
    };
    for (reason, text) in [
        (
            Reason::NewerInstalled(Version::new(9, 0, 0)),
            english().setup_newer,
        ),
        (Reason::Busy, english().setup_busy),
        (Reason::StillRunning, english().setup_still_running),
        (Reason::NotWritable, english().not_writable),
        (Reason::DiskFull, english().setup_no_space),
        (Reason::OtherUser, english().setup_other_user),
        (Reason::Linked, english().setup_linked),
        (other(Some(1392)), "Windows reported an error (1392)"),
        (
            other(Some(-2_147_467_259)),
            "Windows reported an error (0x80004005)",
        ),
        (other(None), english().setup_unexpected),
    ] {
        assert_eq!(describe(&reason, english()).as_deref(), Some(text));
    }
    assert_eq!(describe(&Reason::Cancelled, english()), None);
}

#[test]
fn a_failure_that_could_not_be_undone_says_so() {
    let undone = Shown::failed(Reason::DiskFull, Recovery::Complete).face();
    assert_eq!(lines(&undone), [english().setup_no_space]);
    assert_eq!(labels(&undone), [Some("Try again"), Some("Close")]);
    let backup = Some(PathBuf::from(r"C:\old.exe"));
    let not = Shown::failed(Reason::DiskFull, Recovery::Incomplete { backup }).face();
    assert_eq!(
        lines(&not),
        [
            english().setup_no_space,
            english().setup_not_undone,
            r"The previous version is here: C:\old.exe"
        ]
    );
    let backup = None;
    let cancelled = Shown::failed(Reason::Cancelled, Recovery::Incomplete { backup }).face();
    assert_eq!(lines(&cancelled), [english().setup_not_undone]);
}

#[test]
fn everything_that_can_be_left_has_a_text() {
    let reason = || Reason::NotWritable;
    let folder = || PathBuf::from(r"C:\Programs\EarRust");
    let all = [
        (Left::Running, "The running EarRust, until you quit it"),
        (
            Left::Startup(reason()),
            "The entry that starts it with Windows",
        ),
        (Left::Shortcut(reason()), "The shortcut in the Start menu"),
        (Left::Settings(reason()), "Your settings"),
        (
            Left::FilesInUse(vec![folder().join("a.exe"), folder().join("b.exe")]),
            r"Files in use in C:\Programs\EarRust",
        ),
        (
            Left::FolderWithFiles(folder()),
            r"Your own files in C:\Programs\EarRust",
        ),
        (
            Left::EmptyFolder(folder()),
            r"The empty folder C:\Programs\EarRust",
        ),
        (
            Left::Registration(reason()),
            "The entry in the list of installed apps",
        ),
        (
            Left::ForeignFolder(folder()),
            r"The folder C:\Programs\EarRust was left as it is",
        ),
    ];
    for (left, text) in &all {
        let line = leftover(left, english()).expect("a text");
        assert_eq!(line.full(), *text);
    }
    let left = all.map(|(left, _)| left).to_vec();
    let Body::List(items) = Shown::left(left.clone()).face().body else {
        panic!("no list");
    };
    assert_eq!(items.len(), left.len());
}

#[test]
fn a_program_that_is_still_there_is_said_to_be() {
    let left = vec![Left::Running, Left::Program(Reason::NotWritable)];
    let face = Shown::left(left).face();
    assert_eq!(face.head.title, english().uninstall_refused);
    assert_eq!(
        lines(&face),
        [english().not_writable, english().uninstall_unchanged]
    );
    assert_eq!(face.body, Body::Nothing);
    assert_eq!(labels(&face), [Some("Try again"), Some("Close")]);
    let face = Shown::left(vec![Left::Running]).face();
    assert_eq!(labels(&face), [Some("Close"), None]);
}

#[test]
fn the_wrong_user_is_told_what_to_do_and_can_only_close() {
    for (mode, title) in [
        (Mode::Install, english().setup_failed),
        (Mode::Uninstall, english().uninstall_refused),
    ] {
        let face = Shown::new(mode, "other-user").face();
        assert_eq!(face.head.title, title);
        assert_eq!(lines(&face), [english().setup_other_user]);
        assert_eq!(labels(&face), [Some("Close"), None]);
    }
}

#[test]
fn a_folder_that_is_not_ours_gets_a_calm_word() {
    let face = Shown::left(vec![Left::ForeignFolder(r"D:\Tools".into())]).face();
    assert_eq!(face.head.title, english().uninstall_done);
    assert_eq!(
        lines(&face),
        [
            english().uninstall_kept,
            r"The folder D:\Tools was left as it is"
        ]
    );
    assert_eq!(labels(&face), [Some("Close"), None]);
}

#[test]
fn a_program_that_is_gone_is_asked_about_without_a_version() {
    let system = Fake::new().installed("0.1.0");
    let system = system.with(|machine, _| machine.programs.clear());
    let face = Shown::on(Mode::Uninstall, &system).face();
    assert_eq!(face.head.title, english().uninstall_question);
    assert_eq!(face.head.versions, Versions::None);
    assert_eq!(labels(&face), [Some("Uninstall"), Some("Cancel")]);
}

#[test]
fn settings_are_only_said_to_be_kept_if_they_were() {
    let removed = || Outcome::Uninstall(UninstallOutcome::Done);
    let mut shown = Shown::new(Mode::Uninstall, "same");
    let face = shown.face();
    assert_eq!(labels(&face), [Some("Uninstall"), Some("Cancel")]);
    assert!(matches!(
        face.body,
        Body::Switch(SwitchFace { on: false, .. })
    ));
    shown.machine.toggle_delete_settings();
    let face = shown.press(Action::Uninstall).end(removed()).face();
    assert!(lines(&face).is_empty());
    let shown = Shown::new(Mode::Uninstall, "same");
    let face = shown.press(Action::Uninstall).end(removed()).face();
    assert_eq!(lines(&face), ["Your settings were kept"]);
}

#[test]
fn the_status_follows_the_step() {
    let mut shown = Shown::new(Mode::Install, "running").press(Action::Install);
    for (step, title) in [
        (Step::Copy, english().setup_working),
        (Step::CloseApp, english().setup_closing),
        (Step::Replace, english().setup_working),
        (Step::Undo, english().setup_undoing),
    ] {
        let fraction = 0.5;
        shown.machine.progress(Progress { step, fraction });
        assert_eq!(shown.face().head.title, title);
    }
}

#[test]
fn paths_lose_their_beginning_first() {
    let line = Line::with_path("In {}", r"C:\Users\Test\Programs\EarRust");
    let within = |length: usize| line.shortened(|text| text.chars().count() <= length);
    assert_eq!(within(99), r"In C:\Users\Test\Programs\EarRust");
    assert_eq!(within(32), r"In …\Users\Test\Programs\EarRust");
    assert_eq!(within(25), r"In …\Programs\EarRust");
    // There is no less.
    assert_eq!(within(1), r"In …\EarRust");
    assert_eq!(Line::new("Text").shortened(|_| false), "Text");
}

#[test]
fn everything_can_be_heard() {
    let reason = Reason::Other {
        code: Some(5),
        message: String::new(),
    };
    let face = Shown::failed(reason, Recovery::Incomplete { backup: None }).face();
    assert_eq!(
        face.spoken(english()),
        "EarRust couldn't be installed. Windows reported an error (5). \
         Not everything could be put back as it was"
    );
    let spoken = Shown::left(vec![Left::Running]).face().spoken(english());
    assert!(spoken.ends_with("Still there: The running EarRust, until you quit it"));
}

#[test]
fn every_screen_has_a_title_and_a_button_for_enter() {
    let refused = Shown::new(Mode::Install, "newer");
    assert_eq!(
        labels(&refused.face()),
        [Some("Open EarRust"), Some("Close")]
    );
    let nothing = Shown::new(Mode::Uninstall, "fresh");
    let busy = Shown::new(Mode::Uninstall, "same")
        .press(Action::Uninstall)
        .end(Outcome::Uninstall(UninstallOutcome::Busy));
    assert_eq!(labels(&busy.face()), [Some("Try again"), Some("Close")]);
    for shown in [refused, nothing, busy] {
        for language in LANGUAGES {
            let face = Face::of(&shown.machine, language.strings, shown.now);
            assert!(!face.head.title.is_empty());
            assert!(face.foot.primary.is_some());
        }
    }
}
