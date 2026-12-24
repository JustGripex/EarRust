//! A sandbox for one test, and what stands in for a running EarRust in it: a
//! copy of this test program that is told by its arguments to run [`role`] and
//! nothing else. For the test harness the other arguments are names of tests
//! that do not exist.

use std::io::Read;
use std::ops::{Deref, DerefMut};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use std::os::windows::process::CommandExt;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostQuitMessage,
    RegisterClassW, SetTimer, WINDOW_STYLE, WM_CLOSE, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW,
};

use super::*;

// The tests of the updater have it to themselves.
#[allow(clippy::duplicate_mod)]
#[path = "../../../updates/testing/program.rs"]
mod program;
pub use program::with_version as program_of;

const APP: &str = "role: app";
const UNINSTALLER: &str = "role: uninstaller";
/// Starts an app and ends.
const STARTER: &str = "role: starter";
/// Followed by the folder of the sandbox and the class of the window.
const SITE: &str = "site";

/// Files in the sandbox by which a test talks to its copies.
const STOP: &str = "stop";
const REFUSE: &str = "refuse";
const OUTCOME: &str = "outcome";
/// There are no folders for temporary files, or none that would do.
const NO_TEMP: &str = "no-temp";

const PATIENCE: Duration = Duration::from_secs(20);

/// A sandbox with its copies, all of it gone afterwards.
pub struct Site {
    /// `None` only at the very end.
    windows: Option<Windows>,
    root: PathBuf,
}

impl Deref for Site {
    type Target = Windows;

    fn deref(&self) -> &Windows {
        self.windows.as_ref().expect("until the end")
    }
}

impl DerefMut for Site {
    fn deref_mut(&mut self) -> &mut Windows {
        self.windows.as_mut().expect("until the end")
    }
}

impl Site {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "earrust kurulum ğ {name} {} {}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        // Without links and short names, so that paths can be compared.
        let temp = fs::canonicalize(std::env::temp_dir()).expect("temp folder");
        let temp = temp.to_str().expect("text").trim_start_matches(r"\\?\");
        let root = Path::new(temp).join(&name);
        fs::create_dir(&root).expect("a new folder");
        let class = format!("EarRust.Test.{name}");
        Self {
            windows: Some(open(&root, &class)),
            root,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Copies ignore it from now on when they are asked to quit.
    pub fn refuse_to_quit(&self) {
        fs::write(self.root.join(REFUSE), "").expect("writable");
    }

    /// Neither here nor in the copies that are started from now on.
    pub fn take_temp_away(&mut self) {
        fs::write(self.root.join(NO_TEMP), "").expect("writable");
        without_temp(self);
    }

    pub fn start_and_wait(&self, exe: &Path) {
        self.start(exe).expect("started");
        self.wait_for_copy();
    }

    /// Until one can be found.
    pub fn wait_for_copy(&self) -> Vec<Box<dyn Running>> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let copies = self.running().expect("known");
            if !copies.is_empty() {
                return copies;
            }
            assert!(Instant::now() < deadline, "no copy came up");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn role(&self, role: &str, exe: &Path) -> Command {
        let mut command = Command::new(exe);
        command
            .args(role_arguments(role, &self.root, &self.window_class))
            .current_dir(exe.parent().expect("folder"))
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// Lets another process start the installed program, and reads all that this
    /// one writes. Returns when nobody can write there any more.
    pub fn read_from_starter(&self) {
        let mut starter = self
            .role(STARTER, &self.source)
            .stdout(Stdio::piped())
            .spawn()
            .expect("started");
        let mut output = starter.stdout.take().expect("piped");
        let (sender, receiver) = std::sync::mpsc::channel();
        // Left behind if this takes too long. It ends with the copies.
        thread::spawn(move || sender.send(output.read_to_end(&mut Vec::new()).is_ok()));
        assert!(starter.wait().expect("waited").success());
        let is_read = receiver.recv_timeout(PATIENCE / 4);
        assert_eq!(is_read, Ok(true), "the started program keeps it open");
    }

    /// Lets the program at `exe` uninstall itself, and waits for its end.
    pub fn uninstall_itself(&self, exe: &Path) -> String {
        let status = self.role(UNINSTALLER, exe).status().expect("started");
        assert!(status.success());
        fs::read_to_string(self.root.join(OUTCOME)).expect("the outcome")
    }

    /// Another way to a folder; needs no special rights.
    pub fn junction(&self, name: &str, target: &Path) -> PathBuf {
        let link = self.root.join(name);
        let command = format!(
            r#"/d /c mklink /J "{}" "{}""#,
            link.display(),
            target.display()
        );
        let status = Command::new("cmd.exe")
            .raw_arg(command)
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdout(Stdio::null())
            .status()
            .expect("cmd");
        assert!(status.success());
        link
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        // Copies look for this file, and end by themselves in any case.
        let _ = fs::write(self.root.join(STOP), "");
        if let Ok(copies) = self.running() {
            for copy in copies {
                let _ = copy.wait(PATIENCE);
            }
        }
        // Closes the file with the registry.
        self.windows = None;
        for _ in 0..100 {
            if fs::remove_dir_all(&self.root).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        eprintln!("could not delete {}", self.root.display());
    }
}

/// The sandbox in `root`, where copies of this program stand in for EarRust.
fn open(root: &Path, class: &str) -> Windows {
    let class = HSTRING::from(class);
    let mut windows = Windows {
        arguments: role_arguments(APP, root, &class),
        window_class: class,
        uses_desktop: false,
        ..Windows::sandbox(root).expect("a sandbox")
    };
    if root.join(NO_TEMP).exists() {
        without_temp(&mut windows);
    }
    windows
}

fn without_temp(windows: &mut Windows) {
    let folders = &mut windows.folders;
    for temp in [&mut folders.temp, &mut folders.local_temp] {
        *temp = temp.with_file_name("missing");
    }
}

fn role_arguments(role: &str, root: &Path, class: &HSTRING) -> Vec<OsString> {
    let test = "setup::windows::tests::helper::role";
    let mut arguments = ["--exact", test, "--test-threads=1", "--", role, SITE]
        .map(OsString::from)
        .to_vec();
    arguments.extend([root.into(), class.to_os_string()]);
    arguments
}

/// Not a test of its own: what the copies of this program do.
#[test]
fn role() {
    let args: Vec<_> = std::env::args().collect();
    let is = |role: &str| args.iter().any(|arg| arg == role);
    let Some(at) = args.iter().position(|arg| arg == SITE) else {
        return;
    };
    let (root, class) = (Path::new(&args[at + 1]), &args[at + 2]);
    if is(APP) {
        be_running(root, class);
    } else if is(STARTER) {
        let windows = open(root, class);
        windows.start(&windows.folders().exe()).expect("started");
    } else if is(UNINSTALLER) {
        let options = UninstallOptions {
            delete_settings: false,
        };
        let outcome = uninstall(&open(root, class), options, &mut |_| {});
        fs::write(root.join(OUTCOME), format!("{outcome:?}")).expect("writable");
    }
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();

/// Has a window like the one of the tray icon, until it is closed.
fn be_running(root: &Path, class: &str) {
    ROOT.get_or_init(|| root.to_path_buf());
    START.get_or_init(Instant::now);
    let class = HSTRING::from(class);
    // SAFETY: the class and its name outlive the window, which belongs to this
    // thread.
    unsafe {
        let instance = GetModuleHandleW(None).expect("this program").into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: instance,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            &class,
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
        .expect("a window");
        SetTimer(Some(window), 1, 50, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let exists = |name| ROOT.get().is_some_and(|root| root.join(name).exists());
    let is_late = START.get().is_some_and(|it| it.elapsed().as_secs() > 60);
    match message {
        WM_CLOSE if exists(REFUSE) => return LRESULT(0),
        // SAFETY: only takes a number.
        WM_CLOSE => unsafe { PostQuitMessage(0) },
        // SAFETY: as above.
        WM_TIMER if is_late || exists(STOP) => unsafe { PostQuitMessage(0) },
        // SAFETY: passes on what Windows has passed to this.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
