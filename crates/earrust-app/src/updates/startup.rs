//! What is left to do once the app has come up and is known to work.

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use earrust_update::Predecessor;
use gpui::App;

use super::Ending;
use crate::app;
use crate::cli::{Options, Task};
use crate::preferences::PreferencesHandle;
use crate::setup::{self, Windows};

/// How long the event loop has to run before the start counts as a success.
const PROBATION: Duration = Duration::from_secs(1);

/// Whether this run may bring the Windows list of installed programs up to date:
/// only the program itself, as the user starts it. A development run has nothing
/// to do with the real computer, not even with its registry.
pub fn may_refresh(options: &Options) -> bool {
    !options.is_development() && options.task == Task::App
}

/// Takes over from `predecessor`, if there is one, and removes what earlier
/// updates left next to `exe`. Neither happens before this version has proved
/// itself: until then the old one is what the user would go back to.
///
/// Then the version in the Windows list of installed programs follows, if
/// `refreshes`, see [`may_refresh`].
pub fn settle_in(
    predecessor: Option<Predecessor>,
    ending: Rc<Ending>,
    exe: Option<PathBuf>,
    refreshes: bool,
    cx: &App,
) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(PROBATION).await;
        if let Some(predecessor) = &predecessor
            && !predecessor.report_in()
        {
            eprintln!("earrust: could not report to the old version");
        }

        let (ended, has_ended) = async_channel::bounded(1);
        let clean_up = move || {
            if let Some(predecessor) = predecessor {
                predecessor.wait();
                // Only fails at shutdown.
                let _ = ended.try_send(());
            }
            if let Some(exe) = exe {
                earrust_update::clean_up(&exe);
                if refreshes && let Err(error) = refresh(&exe) {
                    eprintln!("earrust: the list of installed apps is out of date: {error}");
                }
            }
        };
        // Without the thread, what is left behind goes at the next start.
        let _ = thread::Builder::new()
            .name("clean-up".to_owned())
            .spawn(clean_up);

        if has_ended.recv().await.is_ok() {
            ending.predecessor_ended();
            // The user may have changed something in the old version meanwhile.
            cx.update(|cx| {
                let preferences = cx.global::<PreferencesHandle>().0.clone();
                preferences.update(cx, |preferences, cx| preferences.refresh(cx));
                // It still had the shortcut when this version asked for it.
                app::retry_shortcut(cx);
            });
        }
    })
    .detach();
}

/// Does nothing unless `exe` is the installed program. Never in a test: there is
/// no real computer for those.
fn refresh(exe: &Path) -> io::Result<()> {
    setup::refresh(&Windows::real()?, exe)
}

#[cfg(test)]
mod tests {
    use earrust_update::HANDOVER_FLAG;

    use super::*;

    #[test]
    fn only_the_real_program_refreshes_what_windows_lists() {
        let may = |args: &[&str]| may_refresh(&Options::parse(args).expect("valid"));
        for args in [
            &[][..],
            &["--show"],
            &["--settings", "--lang", "tr"],
            &[HANDOVER_FLAG, "7"],
        ] {
            assert!(may(args), "{args:?}");
        }
        for args in [
            &["--demo"][..],
            &["--demo-empty"],
            &["--read-only"],
            &["--config", "settings.ini"],
            &["--demo", HANDOVER_FLAG, "7"],
            // Even if there is nothing after it.
            &[HANDOVER_FLAG, "7", "--config"],
            &["--setup-page", "install:fresh"],
            &["--uninstall"],
            &["--install", "--sandbox", "folder"],
        ] {
            assert!(!may(args), "{args:?}");
        }
    }

    #[test]
    #[should_panic(expected = "tests must not touch the real computer")]
    fn no_test_gets_to_the_real_list() {
        let _ = refresh(Path::new("earrust.exe"));
    }
}
