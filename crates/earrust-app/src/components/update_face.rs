//! What the settings say about updates: a pure function from the state of the
//! update to texts and actions.

use gpui::SharedString;

use crate::strings::{Strings, fill};
use crate::updates::{Problem, Status};

/// What is known about updates at a moment.
#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub status: Status,
    /// The version that runs.
    pub current: SharedString,
    /// The version that was found.
    pub version: Option<SharedString>,
    /// Bytes to download.
    pub size: Option<u64>,
    /// Whether this copy of EarRust may replace itself.
    pub can_install: bool,
    /// File names of the old version and of the program, while the old version
    /// could not be put back.
    pub backup: Option<(SharedString, SharedString)>,
}

/// What the main button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateAction {
    Check,
    Download,
    Cancel,
    Restart,
    OpenPage,
    /// Another attempt at restoring the old version.
    PutBack,
}

/// Where the small button next to the main one leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// The release's page, for its notes or for a download by hand.
    WhatsNew,
    ReleasePage,
    /// The old version on the disk.
    Backup,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateLink {
    pub target: LinkTarget,
    pub label: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateFace {
    pub title: SharedString,
    pub line: SharedString,
    /// How much of the download is there, while there is one.
    pub percent: Option<u8>,
    pub action: UpdateAction,
    pub label: &'static str,
    /// Set for the steps that lead to the new version, which stand out.
    pub primary: bool,
    /// Whether the action is possible right now; the button stays either way.
    pub enabled: bool,
    pub link: Option<UpdateLink>,
}

impl UpdateFace {
    pub fn new(info: &UpdateInfo, strings: &'static Strings) -> Self {
        // Only a release that is known can be offered. Without one there is
        // nothing to do but wait for the next state.
        let status = match (info.status, &info.version) {
            (
                Status::Available | Status::Downloading { .. } | Status::Ready | Status::Restarting,
                None,
            ) => Status::Checking,
            (status, _) => status,
        };
        let version = info.version.as_deref().unwrap_or_default();
        let named = |text| SharedString::from(fill(text, version));
        let current = |text| SharedString::from(fill(text, &info.current));
        let whats_new = Some(UpdateLink {
            target: LinkTarget::WhatsNew,
            label: strings.whats_new.into(),
        });
        let check = Self {
            title: strings.updates.into(),
            line: current(strings.installed_version),
            percent: None,
            action: UpdateAction::Check,
            label: strings.check_now,
            primary: false,
            enabled: true,
            link: None,
        };
        match status {
            Status::Idle => check,
            Status::Checking => Self {
                line: strings.checking.into(),
                enabled: false,
                ..check
            },
            Status::UpToDate => Self {
                line: current(strings.up_to_date),
                ..check
            },
            Status::Available if info.can_install => Self {
                title: named(strings.update_available),
                line: match info.size {
                    Some(size) => fill(strings.download_size, &strings.data_size(size)).into(),
                    None => current(strings.installed_version),
                },
                action: UpdateAction::Download,
                label: strings.download,
                primary: true,
                link: whats_new,
                ..check
            },
            Status::Available => Self {
                title: named(strings.update_available),
                line: strings.get_from_page.into(),
                action: UpdateAction::OpenPage,
                label: strings.open_page,
                ..check
            },
            Status::Downloading { percent } => {
                let percent = percent.min(100);
                Self {
                    title: named(strings.downloading),
                    line: fill(strings.percent, &percent.to_string()).into(),
                    percent: Some(percent),
                    action: UpdateAction::Cancel,
                    label: strings.cancel,
                    ..check
                }
            }
            Status::Ready | Status::Restarting => {
                let is_ready = status == Status::Ready;
                Self {
                    title: named(strings.update_ready),
                    line: if is_ready {
                        strings.restart_hint.into()
                    } else {
                        strings.restarting.into()
                    },
                    action: UpdateAction::Restart,
                    label: strings.restart,
                    primary: true,
                    enabled: is_ready,
                    link: whats_new,
                    ..check
                }
            }
            // Looks like the failure it comes from, and may well end in again.
            Status::Restoring => Self {
                title: strings.update_failed.into(),
                line: strings.restoring.into(),
                action: UpdateAction::PutBack,
                label: strings.try_again,
                enabled: false,
                link: backup_link(info, strings),
                ..check
            },
            // Nothing failed for good: the new version only has to be started,
            // which trying again would not do. There may be a newer one yet.
            Status::Failed(Problem::Superseded) => Self {
                title: strings.superseded.into(),
                line: strings.superseded_hint.into(),
                ..check
            },
            Status::Failed(problem) => Self {
                title: if info.version.is_some() || is_after_download(problem) {
                    strings.update_failed.into()
                } else {
                    strings.check_failed.into()
                },
                line: reason(problem, strings).into(),
                action: retry(problem, info),
                label: strings.try_again,
                link: Some(way_out(problem, info, strings)),
                ..check
            },
        }
    }
}

/// Whether it can only have happened while the new version was installed.
fn is_after_download(problem: Problem) -> bool {
    matches!(
        problem,
        Problem::NotStarted | Problem::Broken | Problem::Superseded
    )
}

/// The step that "Try again" goes on with.
fn retry(problem: Problem, info: &UpdateInfo) -> UpdateAction {
    if problem == Problem::Broken {
        UpdateAction::PutBack
    } else if info.version.is_some() && info.can_install && !is_after_download(problem) {
        UpdateAction::Download
    } else {
        UpdateAction::Check
    }
}

/// What the user can do without the update.
fn way_out(problem: Problem, info: &UpdateInfo, strings: &Strings) -> UpdateLink {
    backup_link(info, strings)
        .filter(|_| problem == Problem::Broken)
        .unwrap_or_else(|| UpdateLink {
            target: LinkTarget::ReleasePage,
            label: strings.release_page.into(),
        })
}

fn backup_link(info: &UpdateInfo, strings: &Strings) -> Option<UpdateLink> {
    let (backup, program) = info.backup.as_ref()?;
    Some(UpdateLink {
        target: LinkTarget::Backup,
        label: strings.rename_backup(backup, program).into(),
    })
}

fn reason(problem: Problem, strings: &Strings) -> &'static str {
    match problem {
        Problem::Offline => strings.offline,
        Problem::TryLater => strings.try_later,
        Problem::BadRelease => strings.bad_release,
        Problem::NotWritable => strings.not_writable,
        Problem::InProgress => strings.update_in_progress,
        Problem::Disk => strings.disk_error,
        Problem::NotStarted => strings.not_started,
        Problem::Broken => strings.not_put_back,
        Problem::Superseded => strings.superseded_hint,
    }
}

/// The short form for the mixer page; only for what the user can act on.
pub fn pill_text(info: &UpdateInfo, strings: &Strings) -> Option<SharedString> {
    let text = match info.status {
        Status::Available => strings.pill_available,
        Status::Ready => strings.pill_ready,
        _ => return None,
    };
    Some(fill(text, info.version.as_deref()?).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strings::LANGUAGES;

    const PROBLEMS: [Problem; 9] = [
        Problem::Offline,
        Problem::TryLater,
        Problem::BadRelease,
        Problem::NotWritable,
        Problem::InProgress,
        Problem::Disk,
        Problem::NotStarted,
        Problem::Broken,
        Problem::Superseded,
    ];

    fn info(status: Status) -> UpdateInfo {
        let is_known = !matches!(status, Status::Idle | Status::Checking | Status::UpToDate);
        UpdateInfo {
            status,
            current: "0.1.0".into(),
            version: is_known.then(|| "0.2.0".into()),
            size: is_known.then_some(5_500_000),
            can_install: true,
            backup: matches!(status, Status::Failed(Problem::Broken) | Status::Restoring)
                .then(|| ("earrust.exe.update-old".into(), "earrust.exe".into())),
        }
    }

    fn all() -> Vec<UpdateInfo> {
        let mut all: Vec<_> = [
            Status::Idle,
            Status::Checking,
            Status::UpToDate,
            Status::Available,
            Status::Downloading { percent: 42 },
            Status::Ready,
            Status::Restarting,
            Status::Restoring,
        ]
        .into_iter()
        .chain(PROBLEMS.map(Status::Failed))
        .map(info)
        .collect();
        // The same again with as little as possible known.
        let bare: Vec<_> = all
            .iter()
            .map(|info| UpdateInfo {
                version: None,
                size: None,
                can_install: false,
                backup: None,
                ..info.clone()
            })
            .collect();
        let no_install: Vec<_> = all
            .iter()
            .map(|info| UpdateInfo {
                can_install: false,
                size: None,
                ..info.clone()
            })
            .collect();
        all.extend(bare);
        all.extend(no_install);
        all
    }

    fn face(status: Status, strings: &'static Strings) -> (String, String, &'static str) {
        let face = UpdateFace::new(&info(status), strings);
        (face.title.to_string(), face.line.to_string(), face.label)
    }

    #[test]
    fn nothing_is_empty_or_unfilled_in_any_state() {
        for strings in LANGUAGES.iter().map(|language| language.strings) {
            for info in all() {
                let face = UpdateFace::new(&info, strings);
                let link = face.link.as_ref().map_or("none", |link| &link.label);
                for text in [face.title.as_ref(), face.line.as_ref(), face.label, link] {
                    assert!(!text.trim().is_empty(), "{info:?}");
                    assert!(!text.contains(['{', '}']), "{info:?}: {text}");
                    assert!(!text.contains("  "), "{info:?}: {text}");
                }
            }
        }
    }

    #[test]
    fn says_what_is_going_on_in_english() {
        let texts = |status| face(status, Strings::english());
        let of = |title: &str, line: &str, label| (title.to_owned(), line.to_owned(), label);
        for (status, expected) in [
            (Status::Idle, of("Updates", "Version 0.1.0", "Check now")),
            (Status::Checking, of("Updates", "Checking…", "Check now")),
            (
                Status::UpToDate,
                of("Updates", "0.1.0 is up to date", "Check now"),
            ),
            (
                Status::Available,
                of(
                    "Version 0.2.0 is available",
                    "Download size: 5.2 MB",
                    "Download",
                ),
            ),
            (
                Status::Downloading { percent: 42 },
                of("Downloading 0.2.0", "42%", "Cancel"),
            ),
            (
                Status::Ready,
                of(
                    "Version 0.2.0 is ready",
                    "EarRust restarts briefly",
                    "Restart now",
                ),
            ),
            (
                Status::Restarting,
                of("Version 0.2.0 is ready", "Restarting…", "Restart now"),
            ),
            (
                Status::Failed(Problem::Offline),
                of("The update failed", "GitHub cannot be reached", "Try again"),
            ),
        ] {
            assert_eq!(texts(status), expected);
        }
    }

    #[test]
    fn says_what_is_going_on_in_turkish() {
        let texts = |status| face(status, Strings::turkish());
        let of = |title: &str, line: &str, label| (title.to_owned(), line.to_owned(), label);
        for (status, expected) in [
            (
                Status::Idle,
                of("Güncellemeler", "Sürüm 0.1.0", "Şimdi denetle"),
            ),
            (
                Status::Checking,
                of("Güncellemeler", "Denetleniyor…", "Şimdi denetle"),
            ),
            (
                Status::UpToDate,
                of("Güncellemeler", "Sürüm 0.1.0 güncel", "Şimdi denetle"),
            ),
            (
                Status::Available,
                of("Yeni sürüm: 0.2.0", "İndirme boyutu: 5,2 MB", "İndir"),
            ),
            (
                Status::Downloading { percent: 42 },
                of("0.2.0 indiriliyor", "%42", "İptal"),
            ),
            (
                Status::Ready,
                of(
                    "Sürüm 0.2.0 hazır",
                    "EarRust kapanıp açılır",
                    "Yeniden başlat",
                ),
            ),
            (
                Status::Restarting,
                of(
                    "Sürüm 0.2.0 hazır",
                    "Yeniden başlatılıyor…",
                    "Yeniden başlat",
                ),
            ),
            (
                Status::Failed(Problem::Offline),
                of(
                    "Güncelleme yapılamadı",
                    "GitHub'a ulaşılamıyor",
                    "Yeniden dene",
                ),
            ),
        ] {
            assert_eq!(texts(status), expected);
        }
    }

    #[test]
    fn every_problem_has_a_reason_of_its_own() {
        for strings in LANGUAGES.iter().map(|language| language.strings) {
            let mut reasons = PROBLEMS.map(|problem| reason(problem, strings)).to_vec();
            reasons.sort_unstable();
            reasons.dedup();
            assert_eq!(reasons.len(), PROBLEMS.len());
        }
    }

    #[test]
    fn the_action_matches_the_status() {
        let action = |status| {
            let face = UpdateFace::new(&info(status), Strings::english());
            (face.action, face.enabled)
        };
        for (status, expected) in [
            (Status::Idle, (UpdateAction::Check, true)),
            (Status::Checking, (UpdateAction::Check, false)),
            (Status::UpToDate, (UpdateAction::Check, true)),
            (Status::Available, (UpdateAction::Download, true)),
            (
                Status::Downloading { percent: 0 },
                (UpdateAction::Cancel, true),
            ),
            (Status::Ready, (UpdateAction::Restart, true)),
            (Status::Restarting, (UpdateAction::Restart, false)),
        ] {
            assert_eq!(action(status), expected, "{status:?}");
        }
    }

    #[test]
    fn only_the_way_to_the_new_version_stands_out() {
        for info in all() {
            let face = UpdateFace::new(&info, Strings::english());
            let expected = match info.status {
                Status::Available => info.can_install && info.version.is_some(),
                Status::Ready | Status::Restarting => info.version.is_some(),
                _ => false,
            };
            assert_eq!(face.primary, expected, "{info:?}");
        }
    }

    #[test]
    fn trying_again_goes_on_with_the_step_that_failed() {
        for problem in PROBLEMS {
            let known = info(Status::Failed(problem));
            let expected = match problem {
                Problem::NotStarted | Problem::Superseded => UpdateAction::Check,
                Problem::Broken => UpdateAction::PutBack,
                _ => UpdateAction::Download,
            };
            assert_eq!(UpdateFace::new(&known, Strings::english()).action, expected);
            let unknown = UpdateInfo {
                version: None,
                ..known
            };
            let face = UpdateFace::new(&unknown, Strings::english());
            let (action, title) = match problem {
                Problem::Broken => (UpdateAction::PutBack, "The update failed"),
                Problem::NotStarted => (UpdateAction::Check, "The update failed"),
                Problem::Superseded => (UpdateAction::Check, "A newer version is installed"),
                _ => (UpdateAction::Check, "The check failed"),
            };
            assert_eq!((face.action, face.title.as_ref()), (action, title));
        }
    }

    #[test]
    fn a_missing_program_can_be_put_back_by_the_app_or_by_hand() {
        for (strings, line, label, by_hand) in [
            (
                Strings::english(),
                "Old version was not restored",
                "Try again",
                "Show the file: delete earrust.exe if present,\nthen rename earrust.exe.update-old to earrust.exe",
            ),
            (
                Strings::turkish(),
                "Eski sürüm geri konamadı",
                "Yeniden dene",
                "Dosyayı göster: earrust.exe varsa silin,\nsonra earrust.exe.update-old adını earrust.exe yapın",
            ),
        ] {
            let mut info = info(Status::Failed(Problem::Broken));
            let face = UpdateFace::new(&info, strings);
            assert_eq!((face.line.as_ref(), face.label), (line, label));
            assert_eq!((face.action, face.enabled), (UpdateAction::PutBack, true));
            let expected = UpdateLink {
                target: LinkTarget::Backup,
                label: by_hand.into(),
            };
            assert_eq!(face.link, Some(expected));

            // Without its name there is no file to show.
            info.backup = None;
            let link = UpdateFace::new(&info, strings).link;
            assert_eq!(link.map(|link| link.target), Some(LinkTarget::ReleasePage));
        }
    }

    #[test]
    fn restoring_changes_only_the_line_and_the_button() {
        for (strings, line) in [
            (Strings::english(), "Restoring the old version…"),
            (Strings::turkish(), "Eski sürüm geri konuyor…"),
        ] {
            let broken = UpdateFace::new(&info(Status::Failed(Problem::Broken)), strings);
            let restoring = UpdateFace::new(&info(Status::Restoring), strings);
            let expected = UpdateFace {
                line: line.into(),
                enabled: false,
                ..broken
            };
            assert_eq!(restoring, expected);
        }
    }

    #[test]
    fn a_newer_version_in_place_only_has_to_be_started() {
        for (strings, title, line, label) in [
            (
                Strings::english(),
                "A newer version is installed",
                "Quit EarRust and start it again",
                "Check now",
            ),
            (
                Strings::turkish(),
                "Yeni sürüm zaten kurulu",
                "EarRust'tan çıkıp yeniden açın",
                "Şimdi denetle",
            ),
        ] {
            let face = UpdateFace::new(&info(Status::Failed(Problem::Superseded)), strings);
            assert_eq!((face.title.as_ref(), face.line.as_ref()), (title, line));
            assert_eq!((face.action, face.label), (UpdateAction::Check, label));
            assert_eq!((face.primary, face.enabled), (false, true));
            assert_eq!(face.link, None);
        }
    }

    #[test]
    fn a_copy_that_cannot_update_itself_never_downloads() {
        for mut info in all() {
            info.can_install = false;
            let face = UpdateFace::new(&info, Strings::english());
            assert_ne!(face.action, UpdateAction::Download, "{info:?}");
            if info.status == Status::Available && info.version.is_some() {
                assert_eq!(face.action, UpdateAction::OpenPage);
            }
        }
    }

    #[test]
    fn a_release_without_a_version_is_not_offered() {
        for status in [Status::Available, Status::Ready] {
            let info = UpdateInfo {
                version: None,
                ..info(status)
            };
            let face = UpdateFace::new(&info, Strings::english());
            assert_eq!((face.action, face.enabled), (UpdateAction::Check, false));
            assert_eq!(pill_text(&info, Strings::english()), None);
        }
    }

    #[test]
    fn the_pill_appears_only_when_there_is_something_to_do() {
        for info in all() {
            let english = pill_text(&info, Strings::english());
            let turkish = pill_text(&info, Strings::turkish());
            let (english, turkish) = (english.as_deref(), turkish.as_deref());
            match (info.status, info.version.is_some()) {
                (Status::Available, true) => {
                    assert_eq!(english, Some("v0.2.0 available"));
                    assert_eq!(turkish, Some("v0.2.0 çıktı"));
                }
                (Status::Ready, true) => {
                    assert_eq!(english, Some("v0.2.0 ready"));
                    assert_eq!(turkish, Some("v0.2.0 hazır"));
                }
                _ => assert_eq!((english, turkish), (None, None)),
            }
        }
    }
}
