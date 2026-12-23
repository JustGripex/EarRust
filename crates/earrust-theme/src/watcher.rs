//! The background thread that turns Windows notifications into callbacks.

use std::os::windows::io::OwnedHandle;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::{INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT};

use crate::debounce::{ChangeFilter, Debouncer, Timing};
use crate::error::{Error, Result};
use crate::model::SystemTheme;
use crate::read::{ACCENT_KEY, ACCESSIBILITY_KEY, PERSONALIZE_KEY};
use crate::registry::{KeyWatch, create_event, raw};
use crate::window::ListenerWindow;

/// How long `drop` waits for a callback that is still running.
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

/// Watches the appearance settings on a dedicated thread.
///
/// Bursts of notifications are debounced (about 120 ms after the last one, at
/// most 600 ms), and the callback runs only when the new [`SystemTheme`]
/// really differs from the previous one.
///
/// # Threading
///
/// The callback runs on the watcher thread, never on the caller's: hand the
/// value over to the UI thread and return quickly, because the thread also
/// answers window broadcasts. It must not panic.
///
/// Dropping the watcher stops and joins the thread; no callback starts
/// afterwards. If a callback is still running and blocked (for example
/// waiting for the very thread that drops the watcher), `drop` gives up after
/// two seconds and the thread ends by itself once that callback returns.
/// Dropping the watcher from inside its own callback is allowed and does not
/// wait.
#[must_use = "dropping the watcher stops it"]
#[derive(Debug)]
pub struct ThemeWatcher {
    stop: Arc<OwnedHandle>,
    /// Disconnects when the thread is finished.
    finished: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl ThemeWatcher {
    /// Starts watching; `on_change` receives every change from now on.
    ///
    /// Prefer [`start_from`](Self::start_from) when the UI was built from an
    /// earlier [`SystemTheme::read`].
    pub fn start(on_change: impl Fn(SystemTheme) + Send + 'static) -> Result<ThemeWatcher> {
        Self::start_from(SystemTheme::read(), on_change)
    }

    /// Starts watching relative to `baseline`, the theme the caller already
    /// uses. If the settings changed since it was read, `on_change` is called
    /// shortly after the start, so no change is lost in between.
    pub fn start_from(
        baseline: SystemTheme,
        on_change: impl Fn(SystemTheme) + Send + 'static,
    ) -> Result<ThemeWatcher> {
        spawn(Timing::DEFAULT, baseline, SystemTheme::read, on_change).map(|(watcher, _)| watcher)
    }
}

impl Drop for ThemeWatcher {
    fn drop(&mut self) {
        // Setting an event we own cannot fail.
        let _ = unsafe { SetEvent(raw(&self.stop)) };
        let Some(thread) = self.thread.take() else { return };
        if thread.thread().id() == std::thread::current().id() {
            // Dropped inside the callback: joining would wait for ourselves.
            return;
        }
        if self.finished.recv_timeout(STOP_TIMEOUT) != Err(RecvTimeoutError::Timeout) {
            // An error only means that the callback panicked, which was reported already.
            let _ = thread.join();
        }
    }
}

/// Starts the thread and waits until it listens. Also returns the window
/// handle value, so that tests can address the window directly.
fn spawn(
    timing: Timing,
    baseline: SystemTheme,
    read: impl Fn() -> SystemTheme + Send + 'static,
    on_change: impl Fn(SystemTheme) + Send + 'static,
) -> Result<(ThemeWatcher, isize)> {
    let stop = Arc::new(create_event(true)?);
    let (finished_guard, finished) = channel();
    let (ready_tx, ready_rx) = channel();
    let thread_stop = Arc::clone(&stop);
    let thread = std::thread::Builder::new().name("earrust-theme".into()).spawn(move || {
        // Declared first so that it is dropped last, even while unwinding.
        let _finished_guard: Sender<()> = finished_guard;
        // The callback is owned here so that its captures drop before the guard.
        let (read, on_change) = (read, on_change);
        match Listener::new(thread_stop) {
            Ok(listener) => {
                let _ = ready_tx.send(Ok(listener.window.id()));
                listener.run(timing, baseline, &read, &on_change);
            }
            Err(error) => {
                let _ = ready_tx.send(Err(error));
            }
        }
    })?;
    let watcher = ThemeWatcher { stop, finished, thread: Some(thread) };
    let window = ready_rx.recv().map_err(|_| Error::WatcherStopped)??;
    Ok((watcher, window))
}

/// Everything the watcher thread listens to.
///
/// The window messages are the primary source and cover all settings. The
/// registry notifications back them up for tools that write the values
/// without broadcasting, and for changes made while the window was busy.
struct Listener {
    stop: Arc<OwnedHandle>,
    window: ListenerWindow,
    keys: [KeyWatch; 3],
}

impl Listener {
    fn new(stop: Arc<OwnedHandle>) -> windows::core::Result<Self> {
        let watch = |path| KeyWatch::new(HKEY_CURRENT_USER, path);
        Ok(Self {
            stop,
            window: ListenerWindow::new()?,
            keys: [watch(PERSONALIZE_KEY)?, watch(ACCENT_KEY)?, watch(ACCESSIBILITY_KEY)?],
        })
    }

    fn run(
        mut self,
        timing: Timing,
        baseline: SystemTheme,
        read: &dyn Fn() -> SystemTheme,
        on_change: &dyn Fn(SystemTheme),
    ) {
        let mut filter = ChangeFilter::new(baseline);
        let mut debouncer = Debouncer::new(timing);
        // Check once at the start: the baseline may already be outdated.
        debouncer.signal(Instant::now());

        while self.wait(debouncer.deadline()) {
            if self.collect_signals() {
                debouncer.signal(Instant::now());
            }
            if debouncer.take_due(Instant::now())
                && let Some(theme) = filter.accept(read())
                && !self.stop_requested()
            {
                on_change(theme);
            }
        }
    }

    /// Sleeps until something happens or `deadline` passes; `false` means stop.
    fn wait(&self, deadline: Option<Instant>) -> bool {
        let timeout = match deadline {
            // Round up, or the loop would spin during the last millisecond.
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                u32::try_from(left.as_nanos().div_ceil(1_000_000)).unwrap_or(INFINITE - 1)
            }
            None => INFINITE,
        };
        let [a, b, c] = &self.keys;
        let handles: [HANDLE; 4] = [raw(&self.stop), a.event(), b.event(), c.event()];
        let result =
            unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        // The lowest signaled index wins, so a stop request is never missed.
        result != WAIT_OBJECT_0 && result != WAIT_FAILED
    }

    /// Consumes all pending notifications and returns whether there were any.
    fn collect_signals(&mut self) -> bool {
        let mut changed = self.window.drain();
        for key in &mut self.keys {
            if is_signaled(key.event()) {
                key.arm();
                changed = true;
            }
        }
        changed
    }

    fn stop_requested(&self) -> bool {
        is_signaled(raw(&self.stop))
    }
}

fn is_signaled(event: HANDLE) -> bool {
    unsafe { WaitForSingleObject(event, 0) == WAIT_OBJECT_0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ColorMode;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::sync_channel;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        IsWindow, PostMessageW, SendMessageW, WM_CLOSE, WM_DWMCOLORIZATIONCOLORCHANGED, WM_SETTINGCHANGE,
        WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    };
    use windows::core::w;

    const LONG: Duration = Duration::from_secs(5);
    /// Longer than the quiet period plus the follow-up read.
    const SETTLED: Duration = Duration::from_millis(1500);

    fn flipped(theme: SystemTheme) -> SystemTheme {
        let app_mode = if theme.app_mode.is_dark() { ColorMode::Light } else { ColorMode::Dark };
        SystemTheme { app_mode, ..theme }
    }

    /// A theme source under test control that counts its reads.
    #[derive(Clone)]
    struct FakeSystem {
        theme: Arc<Mutex<SystemTheme>>,
        reads: Arc<AtomicUsize>,
    }

    impl FakeSystem {
        fn new(theme: SystemTheme) -> Self {
            Self { theme: Arc::new(Mutex::new(theme)), reads: Arc::default() }
        }
        fn set(&self, theme: SystemTheme) {
            *self.theme.lock().unwrap() = theme;
        }
        fn reader(&self) -> impl Fn() -> SystemTheme + Send + 'static {
            let this = self.clone();
            move || {
                this.reads.fetch_add(1, Ordering::SeqCst);
                *this.theme.lock().unwrap()
            }
        }
        fn reads(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }
    }

    fn hwnd(window: isize) -> HWND {
        HWND(window as *mut _)
    }

    /// Sends the message to our own hidden window only.
    fn send(window: isize, message: u32) {
        let area = w!("ImmersiveColorSet");
        let lparam = if message == WM_SETTINGCHANGE { area.as_ptr() as isize } else { 0 };
        unsafe { SendMessageW(hwnd(window), message, Some(WPARAM(0)), Some(LPARAM(lparam))) };
    }

    #[test]
    fn a_burst_delivers_one_change_and_repeats_deliver_none() {
        let before = SystemTheme::read();
        let system = FakeSystem::new(before);
        let (tx, rx) = channel();
        let (watcher, window) =
            spawn(Timing::DEFAULT, before, system.reader(), move |theme| tx.send(theme).unwrap()).unwrap();
        assert!(rx.recv_timeout(SETTLED).is_err(), "nothing changed yet");
        assert_eq!(system.reads(), 2, "start check and its follow-up, then idle");

        let after = flipped(before);
        system.set(after);
        for _ in 0..10 {
            send(window, WM_SETTINGCHANGE);
            send(window, WM_THEMECHANGED);
        }
        assert_eq!(rx.recv_timeout(LONG), Ok(after));
        assert!(rx.recv_timeout(SETTLED).is_err(), "one callback per burst");
        assert_eq!(system.reads(), 4, "one read per burst and its follow-up");

        send(window, WM_SETTINGCHANGE);
        assert!(rx.recv_timeout(SETTLED).is_err(), "an unchanged theme is not delivered");
        drop(watcher);
        assert!(!unsafe { IsWindow(Some(hwnd(window))) }.as_bool(), "the window is destroyed");
    }

    #[test]
    fn every_message_kind_triggers_a_read() {
        let mut theme = SystemTheme::read();
        let system = FakeSystem::new(theme);
        let (tx, rx) = channel();
        let (_watcher, window) =
            spawn(Timing::DEFAULT, theme, system.reader(), move |theme| tx.send(theme).unwrap()).unwrap();
        for message in [WM_SETTINGCHANGE, WM_DWMCOLORIZATIONCOLORCHANGED, WM_THEMECHANGED, WM_SYSCOLORCHANGE] {
            // Go idle first, so that only this message can cause the read.
            assert!(rx.recv_timeout(SETTLED).is_err());
            theme = flipped(theme);
            system.set(theme);
            send(window, message);
            assert_eq!(rx.recv_timeout(LONG), Ok(theme), "message {message}");
        }
    }

    #[test]
    fn a_late_recompute_is_caught_by_the_follow_up_read() {
        let before = SystemTheme::read();
        let system = FakeSystem::new(before);
        let (tx, rx) = channel();
        let (_watcher, _window) =
            spawn(Timing::DEFAULT, before, system.reader(), move |theme| tx.send(theme).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(system.reads(), 1);
        system.set(flipped(before));
        assert_eq!(rx.recv_timeout(LONG), Ok(flipped(before)));
    }

    #[test]
    fn an_outdated_baseline_is_corrected_with_the_real_theme() {
        let real = SystemTheme::read();
        let (tx, rx) = channel();
        let _watcher = ThemeWatcher::start_from(flipped(real), move |theme| tx.send(theme).unwrap()).unwrap();
        assert_eq!(rx.recv_timeout(LONG), Ok(real));
    }

    #[test]
    fn a_close_request_does_not_kill_the_window() {
        let watcher_theme = SystemTheme::read();
        let system = FakeSystem::new(watcher_theme);
        let (_watcher, window) = spawn(Timing::DEFAULT, watcher_theme, system.reader(), |_| {}).unwrap();
        send(window, WM_CLOSE);
        unsafe { PostMessageW(Some(hwnd(window)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(unsafe { IsWindow(Some(hwnd(window))) }.as_bool());
    }

    #[test]
    fn dropping_inside_the_callback_does_not_deadlock() {
        let real = SystemTheme::read();
        let slot: Arc<Mutex<Option<ThemeWatcher>>> = Arc::default();
        let (tx, rx) = channel();
        let callback_slot = Arc::clone(&slot);
        let mut guard = slot.lock().unwrap();
        *guard = Some(
            ThemeWatcher::start_from(flipped(real), move |_| {
                drop(callback_slot.lock().unwrap().take());
                tx.send(()).unwrap();
            })
            .unwrap(),
        );
        drop(guard);
        assert_eq!(rx.recv_timeout(LONG), Ok(()));
        // The callback, and with it the sender, is released when the thread ends.
        assert_eq!(rx.recv_timeout(LONG), Err(RecvTimeoutError::Disconnected));
    }

    #[test]
    fn dropping_while_the_callback_waits_for_the_consumer_is_bounded() {
        let real = SystemTheme::read();
        let (entered_tx, entered_rx) = channel();
        // A rendezvous channel: `send` blocks until the consumer receives.
        let (tx, rx) = sync_channel(0);
        let watcher = ThemeWatcher::start_from(flipped(real), move |theme| {
            entered_tx.send(()).unwrap();
            let _ = tx.send(theme);
        })
        .unwrap();
        entered_rx.recv_timeout(LONG).unwrap();
        let started = Instant::now();
        drop(watcher);
        let elapsed = started.elapsed();
        assert!(elapsed >= STOP_TIMEOUT && elapsed < STOP_TIMEOUT + Duration::from_secs(1), "{elapsed:?}");
        // Once the callback is released, the detached thread ends by itself.
        drop(rx);
        assert_eq!(entered_rx.recv_timeout(LONG), Err(RecvTimeoutError::Disconnected));
    }
}
