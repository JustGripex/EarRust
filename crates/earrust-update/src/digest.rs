//! SHA-256 digests, computed by Windows CNG.

use std::fmt;
use std::io::{self, Read};

use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData,
};

use crate::{Error, Result};

const LENGTH: usize = 32;
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Digest([u8; LENGTH]);

impl Digest {
    /// Reads GitHub's notation, `sha256:` and 64 hexadecimal digits.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix("sha256:")?.as_bytes();
        if hex.len() != LENGTH * 2 {
            return None;
        }
        let mut bytes = [0; LENGTH];
        for (byte, [high, low]) in bytes.iter_mut().zip(hex.as_chunks::<2>().0) {
            *byte = nibble(*high)? << 4 | nibble(*low)?;
        }
        Some(Self(bytes))
    }
}

fn nibble(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sha256:")?;
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Hashes everything `reader` has left.
pub(crate) fn of_reader(reader: &mut dyn Read) -> Result<Digest> {
    while_copying(reader, |_| Ok(()))
}

/// Hands everything `reader` has left to `write`, and hashes it as it was read.
pub(crate) fn while_copying(
    reader: &mut dyn Read,
    mut write: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<Digest> {
    let hasher = Hasher::new()?;
    let mut buffer = vec![0; CHUNK];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return hasher.finish(),
            Ok(count) => {
                hasher.update(&buffer[..count])?;
                write(&buffer[..count])?;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
}

struct Hasher(BCRYPT_HASH_HANDLE);

impl Hasher {
    fn new() -> Result<Self> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: `handle` is a valid place for the result. The algorithm is a
        // pseudo handle that is always open, and CNG allocates the hash object.
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) }
            .ok()
            .map_err(system)?;
        Ok(Self(handle))
    }

    fn update(&self, bytes: &[u8]) -> Result<()> {
        // SAFETY: the handle is live until drop; `bytes` is at most `CHUNK` long.
        unsafe { BCryptHashData(self.0, bytes, 0) }
            .ok()
            .map_err(system)
    }

    fn finish(self) -> Result<Digest> {
        let mut bytes = [0; LENGTH];
        // SAFETY: the handle is live until drop; the buffer has the size of a
        // SHA-256 digest.
        unsafe { BCryptFinishHash(self.0, &mut bytes, 0) }
            .ok()
            .map_err(system)?;
        Ok(Digest(bytes))
    }
}

impl Drop for Hasher {
    fn drop(&mut self) {
        // SAFETY: created in `new` and not used afterwards.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

fn system(error: windows::core::Error) -> Error {
    Error::Io(error.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha256(bytes: &[u8]) -> String {
        of_reader(&mut &bytes[..]).expect("hash").to_string()
    }

    #[test]
    fn known_vectors() {
        assert_eq!(
            sha256(b""),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Longer than one chunk.
        assert_eq!(
            sha256(&vec![b'a'; 1_000_000]),
            "sha256:cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn parsing_is_strict_about_everything_but_case() {
        let hex = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let digest = Digest::parse(&format!("sha256:{hex}")).expect("valid");
        assert_eq!(digest.to_string(), format!("sha256:{hex}"));
        assert_eq!(
            Digest::parse(&format!("sha256:{}", hex.to_uppercase())),
            Some(digest)
        );
        for text in [
            String::new(),
            hex.into(),
            "sha256:".into(),
            format!("sha512:{hex}"),
            format!("SHA256:{hex}"),
            format!("sha256:{}", &hex[1..]),
            format!("sha256:{hex}0"),
            format!("sha256: {}", &hex[1..]),
            format!("sha256:+{}", &hex[1..]),
            format!("sha256:{}g", &hex[1..]),
            format!("sha256:{}é", &hex[2..]),
        ] {
            assert_eq!(Digest::parse(&text), None, "{text}");
        }
    }

    #[test]
    fn a_read_error_is_passed_on() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("broken"))
            }
        }
        assert!(matches!(of_reader(&mut Broken), Err(Error::Io(_))));
    }
}
