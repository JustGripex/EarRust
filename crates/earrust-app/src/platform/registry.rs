//! A few values below one root: that of the current user, or that of a file
//! which stands in for it.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_UNSUPPORTED_TYPE, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY, REG_DWORD,
    REG_ROUTINE_FLAGS, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegDeleteKeyValueW, RegDeleteKeyW, RegGetValueW, RegLoadAppKeyW, RegOpenKeyExW,
    RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR};

/// Where everything is read and written. Keys are given by their path below it.
pub struct Registry {
    root: HKEY,
    /// Whether the root was opened here and has to be closed again.
    is_opened: bool,
}

// SAFETY: a key can be used and closed by any thread, and by several at once.
unsafe impl Send for Registry {}
// SAFETY: as above.
unsafe impl Sync for Registry {}

impl Registry {
    pub fn current_user() -> Self {
        Self {
            root: HKEY_CURRENT_USER,
            is_opened: false,
        }
    }

    /// The contents of a file, which is created if necessary. Nobody sees them
    /// in the registry; other processes can open the same file at the same time
    /// and see the changes at once.
    pub fn in_file(file: &Path) -> io::Result<Self> {
        let mut root = HKEY::default();
        // SAFETY: the path is a terminated string, and the result goes to a
        // variable that outlives the call.
        let status = unsafe {
            RegLoadAppKeyW(
                &HSTRING::from(file),
                &mut root,
                KEY_ALL_ACCESS.0,
                // Not `REG_PROCESS_APPKEY`, which keeps other processes away.
                0,
                None,
            )
        };
        check(status)?;
        Ok(Self {
            root,
            is_opened: true,
        })
    }

    /// `None` if there is no such value, and an empty text if it is not a text.
    pub fn text(&self, key: PCWSTR, name: PCWSTR) -> io::Result<Option<String>> {
        let bytes = match self.data(key, name, RRF_RT_REG_SZ) {
            Err(error) if is(&error, ERROR_UNSUPPORTED_TYPE) => return Ok(Some(String::new())),
            bytes => bytes?,
        };
        Ok(bytes.map(|bytes| {
            let (units, _) = bytes.as_chunks();
            let units: Vec<_> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            let length = units.iter().position(|unit| *unit == 0);
            String::from_utf16_lossy(&units[..length.unwrap_or(units.len())])
        }))
    }

    /// `None` if there is no such value, or if it is something else.
    pub fn number(&self, key: PCWSTR, name: PCWSTR) -> io::Result<Option<u32>> {
        let bytes = self.data_of(key, name, RRF_RT_REG_DWORD)?;
        let number = bytes.and_then(|bytes| bytes.first_chunk().copied());
        Ok(number.map(u32::from_le_bytes))
    }

    /// `None` if there is no such value, or if it is something else.
    pub fn bytes(&self, key: PCWSTR, name: PCWSTR) -> io::Result<Option<Vec<u8>>> {
        self.data_of(key, name, RRF_RT_REG_BINARY)
    }

    /// Creates the key if necessary, like the next two.
    pub fn set_text(&self, key: PCWSTR, name: PCWSTR, text: &str) -> io::Result<()> {
        let units = text.encode_utf16().chain([0]);
        let bytes: Vec<_> = units.flat_map(u16::to_le_bytes).collect();
        self.set(key, name, REG_SZ, &bytes)
    }

    pub fn set_number(&self, key: PCWSTR, name: PCWSTR, number: u32) -> io::Result<()> {
        self.set(key, name, REG_DWORD, &number.to_le_bytes())
    }

    pub fn set_bytes(&self, key: PCWSTR, name: PCWSTR, bytes: &[u8]) -> io::Result<()> {
        self.set(key, name, REG_BINARY, bytes)
    }

    /// A value that is not there is a success.
    pub fn delete_value(&self, key: PCWSTR, name: PCWSTR) -> io::Result<()> {
        // SAFETY: both are terminated strings, by the promise of `PCWSTR`.
        unless_missing(unsafe { RegDeleteKeyValueW(self.root, key, name) }).map(drop)
    }

    /// Deletes a key and its values, but never one that has other keys in it.
    /// One that is not there is a success.
    pub fn delete_key(&self, key: PCWSTR) -> io::Result<()> {
        // SAFETY: as above.
        unless_missing(unsafe { RegDeleteKeyW(self.root, key) }).map(drop)
    }

    pub fn has_key(&self, key: PCWSTR) -> io::Result<bool> {
        self.open(key, KEY_QUERY_VALUE.0).map(|key| key.is_some())
    }

    /// The key as a root of its own, for changes that must not create it.
    /// `None` if there is none.
    pub fn existing(&self, key: PCWSTR) -> io::Result<Option<Self>> {
        self.open(key, KEY_QUERY_VALUE.0 | KEY_SET_VALUE.0)
    }

    fn open(&self, key: PCWSTR, access: u32) -> io::Result<Option<Self>> {
        let mut root = HKEY::default();
        let access = windows::Win32::System::Registry::REG_SAM_FLAGS(access);
        // SAFETY: the key is a terminated string, and the result goes to a
        // variable that outlives the call.
        let status = unsafe { RegOpenKeyExW(self.root, key, None, access, &mut root) };
        Ok(unless_missing(status)?.then_some(Self {
            root,
            is_opened: true,
        }))
    }

    fn data_of(
        &self,
        key: PCWSTR,
        name: PCWSTR,
        kind: REG_ROUTINE_FLAGS,
    ) -> io::Result<Option<Vec<u8>>> {
        match self.data(key, name, kind) {
            Err(error) if is(&error, ERROR_UNSUPPORTED_TYPE) => Ok(None),
            bytes => bytes,
        }
    }

    fn data(
        &self,
        key: PCWSTR,
        name: PCWSTR,
        kind: REG_ROUTINE_FLAGS,
    ) -> io::Result<Option<Vec<u8>>> {
        let mut buffer = vec![0; 512];
        loop {
            let mut size = buffer.len() as u32;
            // SAFETY: the strings are terminated, and the buffer has as many
            // bytes as `size` says.
            let status = unsafe {
                RegGetValueW(
                    self.root,
                    key,
                    name,
                    kind,
                    None,
                    Some(buffer.as_mut_ptr().cast()),
                    Some(&mut size),
                )
            };
            if status == ERROR_MORE_DATA {
                // More again if somebody makes it longer meanwhile.
                buffer.resize((size as usize).max(buffer.len() * 2), 0);
                continue;
            }
            return Ok(unless_missing(status)?.then(|| {
                buffer.truncate(size as usize);
                buffer
            }));
        }
    }

    fn set(&self, key: PCWSTR, name: PCWSTR, kind: REG_VALUE_TYPE, bytes: &[u8]) -> io::Result<()> {
        // SAFETY: the strings are terminated, and the length is that of the
        // data.
        check(unsafe {
            RegSetKeyValueW(
                self.root,
                key,
                name,
                kind.0,
                Some(bytes.as_ptr().cast()),
                bytes.len() as u32,
            )
        })
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        if self.is_opened {
            // SAFETY: it was opened here, and nobody uses it any more.
            let _ = unsafe { RegCloseKey(self.root) };
        }
    }
}

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status.is_ok() {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status.0 as i32))
    }
}

/// `false` if the key or the value is not there.
fn unless_missing(status: WIN32_ERROR) -> io::Result<bool> {
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    check(status).map(|()| true)
}

fn is(error: &io::Error, code: WIN32_ERROR) -> bool {
    error.raw_os_error() == Some(code.0 as i32)
}
