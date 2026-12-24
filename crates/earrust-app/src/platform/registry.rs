//! A few values below one root: that of the current user, or that of a file
//! which stands in for it.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_UNSUPPORTED_TYPE, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_ROUTINE_FLAGS, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
    RRF_NOEXPAND, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteKeyValueW, RegDeleteKeyW, RegEnumValueW, RegGetValueW, RegLoadAppKeyW, RegOpenKeyExW,
    RegQueryValueExW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// Reading and changing the values of a key, and nothing about keys in it.
const VALUES: REG_SAM_FLAGS = REG_SAM_FLAGS(KEY_QUERY_VALUE.0 | KEY_SET_VALUE.0);

/// A value exactly as it is, whatever it means, to be put back later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawValue {
    pub name: HSTRING,
    /// `REG_SZ` and so on.
    pub kind: u32,
    pub bytes: Vec<u8>,
}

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
    /// One with variables that Windows would fill in is not one here: we never
    /// write those, and what is in them is up to others.
    pub fn text(&self, key: PCWSTR, name: PCWSTR) -> io::Result<Option<String>> {
        let bytes = match self.data(key, name, RRF_RT_REG_SZ | RRF_NOEXPAND) {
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
        self.open(key, KEY_QUERY_VALUE).map(|key| key.is_some())
    }

    /// The key as a root of its own, for changes that must not create it.
    /// `None` if there is none.
    pub fn existing(&self, key: PCWSTR) -> io::Result<Option<Self>> {
        self.open(key, VALUES)
    }

    /// Every value of a key as it is. `None` if there is no such key.
    pub fn raw_values(&self, key: PCWSTR) -> io::Result<Option<Vec<RawValue>>> {
        let Some(key) = self.open(key, KEY_QUERY_VALUE)? else {
            return Ok(None);
        };
        let mut values = Vec::new();
        for name in key.names()? {
            // One that is gone meanwhile is not there.
            values.extend(key.raw(&name)?);
        }
        Ok(Some(values))
    }

    /// Makes a key exactly what [`raw_values`](Self::raw_values) has found,
    /// which can be that it does not exist. Tries every value and returns the
    /// first error.
    pub fn restore_values(&self, key: PCWSTR, values: Option<&[RawValue]>) -> io::Result<()> {
        let Some(values) = values else {
            return self.delete_key(key);
        };
        let key = self.create(key)?;
        let mut result = Ok(());
        for name in key.names()? {
            if !values.iter().any(|value| value.name == name) {
                result = result.and(key.delete_value(PCWSTR::null(), PCWSTR(name.as_ptr())));
            }
        }
        for value in values {
            result = result.and(key.set_raw(value));
        }
        result
    }

    /// One value as it is.
    pub fn raw_value(&self, key: PCWSTR, name: &HSTRING) -> io::Result<Option<RawValue>> {
        match self.open(key, KEY_QUERY_VALUE)? {
            Some(key) => key.raw(name),
            None => Ok(None),
        }
    }

    /// `None` deletes it.
    pub fn restore_value(
        &self,
        key: PCWSTR,
        name: &HSTRING,
        value: Option<&RawValue>,
    ) -> io::Result<()> {
        match value {
            Some(value) => self.create(key)?.set_raw(value),
            None => self.delete_value(key, PCWSTR(name.as_ptr())),
        }
    }

    /// The names of the values of the root itself.
    fn names(&self) -> io::Result<Vec<HSTRING>> {
        // As long as a name can be, and terminated.
        let mut buffer = vec![0; 16 * 1024];
        let mut names = Vec::new();
        for index in 0.. {
            let mut length = buffer.len() as u32;
            // SAFETY: the buffer is as long as `length` says; the rest is
            // optional.
            let status = unsafe {
                RegEnumValueW(
                    self.root,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            check(status)?;
            let name = buffer.get(..length as usize).unwrap_or_default();
            names.push(HSTRING::from_wide(name));
        }
        Ok(names)
    }

    /// A value of the root itself.
    fn raw(&self, name: &HSTRING) -> io::Result<Option<RawValue>> {
        let mut kind = REG_VALUE_TYPE::default();
        let mut bytes = vec![0; 512];
        loop {
            let mut size = bytes.len() as u32;
            // Not `RegGetValueW`, which adds what a text lacks at its end.
            // SAFETY: the name is a terminated string, and the buffer has as
            // many bytes as `size` says.
            let status = unsafe {
                RegQueryValueExW(
                    self.root,
                    name,
                    None,
                    Some(&mut kind),
                    Some(bytes.as_mut_ptr()),
                    Some(&mut size),
                )
            };
            if status == ERROR_MORE_DATA {
                bytes.resize((size as usize).max(bytes.len() * 2), 0);
                continue;
            }
            return Ok(unless_missing(status)?.then(|| {
                bytes.truncate(size as usize);
                RawValue {
                    name: name.clone(),
                    kind: kind.0,
                    bytes,
                }
            }));
        }
    }

    fn set_raw(&self, value: &RawValue) -> io::Result<()> {
        let name = PCWSTR(value.name.as_ptr());
        let kind = REG_VALUE_TYPE(value.kind);
        self.set(PCWSTR::null(), name, kind, &value.bytes)
    }

    /// Opens a key, which is created if necessary.
    fn create(&self, key: PCWSTR) -> io::Result<Self> {
        let mut root = HKEY::default();
        // SAFETY: the key is a terminated string, and the result goes to a
        // variable that outlives the call.
        check(unsafe {
            RegCreateKeyExW(
                self.root,
                key,
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                VALUES,
                None,
                &mut root,
                None,
            )
        })?;
        Ok(Self {
            root,
            is_opened: true,
        })
    }

    fn open(&self, key: PCWSTR, access: REG_SAM_FLAGS) -> io::Result<Option<Self>> {
        let mut root = HKEY::default();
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
        // Windows looks behind a text that is not terminated: if there happens to
        // be a zero, it is stored as well.
        let mut data = bytes.to_vec();
        data.extend([0xff; 2]);
        // SAFETY: the strings are terminated, and the data is longer than the
        // length says.
        check(unsafe {
            RegSetKeyValueW(
                self.root,
                key,
                name,
                kind.0,
                Some(data.as_ptr().cast()),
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
