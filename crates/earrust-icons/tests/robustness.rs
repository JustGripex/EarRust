//! Behavior that depends on the calling thread and on the running system.

#![cfg(windows)]

use std::path::PathBuf;

use earrust_icons::{icon_for_exe, icon_from_resource, lookup_process};
use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
};

/// An executable without icons, which takes the route through the shell.
fn plain_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").expect("SystemRoot is always set on Windows");
    PathBuf::from(root).join(r"system32\where.exe")
}

fn exercise_everything() {
    let exe = plain_exe();
    assert!(icon_for_exe(&exe, 32).is_some());
    assert!(icon_from_resource(r"%SystemRoot%\system32\mmres.dll,-3010", 32).is_some());
    let app = lookup_process(0, Some(&exe), 32, true);
    assert!(app.icon.is_some() && app.display_name.is_some() && !app.is_packaged);
}

#[test]
fn works_on_a_thread_without_com() {
    std::thread::spawn(|| {
        exercise_everything();
        // A leftover MTA reference on this thread would refuse an STA.
        assert_eq!(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }, S_OK);
        unsafe { CoUninitialize() };
    })
    .join()
    .expect("worker thread");
}

#[test]
fn works_on_an_sta_thread_and_leaves_it_alone() {
    std::thread::spawn(|| {
        assert_eq!(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }, S_OK);
        exercise_everything();
        assert_eq!(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }, RPC_E_CHANGED_MODE);
        assert_eq!(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }, S_FALSE);
        unsafe { CoUninitialize() };
        unsafe { CoUninitialize() };
    })
    .join()
    .expect("worker thread");
}

#[test]
fn works_on_an_mta_thread() {
    std::thread::spawn(|| {
        assert_eq!(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok(), Ok(()));
        exercise_everything();
        unsafe { CoUninitialize() };
    })
    .join()
    .expect("worker thread");
}

#[test]
fn works_on_many_threads_at_once() {
    let workers: Vec<_> = (0..16).map(|_| std::thread::spawn(exercise_everything)).collect();
    for worker in workers {
        worker.join().expect("worker thread");
    }
}

/// (kernel handles, GDI objects, USER objects) of this process.
fn resource_counts() -> (u32, u32, u32) {
    let mut handles = 0;
    unsafe {
        let process = GetCurrentProcess();
        GetProcessHandleCount(process, &mut handles).expect("handle count");
        (handles, GetGuiResources(process, GR_GDIOBJECTS), GetGuiResources(process, GR_USEROBJECTS))
    }
}

/// Looks up every process of the machine repeatedly. Slow, and other tests
/// running in parallel would disturb the counts, hence run it on its own:
/// `cargo test -p earrust-icons --test robustness -- --ignored --nocapture`
#[test]
#[ignore = "slow; depends on what is running"]
fn sweeping_all_processes_neither_panics_nor_leaks() {
    let sweep = || {
        let apps = (0..60_000).step_by(4).map(|pid| lookup_process(pid, None, 20, pid % 8 == 0));
        let (mut named, mut packaged) = (0, 0);
        for app in apps {
            named += usize::from(app.display_name.is_some());
            packaged += usize::from(app.is_packaged);
            // Whatever has a name also has some icon.
            assert_eq!(app.display_name.is_some(), app.icon.is_some(), "{app:?}");
        }
        for _ in 0..50 {
            exercise_everything();
        }
        (named, packaged)
    };
    for round in 0..4 {
        let (named, packaged) = sweep();
        println!("round {round}: {named} named, {packaged} packaged, resources {:?}", resource_counts());
    }
}
