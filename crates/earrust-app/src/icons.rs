//! App icons and names. Reading them takes disk access and COM, so one worker
//! thread does it; the UI shows a letter until the answer is there.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use earrust_icons::{AppIcon, ProcessApp, lookup_process};
use gpui::{App, Global, RenderImage, SharedString};
use image::{Frame, RgbaImage};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// Beyond this many entries the cache starts over; far more than any mixer shows.
const CAPACITY: usize = 128;

/// Hosts that run on behalf of many different apps, so that their path alone
/// does not say whose sound it is.
const SHARED_HOSTS: [&str; 1] = ["msedgewebview2.exe"];

/// Who is asking, and for which kind of icon.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct IconKey {
    app: AppId,
    /// Edge length in physical pixels.
    size: u32,
    /// Packaged apps ship different logos for light surfaces.
    light: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum AppId {
    /// Lowercase path of the executable.
    Exe(String),
    /// A shared host, or a process whose executable is unknown.
    Process(u32),
}

impl AppId {
    fn new(exe_path: Option<&Path>, pids: &[u32]) -> Option<Self> {
        let pid = pids.first().copied();
        let Some(path) = exe_path else {
            return pid.map(Self::Process);
        };
        let is_shared = path.file_name().is_some_and(|name| {
            SHARED_HOSTS
                .iter()
                .any(|host| name.eq_ignore_ascii_case(host))
        });
        match pid {
            Some(pid) if is_shared => Some(Self::Process(pid)),
            _ => Some(Self::Exe(path.to_string_lossy().to_lowercase())),
        }
    }
}

struct Request {
    key: IconKey,
    pid: u32,
    exe_path: Option<PathBuf>,
}

/// What became known about an app.
#[derive(Clone, Default)]
pub struct Identity {
    /// Set when it is better than the name the audio engine reports.
    pub name: Option<SharedString>,
    pub icon: Option<Arc<RenderImage>>,
}

enum Entry {
    Loading,
    Ready(Identity),
}

/// The icon cache, stored as a gpui global.
pub struct Icons {
    requests: Sender<Request>,
    entries: RefCell<HashMap<IconKey, Entry>>,
    light: Cell<bool>,
}

impl Global for Icons {}

impl Icons {
    /// Starts the worker and installs the cache.
    pub fn install(cx: &mut App) -> std::io::Result<()> {
        let (requests, inbox) = channel();
        let (results, outbox) = async_channel::unbounded();
        thread::Builder::new()
            .name("earrust-icons".into())
            .spawn(move || work(&inbox, &results))?;
        cx.set_global(Self {
            requests,
            entries: RefCell::default(),
            light: Cell::new(false),
        });
        cx.spawn(async move |cx| {
            while let Ok((key, identity)) = outbox.recv().await {
                cx.update(|cx| Self::store(key, identity, cx));
            }
        })
        .detach();
        Ok(())
    }

    /// Tells which background icons are shown on. Icons for the other kind
    /// are replaced one by one as their successors arrive.
    pub fn set_light(light: bool, cx: &App) {
        cx.global::<Self>().light.set(light);
    }

    /// What is known about an app right now; asks the worker the first time.
    pub fn identity(exe_path: Option<&Path>, pids: &[u32], size: u32, cx: &App) -> Identity {
        let Some(app) = AppId::new(exe_path, pids) else {
            return Identity::default();
        };
        let this = cx.global::<Self>();
        let mut entries = this.entries.borrow_mut();
        let key = IconKey {
            app,
            size,
            light: this.light.get(),
        };
        match entries.get(&key) {
            Some(Entry::Ready(identity)) => return identity.clone(),
            Some(Entry::Loading) => {}
            None => {
                let request = Request {
                    key: key.clone(),
                    pid: pids.first().copied().unwrap_or(0),
                    exe_path: exe_path.map(Path::to_path_buf),
                };
                // Fails only if the worker died; letters are fine then.
                if this.requests.send(request).is_ok() {
                    entries.insert(key.clone(), Entry::Loading);
                }
            }
        }
        // Meanwhile the icon for the other background beats a letter.
        let other = IconKey {
            light: !key.light,
            ..key
        };
        match entries.get(&other) {
            Some(Entry::Ready(identity)) => identity.clone(),
            _ => Identity::default(),
        }
    }

    fn store(key: IconKey, identity: Identity, cx: &mut App) {
        let this = cx.global::<Self>();
        let mut entries = this.entries.borrow_mut();
        let mut dropped = Vec::new();
        if entries.len() > CAPACITY {
            dropped.extend(entries.drain().map(|(_, entry)| entry));
        }
        let other = IconKey {
            light: !key.light,
            ..key.clone()
        };
        // If the theme changed again meanwhile, `other` is the current one.
        if key.light == this.light.get() {
            dropped.extend(entries.remove(&other));
        }
        entries.insert(key, Entry::Ready(identity));
        drop(entries);
        for entry in dropped {
            if let Entry::Ready(Identity {
                icon: Some(icon), ..
            }) = entry
            {
                cx.drop_image(icon, None);
            }
        }
        cx.refresh_windows();
    }
}

fn work(inbox: &Receiver<Request>, results: &async_channel::Sender<(IconKey, Identity)>) {
    // Initialized once here; otherwise every lookup would do it again.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    while let Ok(request) = inbox.recv() {
        let Request { key, pid, exe_path } = request;
        let app = lookup_process(pid, exe_path.as_deref(), key.size, key.light);
        if results.try_send((key, identify(app))).is_err() {
            break;
        }
    }
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

fn identify(app: ProcessApp) -> Identity {
    Identity {
        // For ordinary programs the engine's name is just as good, and it
        // knows about names that apps give their sessions.
        name: app
            .display_name
            .filter(|name| app.is_packaged && !name.trim().is_empty())
            .map(SharedString::from),
        icon: app.icon.and_then(to_render_image).map(Arc::new),
    }
}

fn to_render_image(icon: AppIcon) -> Option<RenderImage> {
    let AppIcon {
        width,
        height,
        mut rgba,
    } = icon;
    swap_red_and_blue(&mut rgba);
    // The container says RGBA, but gpui wants BGRA in it.
    let buffer = RgbaImage::from_raw(width, height, rgba)?;
    Some(RenderImage::new(vec![Frame::new(buffer)]))
}

fn swap_red_and_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

/// First letter shown when there is no icon.
pub fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(path: &str, pids: &[u32]) -> Option<AppId> {
        AppId::new(Some(Path::new(path)), pids)
    }

    #[test]
    fn instances_of_one_program_share_an_entry() {
        assert_eq!(
            id(r"C:\Apps\Discord.exe", &[4]),
            id(r"c:\apps\discord.EXE", &[9, 4])
        );
        assert_ne!(id(r"C:\Apps\a.exe", &[4]), id(r"C:\Apps\b.exe", &[4]));
    }

    #[test]
    fn shared_hosts_are_told_apart_by_process() {
        let host = r"C:\Program Files (x86)\Edge\MsEdgeWebView2.exe";
        assert_eq!(id(host, &[4]), Some(AppId::Process(4)));
        assert_ne!(id(host, &[4]), id(host, &[5]));
    }

    #[test]
    fn unknown_executables_fall_back_to_the_process() {
        assert_eq!(AppId::new(None, &[7, 8]), Some(AppId::Process(7)));
        assert_eq!(AppId::new(None, &[]), None);
    }

    #[test]
    fn size_and_background_are_part_of_the_key() {
        let key = |size, light| IconKey {
            app: AppId::Process(1),
            size,
            light,
        };
        assert_eq!(key(24, true), key(24, true));
        assert_ne!(key(24, true), key(24, false));
        assert_ne!(key(24, true), key(36, true));
    }

    #[test]
    fn pixels_are_handed_over_as_bgra() {
        let image = to_render_image(AppIcon {
            width: 1,
            height: 2,
            rgba: vec![1, 2, 3, 4, 10, 20, 30, 40],
        })
        .expect("sizes match");
        assert_eq!(image.as_bytes(0), Some(&[3, 2, 1, 4, 30, 20, 10, 40][..]));
        let broken = AppIcon {
            width: 5,
            height: 5,
            rgba: vec![0; 4],
        };
        assert!(to_render_image(broken).is_none());
    }

    #[test]
    fn initial_skips_punctuation_and_handles_non_ascii() {
        assert_eq!(initial("discord"), "D");
        assert_eq!(initial("(ışık)"), "I");
        assert_eq!(initial("..."), "?");
        assert_eq!(initial(""), "?");
    }
}
