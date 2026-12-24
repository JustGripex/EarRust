// Modified for EarRust: see ../../README.md.
use std::{
    cell::Cell,
    sync::LazyLock,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use gpui::FrameRequestSource;
use gpui_util::ResultExt;
use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo},
    System::Performance::QueryPerformanceFrequency,
};

static QPC_TICKS_PER_SECOND: LazyLock<u64> = LazyLock::new(|| {
    let mut frequency = 0;
    // On systems that run Windows XP or later, the function will always succeed and
    // will thus never return zero.
    unsafe { QueryPerformanceFrequency(&mut frequency).unwrap() };
    frequency as u64
});

const VSYNC_INTERVAL_THRESHOLD: Duration = Duration::from_millis(1);
const DEFAULT_VSYNC_INTERVAL: Duration = Duration::from_micros(16_666); // ~60Hz

pub(crate) struct VSyncProvider {
    interval: Cell<Duration>,
    /// Reads the interval again, `None` if there is no sensible one.
    current_interval: fn() -> Option<Duration>,
    f: Box<dyn Fn() -> bool>,
    last_wait: Cell<Option<Instant>>,
}

impl VSyncProvider {
    pub(crate) fn new() -> Self {
        let interval = get_dwm_interval()
            .context("Failed to get DWM interval")
            .log_err()
            .unwrap_or(DEFAULT_VSYNC_INTERVAL);
        let f = Box::new(|| unsafe { DwmFlush().is_ok() });
        Self {
            interval: Cell::new(interval),
            current_interval,
            f,
            last_wait: Cell::new(None),
        }
    }

    pub(crate) fn wait_for_vsync(&self) -> FrameRequestSource {
        let vsync_start = Instant::now();
        let mut wait_succeeded = (self.f)();
        let mut elapsed = vsync_start.elapsed();
        // DwmFlush also returns at once if a vsync has passed since the last
        // call, as it has when the worker was parked. The next call does wait,
        // even if the vsync is less than the threshold away by then.
        if wait_succeeded && elapsed < VSYNC_INTERVAL_THRESHOLD {
            // The display may have changed its refresh rate.
            if let Some(interval) = (self.current_interval)() {
                self.interval.set(interval);
            }
            let missed_vsync = self.last_wait.get().is_none_or(|last| {
                vsync_start.saturating_duration_since(last) >= self.interval.get()
            });
            if missed_vsync {
                wait_succeeded = (self.f)();
                elapsed = VSYNC_INTERVAL_THRESHOLD;
            }
        }
        // DwmFlush and DCompositionWaitForCompositorClock returns very early
        // instead of waiting until vblank when the monitor goes to sleep or is
        // unplugged (nothing to present due to desktop occlusion). We use 1ms as
        // a threshold for the duration of the wait functions and fallback to
        // Sleep() if it returns before that. This could happen during normal
        // operation for the first call after the vsync thread becomes non-idle,
        // but it shouldn't happen often.
        let source = if !wait_succeeded || elapsed < VSYNC_INTERVAL_THRESHOLD {
            log::trace!("VSyncProvider::wait_for_vsync() took less time than expected");
            std::thread::sleep(self.interval.get());
            FrameRequestSource::LocalSchedule
        } else {
            FrameRequestSource::NativeCallback
        };
        self.last_wait.set(Some(Instant::now()));
        source
    }
}

/// Like `get_dwm_interval`, for a thread that has an interval already: values
/// that make no sense are left out instead of replaced.
fn current_interval() -> Option<Duration> {
    let mut timing_info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing_info) }.ok()?;
    let interval = retrieve_duration(timing_info.qpcRefreshPeriod, *QPC_TICKS_PER_SECOND);
    (VSYNC_INTERVAL_THRESHOLD..=Duration::from_secs(1))
        .contains(&interval)
        .then_some(interval)
}

fn get_dwm_interval() -> Result<Duration> {
    let mut timing_info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing_info) }?;
    let interval = retrieve_duration(timing_info.qpcRefreshPeriod, *QPC_TICKS_PER_SECOND);
    // Check for interval values that are impossibly low. A 29 microsecond
    // interval was seen (from a qpcRefreshPeriod of 60).
    if interval < VSYNC_INTERVAL_THRESHOLD {
        Ok(retrieve_duration(
            timing_info.rateRefresh.uiDenominator as u64,
            timing_info.rateRefresh.uiNumerator as u64,
        ))
    } else {
        Ok(interval)
    }
}

#[inline]
fn retrieve_duration(counts: u64, ticks_per_second: u64) -> Duration {
    let ticks_per_microsecond = ticks_per_second / 1_000_000;
    Duration::from_micros(counts / ticks_per_microsecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_compositor_wait_reports_native_callback() {
        let provider = VSyncProvider {
            interval: Cell::new(Duration::ZERO),
            current_interval: || None,
            f: Box::new(|| {
                std::thread::sleep(VSYNC_INTERVAL_THRESHOLD * 2);
                true
            }),
            last_wait: Cell::new(None),
        };

        assert_eq!(
            provider.wait_for_vsync(),
            FrameRequestSource::NativeCallback
        );
    }

    #[test]
    fn failed_compositor_wait_reports_local_schedule_even_after_threshold() {
        let provider = VSyncProvider {
            interval: Cell::new(Duration::ZERO),
            current_interval: || None,
            f: Box::new(|| {
                std::thread::sleep(VSYNC_INTERVAL_THRESHOLD * 2);
                false
            }),
            last_wait: Cell::new(None),
        };

        assert_eq!(provider.wait_for_vsync(), FrameRequestSource::LocalSchedule);
    }

    #[test]
    fn an_early_return_only_counts_right_after_the_last_wait() {
        let calls = std::rc::Rc::new(Cell::new(0));
        let provider = VSyncProvider {
            interval: Cell::new(Duration::from_millis(100)),
            current_interval: || None,
            f: Box::new({
                let calls = calls.clone();
                move || {
                    calls.set(calls.get() + 1);
                    true
                }
            }),
            last_wait: Cell::new(None),
        };

        // The first wait finds that vsyncs have passed and tries again.
        assert_eq!(
            provider.wait_for_vsync(),
            FrameRequestSource::NativeCallback
        );
        assert_eq!(calls.get(), 2);
        // If it still does not wait, the monitor sleeps.
        assert_eq!(provider.wait_for_vsync(), FrameRequestSource::LocalSchedule);
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn a_faster_display_is_noticed_before_an_early_return_is_judged() {
        let provider = VSyncProvider {
            interval: Cell::new(Duration::from_secs(60)),
            current_interval: || Some(Duration::from_millis(2)),
            f: Box::new(|| true),
            last_wait: Cell::new(Instant::now().checked_sub(Duration::from_millis(10))),
        };

        // Not a sleeping monitor: vsyncs have passed at the new rate.
        assert_eq!(
            provider.wait_for_vsync(),
            FrameRequestSource::NativeCallback
        );
        assert_eq!(provider.interval.get(), Duration::from_millis(2));
    }
}
