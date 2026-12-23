//! Starts and drops the watcher repeatedly and checks for leaks. This is the
//! only test in its process, so the counters are not disturbed.

#![cfg(windows)]

use std::time::{Duration, Instant};

use earrust_theme::{SystemTheme, ThemeWatcher};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessHandleCount};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
use windows::core::w;

fn thread_count() -> usize {
    unsafe {
        let process = GetCurrentProcessId();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).unwrap();
        let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut count = 0;
        let mut found = Thread32First(snapshot, &mut entry).is_ok();
        while found {
            count += usize::from(entry.th32OwnerProcessID == process);
            found = Thread32Next(snapshot, &mut entry).is_ok();
        }
        CloseHandle(snapshot).unwrap();
        count
    }
}

fn handle_count() -> u32 {
    let mut count = 0;
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
    count
}

/// Counts this process's hidden watcher windows.
fn window_count() -> usize {
    let mut count = 0;
    let mut previous: Option<HWND> = None;
    while let Ok(window) = unsafe { FindWindowExW(None, previous, w!("EarRust.ThemeWatcher"), None) } {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        count += usize::from(process == std::process::id());
        previous = Some(window);
    }
    count
}

#[test]
fn fifty_start_drop_cycles_leak_nothing() {
    // Warm up: the first cycles load DLLs and start COM's own threads.
    for _ in 0..5 {
        drop(ThemeWatcher::start(|_| {}).unwrap());
    }
    let (threads, handles) = (thread_count(), handle_count());

    let watcher = ThemeWatcher::start(|_| {}).unwrap();
    assert_eq!(window_count(), 1);
    assert_eq!(thread_count(), threads + 1);
    drop(watcher);

    let started = Instant::now();
    let mut slowest_drop = Duration::ZERO;
    for cycle in 0..50 {
        let watcher = ThemeWatcher::start(|_| {}).unwrap();
        // Let some cycles reach the first read, so that drops hit every phase.
        if cycle % 5 == 0 {
            std::thread::sleep(Duration::from_millis(130));
        }
        let drop_started = Instant::now();
        drop(watcher);
        slowest_drop = slowest_drop.max(drop_started.elapsed());
    }
    let elapsed = started.elapsed();
    let (threads_after, handles_after, windows_after) = (thread_count(), handle_count(), window_count());
    println!(
        "50 cycles in {elapsed:?}, slowest drop {slowest_drop:?}, threads {threads} -> {threads_after}, \
         handles {handles} -> {handles_after}, windows {windows_after}"
    );
    assert!(threads_after <= threads, "threads {threads} -> {threads_after}");
    assert!(handles_after <= handles + 5, "handles {handles} -> {handles_after}");
    assert_eq!(windows_after, 0);
    assert!(slowest_drop < Duration::from_secs(1), "{slowest_drop:?}");

    let started = Instant::now();
    for _ in 0..100 {
        SystemTheme::read();
    }
    println!("SystemTheme::read averages {:?}", started.elapsed() / 100);
}
