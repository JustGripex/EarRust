//! Registry reads and change notifications.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{HANDLE, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
    RegCloseKey, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent};
use windows::core::HSTRING;

/// Reads a `REG_DWORD`; `None` when it is missing or has another type.
pub(crate) fn read_dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(value)
}

/// Reads a `REG_BINARY` of at most 64 bytes; `None` when it is missing, larger or has another type.
pub(crate) fn read_small_binary(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let mut buffer = [0u8; 64];
    let mut size = buffer.len() as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            &HSTRING::from(name),
            RRF_RT_REG_BINARY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then(|| buffer[..size as usize].to_vec())
}

/// Creates an unnamed, initially unsignaled event.
pub(crate) fn create_event(manual_reset: bool) -> windows::core::Result<OwnedHandle> {
    let handle = unsafe { CreateEventW(None, manual_reset, false, None)? };
    // The handle is valid and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

/// Borrows an owned handle as the `windows` crate type.
pub(crate) fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

/// An open key, closed on drop.
struct Key(HKEY);

impl Key {
    fn open_for_notify(root: HKEY, path: &str) -> Result<Key, WIN32_ERROR> {
        let mut key = HKEY::default();
        let status = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_NOTIFY, &mut key) };
        if status.is_ok() { Ok(Key(key)) } else { Err(status) }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // Closing a key we own cannot fail in a way we could handle.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Signals an event when the values of a key change.
///
/// While the key does not exist, its closest existing ancestor is watched
/// instead, so the creation of the key is noticed too. Notifications are
/// one-shot: call [`arm`](Self::arm) again after every signal, from a thread
/// that stays alive (Windows cancels the notification when it exits).
pub(crate) struct KeyWatch {
    root: HKEY,
    path: &'static str,
    event: OwnedHandle,
    key: Option<Key>,
}

impl KeyWatch {
    pub(crate) fn new(root: HKEY, path: &'static str) -> windows::core::Result<Self> {
        let mut watch = Self { root, path, event: create_event(true)?, key: None };
        watch.arm();
        Ok(watch)
    }

    pub(crate) fn event(&self) -> HANDLE {
        raw(&self.event)
    }

    /// Requests the next notification. Failures leave the watch silent; the
    /// window messages still cover the regular Settings changes.
    pub(crate) fn arm(&mut self) {
        // Closing a key signals its pending notification, so close first and reset after.
        self.key = None;
        let _ = unsafe { ResetEvent(self.event()) };

        let mut path = self.path;
        loop {
            if let Ok(key) = Key::open_for_notify(self.root, path) {
                let filter = if path.len() == self.path.len() {
                    REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET
                } else {
                    REG_NOTIFY_CHANGE_NAME
                };
                let status = unsafe { RegNotifyChangeKeyValue(key.0, false, filter, Some(self.event()), true) };
                if status.is_ok() {
                    self.key = Some(key);
                }
                return;
            }
            match path.rsplit_once('\\') {
                Some((parent, _)) => path = parent,
                None => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Registry::{
        KEY_ALL_ACCESS, REG_BINARY, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_VALUE_TYPE, RegCreateKeyExW,
        RegDeleteTreeW, RegLoadAppKeyW, RegSetValueExW,
    };
    use windows::Win32::System::Threading::WaitForSingleObject;

    /// A private registry hive stored in the build directory: the tests never
    /// write to the user's registry.
    struct Hive {
        root: Key,
        file: PathBuf,
    }

    impl Hive {
        fn new(name: &str) -> Hive {
            let exe = std::env::current_exe().unwrap();
            let file = exe.with_file_name(format!("{name}-{}.hiv", std::process::id()));
            let mut root = HKEY::default();
            let status =
                unsafe { RegLoadAppKeyW(&HSTRING::from(file.as_path()), &mut root, KEY_ALL_ACCESS.0, 0, None) };
            assert!(status.is_ok(), "{status:?}");
            Hive { root: Key(root), file }
        }

        fn set(&self, path: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) {
            let mut key = HKEY::default();
            unsafe {
                let status = RegCreateKeyExW(
                    self.root.0,
                    &HSTRING::from(path),
                    None,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_ALL_ACCESS,
                    None,
                    &mut key,
                    None,
                );
                assert!(status.is_ok(), "{status:?}");
                let key = Key(key);
                let status = RegSetValueExW(key.0, &HSTRING::from(name), None, kind, Some(data));
                assert!(status.is_ok(), "{status:?}");
            }
        }
    }

    impl Drop for Hive {
        fn drop(&mut self) {
            drop(std::mem::replace(&mut self.root, Key(HKEY::default())));
            for suffix in ["", ".LOG1", ".LOG2"] {
                let mut name = self.file.clone().into_os_string();
                name.push(suffix);
                let _ = std::fs::remove_file(name);
            }
        }
    }

    fn signaled(watch: &KeyWatch, timeout_ms: u32) -> bool {
        unsafe { WaitForSingleObject(watch.event(), timeout_ms) == WAIT_OBJECT_0 }
    }

    #[test]
    fn typed_reads() {
        let hive = Hive::new("typed-reads");
        hive.set("A\\B", "Number", REG_DWORD, &7u32.to_le_bytes());
        hive.set("A\\B", "Blob", REG_BINARY, &[1, 2, 3]);
        hive.set("A\\B", "Large", REG_BINARY, &[0; 65]);
        let root = hive.root.0;
        assert_eq!(read_dword(root, "A\\B", "Number"), Some(7));
        assert_eq!(read_dword(root, "A\\B", "Blob"), None);
        assert_eq!(read_dword(root, "A\\B", "Missing"), None);
        assert_eq!(read_dword(root, "A\\Missing", "Number"), None);
        assert_eq!(read_small_binary(root, "A\\B", "Blob"), Some(vec![1, 2, 3]));
        assert_eq!(read_small_binary(root, "A\\B", "Number"), None);
        assert_eq!(read_small_binary(root, "A\\B", "Large"), None);
    }

    #[test]
    fn watch_follows_a_key_through_create_write_and_delete() {
        let hive = Hive::new("key-watch");
        hive.set("A", "Seed", REG_DWORD, &0u32.to_le_bytes());

        // The key is missing, so its parent is watched.
        let mut watch = KeyWatch::new(hive.root.0, "A\\B").unwrap();
        assert!(!signaled(&watch, 50), "arming must not signal");
        hive.set("A\\B", "Value", REG_DWORD, &1u32.to_le_bytes());
        assert!(signaled(&watch, 2000), "creation");

        watch.arm();
        assert!(!signaled(&watch, 50), "re-arming must clear the signal");
        for value in 2u32..5 {
            hive.set("A\\B", "Value", REG_DWORD, &value.to_le_bytes());
            assert!(signaled(&watch, 2000), "write {value}");
            watch.arm();
            assert!(!signaled(&watch, 50));
        }

        assert!(unsafe { RegDeleteTreeW(hive.root.0, &HSTRING::from("A\\B")) }.is_ok());
        assert!(signaled(&watch, 2000), "deletion");
        watch.arm();
        assert!(!signaled(&watch, 50));
        hive.set("A\\B", "Value", REG_DWORD, &9u32.to_le_bytes());
        assert!(signaled(&watch, 2000), "second creation");
    }
}
