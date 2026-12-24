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
    let all = Registration::default().values(None);
    all.into_iter().filter_map(read).collect()
}

/// All files with their contents, and everything in the registry.
#[derive(Debug, PartialEq)]
struct Everything {
    files: BTreeMap<PathBuf, Vec<u8>>,
    registered: Option<Vec<RawValue>>,
    startup: SavedStartup,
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
    let mut registered = site.save_registration().expect("readable");
    if let Some(values) = &mut registered {
        values.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Everything {
        files,
        registered,
        startup: site.save_startup().expect("readable"),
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
    assert_eq!(registered(&site), expected.values(Some(site.root())));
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
    assert_eq!(updated.startup, SavedStartup::default());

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
            let portable = &site.root().join(r"Portable\earrust.exe");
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

/// Whatever somebody has made of the values, they get back.
#[test]
fn a_garbled_registry_is_put_back_byte_by_byte() {
    let site = Site::new("garbled");
    older(&site);
    let text = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let values = [
        ("InstallLocation", 2, text("%TEMP%\\EarRust\0")),
        // Without an end, of another type, of none, and with nothing in it.
        ("DisplayVersion", 1, text("0.0.1")),
        ("EstimatedSize", 11, vec![1, 2, 3, 4, 5, 6, 7, 8]),
        ("NoModify", 0, Vec::new()),
        ("Comments", 7, text("a\0b\0\0")),
        ("", 1, text("x\0")),
        ("Long", 3, vec![7; 5000]),
    ];
    let mut values: Vec<_> = values
        .into_iter()
        .map(|(name, kind, bytes)| RawValue {
            name: name.into(),
            kind,
            bytes,
        })
        .collect();
    site.restore_registration(Some(&values)).expect("writable");
    values.sort_by(|a, b| a.name.cmp(&b.name));
    let read = site.registration().expect("readable").expect("there");
    assert_eq!(read.location, Path::new(""), "not filled in");
    let approval = RawValue {
        name: "EarRust".into(),
        kind: 4,
        bytes: vec![2, 0, 0, 0],
    };
    let mut startup = SavedStartup {
        command: Some(RawValue {
            kind: 1,
            bytes: text("\"C:\\Portable\\earrust.exe\""),
            ..approval.clone()
        }),
        approval: Some(approval),
    };
    site.restore_startup(&startup).expect("writable");
    let before = everything(&site);
    assert_eq!(before.registered.as_ref(), Some(&values));
    assert_eq!(before.startup, startup);

    let failure = set_up(&Late::new(&site), ON).expect_err("the fault");
    assert_eq!(failure.step, Step::Startup);
    assert!(failure.is_undone());
    let after = everything(&site);
    assert_eq!(after.registered, before.registered);
    assert_eq!(after.startup, before.startup);
    assert!(after == before);

    // One with variables is not ours, so it is not even touched.
    if let Some(command) = &mut startup.command {
        command.kind = 2;
        command.bytes = text("\"%TEMP%\\earrust.exe\"\0");
    }
    site.restore_startup(&startup).expect("writable");
    set_up(&*site, ON).expect("installed");
    assert_eq!(site.save_startup().expect("readable"), startup);
}

#[test]
fn the_setup_file_was_replaced_meanwhile() {
    let mut site = Site::new("replaced");
    older(&site);
    let other = site.root().join("setup.exe");
    fs::write(&other, program_of("0.0.2")).expect("writable");
    site.source = other;
    let before = everything(&site);
    let failure = set_up(&*site, ON).expect_err("another one");
    assert_eq!(failure.step, Step::Replace);
    assert!(failure.is_undone());
    assert!(everything(&site) == before);
}

#[test]
fn a_program_that_cannot_be_read_is_not_taken_for_damaged() {
    use std::os::windows::fs::OpenOptionsExt;

    let site = Site::new("unreadable");
    older(&site);
    let exe = site.folders().exe();
    let before = everything(&site);
    let open = fs::OpenOptions::new().read(true).share_mode(0).open(&exe);
    let open = open.expect("alone");
    assert!(site.program(&exe).is_err());
    let failure = set_up(&*site, OFF).expect_err("in use");
    assert_eq!(failure.step, Step::Prepare);
    assert!(!take_away(&site, true).is_gone());
    drop(open);
    assert!(everything(&site) == before);
}

/// The folder for programs was moved after the installation.
#[test]
fn a_listed_copy_elsewhere_is_updated_there() {
    let mut site = Site::new("moved");
    older(&site);
    let old = site.folders().exe();
    site.folders.programs = site.root().join("New programs");
    let installed = set_up(&*site, ON).expect("installed");
    assert_eq!(installed.exe, old);
    assert_eq!(embedded_version(&old), Some(site.own_version()));
    assert!(!site.folders().programs.exists());
    assert_eq!(site.shortcut_target().expect("readable"), Some(old.clone()));
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    assert!(!old.parent().expect("folder").exists());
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
    assert_eq!(registered(&site), expected.values(Some(site.root())));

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
fn without_the_program_the_rest_is_uninstalled() {
    let site = Site::new("only-rest");
    set_up(&*site, ON).expect("installed");
    fs::remove_file(site.folders().exe()).expect("there");
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    assert_eq!(site.save_registration().expect("readable"), None);
    let startup = site.save_startup().expect("readable");
    assert_eq!(startup, SavedStartup::default());
    assert!(!site.folders().shortcut().exists());
    assert_eq!(names_in(&site.folders().programs), [""; 0]);
}

#[test]
fn a_program_that_cannot_be_moved_keeps_everything() {
    use std::os::windows::fs::OpenOptionsExt;

    let site = Site::new("not-movable");
    set_up(&*site, ON).expect("installed");
    settings(&site, &["settings.ini"]);
    let before = everything(&site);
    // It can be read but not be moved, as with a virus scanner.
    let exe = site.folders().exe();
    let open = fs::OpenOptions::new().read(true).share_mode(1).open(&exe);
    let open = open.expect("there");
    let outcome = take_away(&site, true);
    assert!(!outcome.is_gone(), "{outcome:?}");
    drop(open);
    assert!(everything(&site) == before);
    assert_eq!(take_away(&site, true), UninstallOutcome::Done);
}

#[test]
fn a_folder_of_the_user_is_not_ours() {
    let site = Site::new("desktop");
    set_up(&*site, OFF).expect("installed");
    let desktop = site.root().join("Desktop");
    fs::create_dir(&desktop).expect("writable");
    let own = desktop.join("earrust.exe");
    fs::copy(&site.source, &own).expect("writable");
    let registration = Registration {
        location: desktop.clone(),
        ..Registration::default()
    };
    site.register(&registration).expect("writable");
    let left = vec![Left::ForeignFolder(desktop)];
    assert_eq!(take_away(&site, false), UninstallOutcome::Incomplete(left));
    assert!(own.exists());
    assert!(!site.folders().exe().exists(), "that one was ours");
    assert_eq!(site.registration().expect("readable"), None);
}

#[test]
fn a_sandbox_that_names_another_one_does_nothing_there() {
    let other = Site::new("other");
    set_up(&*other, ON).expect("installed");
    let exe = other.folders().exe();
    let site = Site::new("copied");
    let saved = other.save_registration().expect("readable");
    site.restore_registration(saved.as_deref())
        .expect("writable");
    let (before, before_there) = (everything(&site), everything(&other));

    let outcome = take_away(&site, true);
    assert!(!outcome.is_gone(), "{outcome:?}");
    let failure = set_up(&*site, ON).expect_err("not in the sandbox");
    assert!(failure.is_undone());
    assert!(site.start(&exe).is_err());
    assert!(site.create_shortcut(&exe).is_err());
    assert!(site.delete_file(&exe).is_err());
    let folder = exe.parent().expect("folder");
    assert!(site.remove_empty_folder(folder).is_err());
    let aside = site.folders().temp.join("aside.exe");
    assert!(site.remove_program(&exe, &aside).is_err());
    let own = site.folders().exe();
    let there = other.folders().temp.join("aside.exe");
    assert!(site.remove_program(&own, &there).is_err());
    assert!(everything(&site) == before);
    assert!(everything(&other) == before_there);
}

#[test]
fn a_sandbox_with_a_way_out_is_refused() {
    let other = Site::new("way-out-target");
    let site = Site::new("way-out");
    for name in ["Programs", "StartMenu", "AppData", "Temp"] {
        let folder = site.root().join(format!("with {name}"));
        fs::create_dir(&folder).expect("writable");
        let link = Path::new(folder.file_name().expect("name")).join(name);
        site.junction(link.to_str().expect("text"), other.root());
        assert!(Windows::sandbox(&folder).is_err(), "{name}");
        assert_eq!(names_in(&folder), [name], "nothing was created");
    }
}

#[test]
fn a_copy_that_is_not_listed_can_be_uninstalled_if_it_is_whole() {
    let site = Site::new("not-listed");
    set_up(&*site, ON).expect("installed");
    site.unregister().expect("there");
    assert_eq!(take_away(&site, true), UninstallOutcome::Done);
    assert!(!site.folders().exe().parent().expect("folder").exists());
    assert_eq!(site.shortcut_target().expect("readable"), None);
    let startup = site.startup_entry().expect("readable");
    assert_eq!(startup, StartupEntry::default());

    // Whatever this is, no setup has written it.
    let exe = site.folders().exe();
    fs::create_dir_all(exe.parent().expect("folder")).expect("folder");
    fs::write(&exe, "of the user").expect("writable");
    let before = everything(&site);
    assert_eq!(take_away(&site, true), UninstallOutcome::NotInstalled);
    assert!(everything(&site) == before);
}

/// The user has moved the folder of the program and left a way to it.
#[test]
fn a_moved_folder_is_named_and_not_touched() {
    let site = Site::new("moved");
    set_up(&*site, ON).expect("installed");
    let exe = site.folders().exe();
    let folder = exe.parent().expect("folder");
    let moved = site.root().join("Moved");
    fs::rename(folder, &moved).expect("movable");
    let link = folder.strip_prefix(site.root()).expect("in the sandbox");
    site.junction(link.to_str().expect("text"), &moved);
    let before = everything(&site);
    let failure = set_up(&*site, ON).expect_err("a link");
    assert_eq!(failure.reason, Reason::Linked);
    let left = vec![Left::Program(Reason::Linked)];
    assert_eq!(
        take_away(&site, true),
        UninstallOutcome::Incomplete(left.clone())
    );
    assert!(everything(&site) == before);

    // As the sentence for it says.
    fs::remove_dir(folder).expect("the link");
    fs::rename(&moved, folder).expect("movable");
    set_up(&*site, ON).expect("installed");
    assert_eq!(take_away(&site, true), UninstallOutcome::Done);
}

/// Everything about the program is written with the way through a link.
#[test]
fn a_link_further_up_hides_nothing() {
    let site = Site::new("further-up");
    set_up(&*site, OFF).expect("installed");
    let link = site.junction("Link", &site.folders().programs);
    let exe = site.folders().exe();
    let name = exe.file_name().expect("name");
    let through = link.join("EarRust").join(name);
    let entry = StartupEntry::starting(&through);
    site.set_startup_entry(&entry).expect("writable");
    site.create_shortcut(&through).expect("writable");
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    let startup = site.startup_entry().expect("readable");
    assert_eq!(startup, StartupEntry::default());
    assert_eq!(site.shortcut_target().expect("readable"), None);
}

/// In a sandbox, opening the shortcut must not start the real program.
#[test]
fn the_shortcut_starts_what_the_setup_would() {
    let site = Site::new("shortcut");
    set_up(&*site, OFF).expect("installed");
    let shortcut = fs::read(site.folders().shortcut()).expect("readable");
    let contains = |text: &str| {
        let wide: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        shortcut.windows(wide.len()).any(|part| part == wide)
    };
    assert!(contains(&processes::command_line(&site.arguments)));
    let sandbox = Windows::sandbox(site.root()).expect("the same");
    let settings = sandbox.folders.settings_file();
    let arguments = processes::command_line(&sandbox.arguments);
    assert_eq!(
        arguments,
        format!("\"--demo\" \"--config\" {}", quoted(&settings))
    );
}

/// An update was undone while the new version ran, and it still does.
#[test]
fn a_version_that_was_taken_back_and_still_runs_is_closed() {
    let site = Site::new("taken-back");
    older(&site);
    let exe = site.folders().exe();
    let mut new = exe.clone().into_os_string();
    new.push(".update-new");
    let new = PathBuf::from(new);
    fs::copy(&site.source, &new).expect("writable");
    site.start_and_wait(&new);
    let installed = set_up(&*site, OFF).expect("installed");
    assert!(installed.was_running);
    assert!(site.running().expect("known").is_empty());
    assert!(!new.exists());
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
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
    assert!(site.folders().shortcut().exists());
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    assert!(!inspect(&*site).is_running);
    assert!(!site.folders().shortcut().exists());
    assert_eq!(names_in(&real), [""; 0]);
}

#[test]
fn an_old_version_that_still_runs_quits_too() {
    let site = Site::new("old-runs");
    // Behind a link, where it is harder to recognize.
    let real = site.root().join("elsewhere");
    fs::create_dir(&real).expect("writable");
    site.junction("Programs", &real);
    set_up(&*site, OFF).expect("installed");
    let exe = site.folders().exe();
    let old = exe.with_extension("exe.update-old");
    fs::copy(&exe, &old).expect("writable");
    site.start_and_wait(&old);
    let copies = site.running().expect("known");
    assert_eq!(copies[0].exe(), Some(&*old));

    let failure = set_up(&Late::new(&site), ON).expect_err("the fault");
    assert!(failure.is_undone());
    let started = site.wait_for_copy();
    assert_eq!(started[0].exe(), Some(&*exe), "the current version");

    drop((copies, started));
    assert_eq!(take_away(&site, false), UninstallOutcome::Done);
    assert!(!inspect(&*site).is_running);
}

/// A script that reads what a setup writes must not wait for the program.
#[test]
fn a_started_program_does_not_keep_the_output_open() {
    let site = Site::new("handles");
    set_up(&*site, OFF).expect("installed");
    site.read_from_starter();
    let copies = site.wait_for_copy();
    assert!(!copies[0].wait(Duration::ZERO).expect("known"), "it runs");
}

/// As if they were on another volume than the program.
#[test]
fn without_a_temporary_folder_it_moves_next_to_its_own() {
    let mut site = Site::new("beside");
    site.take_temp_away();
    set_up(&*site, ON).expect("installed");
    let exe = site.folders().exe();
    let outcome = site.uninstall_itself(&exe);
    assert_eq!(outcome, format!("{:?}", UninstallOutcome::Done));
    let programs = site.folders().programs.clone();
    let left = names_in(&programs);
    assert!(left.len() == 1 && is_aside(&left[0]), "{left:?}");
    set_up(&*site, OFF).expect("installed");
    assert_eq!(names_in(&programs), ["EarRust"]);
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
