//! The real thing, in folders of its own under the one for temporary files, with
//! a registry in a file and with copies of this test program as running copies
//! of EarRust.

mod failing;
mod helper;

use std::collections::BTreeMap;

use super::super::layout::quoted;
use super::super::outcome::{Left, Reason, UninstallOutcome};
use super::super::progress::{Progress, Step};
use super::super::{
    Failure, InstallOptions, Installed, Plan, UninstallOptions, find_installation, inspect,
    install, refresh, uninstall,
};
use super::sandbox::resolved;
use super::*;
use earrust_update::{Cancel, embedded_version};
use failing::Late;
use helper::{Site, program_of};

const ON: InstallOptions = InstallOptions { autostart: true };
const OFF: InstallOptions = InstallOptions { autostart: false };
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("EarRust");

fn set_up(system: &dyn System, options: InstallOptions) -> std::result::Result<Installed, Failure> {
    install(system, options, &mut |_| {}, &Cancel::default())
}

fn take_away(site: &Site, delete_settings: bool) -> UninstallOutcome {
    uninstall(&**site, UninstallOptions { delete_settings }, &mut |_| {})
}

/// Version 0.0.1, installed properly. It cannot be run.
fn older(site: &Site) {
    let exe = site.folders().exe();
    fs::create_dir_all(exe.parent().expect("folder")).expect("folder");
    fs::write(&exe, program_of("0.0.1")).expect("writable");
    site.create_shortcut(&exe).expect("shortcut");
    let registration = Registration {
        version: "0.0.1".into(),
        location: exe.parent().expect("folder").into(),
        date: "20260102".into(),
        size_kb: 1,
    };
    site.register(&registration).expect("registered");
}

fn settings(site: &Site, names: &[&str]) {
    let folder = &site.folders().settings;
    fs::create_dir_all(folder).expect("folder");
    for name in names {
        fs::write(folder.join(name), name).expect("writable");
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("folder");
    let mut names: Vec<_> = entries
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("text")
        })
        .collect();
    names.sort();
    names
}

/// The values that are in the registry, of all that there can be.
fn registered(site: &Site) -> Vec<(&'static str, Value)> {
    let read = |(name, expected)| {
        let wide = HSTRING::from(name);
        let wide = PCWSTR(wide.as_ptr());
        let registry = &site.registry;
        let value = match expected {
            Value::Text(_) => registry
                .text(UNINSTALL, wide)
                .expect("readable")
                .map(Value::Text),
            Value::Number(_) => registry
                .number(UNINSTALL, wide)
                .expect("readable")
                .map(Value::Number),
        };
        Some((name, value?))
    };
    let all = Registration::default().values();
    all.into_iter().filter_map(read).collect()
}

/// All files with their contents, and everything in the registry.
#[derive(Debug, PartialEq)]
struct Everything {
    files: BTreeMap<PathBuf, Vec<u8>>,
    registered: Vec<(&'static str, Value)>,
    startup: StartupEntry,
}

fn everything(site: &Site) -> Everything {
    let mut files = BTreeMap::new();
    let mut folders = vec![site.root().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).expect("folder") {
            let path = entry.expect("entry").path();
            let name = path
                .file_name()
                .expect("name")
                .to_string_lossy()
                .into_owned();
            if name.starts_with("registry.dat") {
                continue;
            }
            if path.is_dir() {
                files.insert(path.clone(), Vec::new());
                folders.push(path);
            } else {
                let bytes = fs::read(&path).expect("readable");
                files.insert(path, bytes);
            }
        }
    }
    Everything {
        files,
        registered: registered(site),
        startup: site.startup_entry().expect("readable"),
    }
}

#[test]
#[should_panic(expected = "tests must not touch the real computer")]
fn the_real_computer_is_out_of_reach() {
    let _ = Windows::real();
}

/// Only reads where the folders are.
#[test]
fn the_real_folders_make_sense() {
    let folders = real_folders().expect("known");
    let exe = folders.exe();
    assert!(exe.ends_with(r"Programs\EarRust\earrust.exe"), "{exe:?}");
    assert!(folders.shortcut().ends_with(r"Programs\EarRust.lnk"));
    let settings = SettingsFile::in_app_data().expect("known");
    assert!(folders.settings_files().any(|file| file == settings.path()));
    // A running program cannot be moved to another volume.
    let volume = |path: &Path| path.components().next().map(|it| it.as_os_str().to_owned());
    assert_eq!(volume(&folders.local_temp), volume(&exe));
}

#[test]
fn a_first_installation() {
    let site = Site::new("fresh");
    assert_eq!(inspect(&*site).plan, Plan::Fresh);
    let mut all = Vec::new();
    let mut report = |progress: Progress| all.push(progress);
    let installed = install(&*site, ON, &mut report, &Cancel::default()).expect("installed");
    assert!(all.is_sorted_by_key(|progress| progress.fraction));

    let exe = site.folders().exe();
    assert_eq!(installed.exe, exe);
    assert!(installed.starts_with_windows && !installed.was_running);
    let own = fs::read(&site.source).expect("readable");
    assert!(fs::read(&exe).expect("installed") == own);
    assert_eq!(names_in(exe.parent().expect("folder")), ["earrust.exe"]);
    assert_eq!(names_in(&site.folders().start_menu), ["EarRust.lnk"]);
    assert_eq!(names_in(&site.folders().temp), [""; 0]);
    assert!(!site.folders().settings.exists());

    let shortcut = site.shortcut_target().expect("readable");
    assert_eq!(shortcut, Some(exe.clone()));
    let expected = Registration {
        version: env!("CARGO_PKG_VERSION").into(),
        location: exe.parent().expect("folder").into(),
        date: site.today(),
        size_kb: (own.len() as u32).div_ceil(1024),
    };
    assert_eq!(
        site.registration().expect("readable"),
        Some(expected.clone())
    );
    assert_eq!(registered(&site), expected.values_in(Some(site.root())));
    let command = site.registry.text(UNINSTALL, w!("UninstallString"));
    let command = command.expect("readable").expect("there");
    let sandbox = quoted(site.root());
    assert_eq!(
        command,
        format!("{} --uninstall --sandbox {sandbox}", quoted(&exe))
    );
    let startup = site.registry.text(RUN, NAME).expect("readable");
    assert_eq!(startup, Some(quoted(&exe)));
    assert_eq!(inspect(&*site).plan, Plan::Reinstall);
}

#[test]
fn an_update_and_then_a_repair() {
    let site = Site::new("update");
    older(&site);
    settings(&site, &["settings.ini"]);
    let from = Version::new(0, 0, 1);
    assert_eq!(inspect(&*site).plan, Plan::Update { from });
    set_up(&*site, OFF).expect("updated");
    let exe = site.folders().exe();
    assert_eq!(embedded_version(&exe), Some(site.own_version()));
    let updated = everything(&site);
    assert_eq!(names_in(exe.parent().expect("folder")), ["earrust.exe"]);
    assert_eq!(updated.startup, StartupEntry::default());

    // Everything that can be broken without the program noticing.
    fs::write(&exe, "damaged").expect("writable");
    fs::remove_file(site.folders().shortcut()).expect("there");
    site.unregister().expect("there");
    assert_eq!(inspect(&*site).plan, Plan::Reinstall);
    set_up(&*site, OFF).expect("repaired");
    let mut repaired = everything(&site);
    // It has the time in it.
    let shortcut = site.folders().shortcut();
    assert!(repaired.files.contains_key(&shortcut));
    repaired
        .files
        .insert(shortcut.clone(), updated.files[&shortcut].clone());
    assert!(repaired == updated);
}

#[test]
fn a_newer_version_stays() {
    let site = Site::new("newer");
    older(&site);
    fs::write(site.folders().exe(), program_of("99.0.0")).expect("writable");
    let before = everything(&site);
    let failure = set_up(&*site, OFF).expect_err("refused");
    let newer = Version::new(99, 0, 0);
    assert_eq!(failure.reason, Reason::NewerInstalled(newer));
    assert!(everything(&site) == before);
}

#[test]
fn a_late_failure_leaves_no_trace() {
    for has_older in [true, false] {
        let site = Site::new("undo");
        if has_older {
            older(&site);
            let portable = Path::new(r"C:\Portable\earrust.exe");
            site.create_shortcut(portable).expect("shortcut");
            let entry = StartupEntry {
                approval: Some(vec![2, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]),
                ..StartupEntry::starting(portable)
            };
            site.set_startup_entry(&entry).expect("writable");
        }
        let before = everything(&site);
        let failure = set_up(&Late::new(&site), ON).expect_err("the fault");
        assert_eq!(failure.step, Step::Startup);
        assert!(failure.is_undone());
        assert!(everything(&site) == before, "older: {has_older}");
        assert_eq!(site.registration().expect("readable").is_some(), has_older);
    }
}

#[test]
fn a_place_that_cannot_be_used_is_an_error_without_a_trace() {
    let site = Site::new("no-place");
    // A file where the folder has to be.
    fs::write(&site.folders().programs, "in the way").expect("writable");
    let before = everything(&site);
    let failure = set_up(&*site, OFF).expect_err("no folder");
    // Whether something is installed cannot be told.
    assert_eq!(failure.step, Step::Prepare);
    assert!(failure.is_undone());
    assert!(everything(&site) == before);

    // A folder where the program has to be.
    fs::remove_file(&site.folders().programs).expect("there");
    fs::create_dir_all(site.folders().exe()).expect("writable");
    let before = everything(&site);
    let failure = set_up(&*site, OFF).expect_err("no file");
    assert!(failure.is_undone(), "{failure:?}");
    assert!(everything(&site) == before);
}

#[test]
fn one_setup_at_a_time() {
    let site = Site::new("lock");
    let other = Windows::sandbox(site.root()).expect("the same");
    let lock = other.lock().expect("no error").expect("the first");
    assert_eq!(set_up(&*site, OFF).expect_err("busy").reason, Reason::Busy);
    assert_eq!(take_away(&site, false), UninstallOutcome::Busy);
    drop(lock);
    set_up(&*site, OFF).expect("installed");
}

#[test]
fn after_an_update_windows_is_told() {
    let site = Site::new("refresh");
    let exe = site.folders().exe();
    older(&site);
    // As the updater leaves it: another program, and nobody was told.
    fs::copy(&site.source, &exe).expect("writable");
    let elsewhere = site.root().join("earrust.exe");
    fs::copy(&site.source, &elsewhere).expect("writable");
    let before = everything(&site);
    refresh(&*site, &elsewhere).expect("nothing to do");
    assert!(everything(&site) == before);

    refresh(&*site, &exe).expect("writable");
    let expected = Registration {
        version: env!("CARGO_PKG_VERSION").into(),
        location: exe.parent().expect("folder").into(),
        date: "20260102".into(),
        size_kb: kilobytes_of(&exe),
    };
    assert_eq!(registered(&site), expected.values_in(Some(site.root())));

    site.unregister().expect("there");
    refresh(&*site, &exe).expect("nothing to do");
    assert!(site.refresh_registration("1.0.0", 1).is_err());
    assert!(!site.registry.has_key(UNINSTALL).expect("readable"));
}

fn kilobytes_of(file: &Path) -> u32 {
    (fs::metadata(file).expect("there").len() as u32).div_ceil(1024)
}

#[test]
fn uninstalling_with_the_settings_leaves_nothing() {
    let site = Site::new("uninstall-all");
    let before = everything(&site);
    set_up(&*site, ON).expect("installed");
    settings(
        &site,
        &[
            "settings.ini",
            "settings.ini.tmp",
            "settings.ini.last-check",
            "settings.ini.last-check.tmp",
        ],
    );
    assert_eq!(take_away(&site, true), UninstallOutcome::Done);
    let mut after = everything(&site);
    // Their folders are those of the user and always there.
    for folder in [&site.folders().programs, &site.root().join("AppData")] {
        assert_eq!(after.files.remove(folder), Some(Vec::new()));
    }
    assert!(after == before);
    assert!(!site.registry.has_key(UNINSTALL).expect("readable"));
    assert_eq!(take_away(&site, true), UninstallOutcome::NotInstalled);
}

#[test]
fn uninstalling_leaves_what_belongs_to_the_user() {
    let site = Site::new("uninstall-some");
    set_up(&*site, OFF).expect("installed");
    settings(&site, &["settings.ini", "settings.ini.bak"]);
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    let folder = site.folders().settings.clone();
    assert_eq!(names_in(&folder), ["settings.ini", "settings.ini.bak"]);

    set_up(&*site, OFF).expect("installed");
    let program_folder = site.folders().programs.join("EarRust");
    let exe = program_folder.join("earrust.exe");
    fs::write(program_folder.join("notes.txt"), "mine").expect("writable");
    fs::write(program_folder.join("earrust.exe.update-old"), "ours").expect("writable");
    fs::write(program_folder.join("earrust.exe.old"), "mine").expect("writable");
    let left = vec![Left::FolderWithFiles(program_folder.clone())];
    assert_eq!(take_away(&site, true), UninstallOutcome::Incomplete(left));
    assert_eq!(names_in(&folder), ["settings.ini.bak"]);
    let expected = ["earrust.exe.old", "notes.txt"];
    assert_eq!(names_in(&program_folder), expected);
    assert!(!exe.exists());
    assert_eq!(site.registration().expect("readable"), None);
    assert_eq!(names_in(&site.folders().temp), [""; 0]);
}

#[test]
fn a_copy_that_is_not_listed_is_not_uninstalled() {
    let site = Site::new("not-listed");
    set_up(&*site, ON).expect("installed");
    site.unregister().expect("there");
    let before = everything(&site);
    assert_eq!(take_away(&site, true), UninstallOutcome::NotInstalled);
    assert!(everything(&site) == before);
}

#[test]
fn a_missing_drive_is_not_a_missing_program() {
    let site = Site::new("drive");
    let missing = ('D'..='Z')
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .find(|drive| fs::symlink_metadata(drive).is_err())
        .expect("a free letter");
    let registration = Registration {
        location: missing.join("EarRust"),
        ..Registration::default()
    };
    site.register(&registration).expect("writable");
    assert!(find_installation(&*site).is_err());
    let outcome = take_away(&site, true);
    assert!(!outcome.is_gone(), "{outcome:?}");
    assert!(site.registration().expect("readable").is_some());
    let missing = site.root().join("no").join("such").join("earrust.exe");
    assert_eq!(site.program(&missing).expect("known"), Program::Missing);
}

#[test]
fn starting_with_windows() {
    let site = Site::new("startup");
    let ours = site.folders().exe();
    let portable = Path::new(r"C:\Portable\earrust.exe");
    let off = StartupEntry {
        approval: Some(vec![3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]),
        ..StartupEntry::starting(portable)
    };
    let foreign = StartupEntry {
        command: Some(r#""C:\Other\player.exe" /tray"#.into()),
        approval: Some(vec![2, 0, 0, 0]),
    };
    for (before, options, after) in [
        (StartupEntry::default(), OFF, StartupEntry::default()),
        (
            StartupEntry::starting(portable),
            OFF,
            StartupEntry::starting(&ours),
        ),
        (off.clone(), OFF, off.clone()),
        (off, ON, StartupEntry::starting(&ours)),
        (foreign.clone(), ON, foreign.clone()),
    ] {
        site.set_startup_entry(&before).expect("writable");
        set_up(&*site, options).expect("installed");
        assert_eq!(site.startup_entry().expect("readable"), after);
        // Nor does the uninstallation touch what is not ours.
        assert_eq!(take_away(&site, false), UninstallOutcome::Done);
        let left = site.startup_entry().expect("readable");
        if after.is_for(&ours) {
            assert_eq!(left, StartupEntry::default());
        } else {
            assert_eq!(left, after);
        }
    }

    // Something that is not even a text cannot be from EarRust.
    site.registry.set_number(RUN, NAME, 7).expect("writable");
    set_up(&*site, ON).expect("installed");
    let number = site.registry.number(RUN, NAME).expect("readable");
    assert_eq!(number, Some(7));
    // And other values are nobody's business.
    let other = w!("Other");
    site.registry.set_text(RUN, other, "x").expect("writable");
    take_away(&site, false);
    let text = site.registry.text(RUN, other).expect("readable");
    assert_eq!(text.as_deref(), Some("x"));
}

#[test]
fn long_texts_are_read_completely() {
    let site = Site::new("long");
    let long = "ğ".repeat(5000);
    site.registry.set_text(RUN, NAME, &long).expect("writable");
    let read = site.registry.text(RUN, NAME).expect("readable");
    assert_eq!(read, Some(long));
}

#[test]
fn only_our_leftovers_are_swept() {
    let site = Site::new("sweep");
    let temp = site.folders().temp.clone();
    let foreign = [
        "EarRust-uninstall-1.exe.txt",
        "EarRust-uninstall-x.exe",
        "earrust.exe",
    ];
    for name in foreign.iter().chain(&["EarRust-uninstall-1.exe"]) {
        fs::write(temp.join(name), "").expect("writable");
    }
    // A folder with such a name is none of ours.
    fs::create_dir(temp.join("EarRust-uninstall-2.exe")).expect("writable");
    set_up(&*site, OFF).expect("installed");
    let mut expected = foreign.to_vec();
    expected.push("EarRust-uninstall-2.exe");
    expected.sort_unstable();
    assert_eq!(names_in(&temp), expected);
}

#[test]
fn folders_are_only_deleted_when_they_are_empty() {
    let site = Site::new("folders");
    let folder = site.root().join("folder");
    assert!(site.remove_empty_folder(&folder).expect("not there"));
    fs::create_dir(&folder).expect("writable");
    fs::write(folder.join("file"), "").expect("writable");
    assert!(!site.remove_empty_folder(&folder).expect("not empty"));
    let link = site.junction("link", &folder);
    assert!(!site.remove_empty_folder(&link).expect("a link"));
    assert!(link.join("file").exists());
    fs::remove_file(folder.join("file")).expect("there");
    assert!(site.remove_empty_folder(&folder).expect("empty"));
    assert!(!folder.exists());
}

#[test]
fn running_copies_quit_and_come_back_after_a_failure() {
    let site = Site::new("running");
    set_up(&*site, OFF).expect("installed");
    let exe = site.folders().exe();
    site.start_and_wait(&exe);
    assert!(inspect(&*site).is_running);

    let failure = set_up(&Late::new(&site), ON).expect_err("the fault");
    assert!(failure.is_undone());
    let copies = site.wait_for_copy();
    assert_eq!(copies[0].exe(), Some(&*exe));

    let installed = set_up(&*site, OFF).expect("installed");
    assert!(installed.was_running);
    assert!(!inspect(&*site).is_running);
    assert!(copies[0].wait(Duration::ZERO).expect("known"), "it ended");

    site.start_and_wait(&exe);
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    assert!(!inspect(&*site).is_running);
}

#[test]
fn a_copy_that_does_not_quit_goes_on() {
    let site = Site::new("refusing");
    set_up(&*site, OFF).expect("installed");
    site.refuse_to_quit();
    let exe = site.folders().exe();
    site.start_and_wait(&exe);
    let before = everything(&site);
    let failure = set_up(&*site, OFF).expect_err("still running");
    assert_eq!(failure.reason, Reason::StillRunning);
    assert!(failure.is_undone());
    assert!(everything(&site) == before);
    let copies = site.running().expect("known");
    assert_eq!(copies.len(), 1);
    assert!(!copies[0].wait(Duration::ZERO).expect("known"));
}

/// The sandbox must never find the EarRust that somebody uses meanwhile.
#[test]
fn a_copy_outside_of_the_sandbox_is_not_seen() {
    let site = Site::new("inside");
    let other = Site::new("outside");
    let exe = other.root().join("earrust.exe");
    fs::copy(&other.source, &exe).expect("writable");
    other.start_and_wait(&exe);
    // Even with a window of the same class.
    let class = other.window_class.clone();
    let found = processes::find(&class, &[]);
    assert_eq!(found.len(), 1);
    assert!(!found[0].is_in(site.root()));
    assert!(found[0].is_in(other.root()));
    let same_class = Windows {
        window_class: class,
        ..Windows::sandbox(site.root()).expect("the same")
    };
    assert!(same_class.running().expect("known").is_empty());
}

#[test]
fn a_copy_behind_a_link_is_the_installed_one() {
    let site = Site::new("link");
    // Some people keep `AppData` on another drive.
    let real = site.root().join("elsewhere");
    fs::create_dir(&real).expect("writable");
    site.junction("Programs", &real);
    set_up(&*site, OFF).expect("installed");
    let exe = site.folders().exe();
    site.start_and_wait(&exe);
    assert_ne!(resolved(&exe), exe);
    let copies = site.running().expect("known");
    assert_eq!(copies[0].exe(), Some(&*exe), "not where it really is");
    drop(copies);
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    assert!(!inspect(&*site).is_running);
    assert_eq!(names_in(&real), [""; 0]);
}

#[test]
fn an_installed_program_uninstalls_itself() {
    let site = Site::new("itself");
    set_up(&*site, ON).expect("installed");
    let exe = site.folders().exe();
    // It works in its own folder, as when Windows starts it.
    let outcome = site.uninstall_itself(&exe);
    assert_eq!(outcome, format!("{:?}", UninstallOutcome::Done));
    assert!(!exe.parent().expect("folder").exists());
    assert_eq!(site.registration().expect("readable"), None);
    let startup = site.startup_entry().expect("readable");
    assert_eq!(startup, StartupEntry::default());
    assert_eq!(site.shortcut_target().expect("readable"), None);

    // Windows does not let a program delete its own file. The next setup does.
    let left = names_in(&site.folders().temp);
    assert!(left.len() == 1 && is_aside(&left[0]), "{left:?}");
    set_up(&*site, OFF).expect("installed");
    assert_eq!(names_in(&site.folders().temp), [""; 0]);
}
