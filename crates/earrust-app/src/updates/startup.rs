//! What is left to do once the app has come up and is known to work.

use std::path::PathBuf;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use earrust_update::Predecessor;
use gpui::App;

use super::Ending;
use crate::preferences::PreferencesHandle;

/// How long the event loop has to run before the start counts as a success.
const PROBATION: Duration = Duration::from_secs(1);

/// Takes over from `predecessor`, if there is one, and removes what earlier
/// updates left next to `exe`. Neither happens before this version has proved
/// itself: until then the old one is what the user would go back to.
pub fn settle_in(
    predecessor: Option<Predecessor>,
    ending: Rc<Ending>,
    exe: Option<PathBuf>,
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
            });
        }
    })
    .detach();
}
