//! Programs that say which version they are.

use std::path::Path;
use std::time::Duration;
use std::{fs, io, thread};

use semver::Version;
use windows::Win32::System::LibraryLoader::{
    BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
};
use windows::core::{HSTRING, PCWSTR};

const VERSION_RESOURCE: u16 = 16;

/// Makes a program on disk say that it is `version`. Everything else in it
/// stays as it is, so it can still be run, but only once it is not running.
///
/// The language is "none", which comes before all others, so this version is
/// the one that is found even if the program has another.
pub fn stamp(program: &Path, version: &Version) -> io::Result<()> {
    let mut attempts = 0..20;
    loop {
        match try_to_stamp(program, version) {
            // Virus scanners look at a new program at just that moment.
            Err(_) if attempts.next().is_some() => thread::sleep(Duration::from_millis(100)),
            result => return Ok(result?),
        }
    }
}

fn try_to_stamp(program: &Path, version: &Version) -> windows::core::Result<()> {
    let resource = version_resource(&version.to_string());
    // Windows takes small numbers in place of names.
    let id = |number: u16| PCWSTR(usize::from(number) as *const u16);
    // SAFETY: the path is a terminated string, the resource outlives the call
    // that copies it, and the handle is used up by the last call.
    unsafe {
        let update = BeginUpdateResourceW(&HSTRING::from(program), false)?;
        let done = UpdateResourceW(
            update,
            id(VERSION_RESOURCE),
            id(1),
            0,
            Some(resource.as_ptr().cast()),
            resource.len() as u32,
        );
        EndUpdateResourceW(update, done.is_err())?;
        done
    }
}

/// The bytes of `program` with another version. `scratch` is a file to do this
/// in; it is deleted.
pub fn stamped(program: &[u8], version: &Version, scratch: &Path) -> io::Result<Vec<u8>> {
    fs::write(scratch, program)?;
    stamp(scratch, version)?;
    let bytes = fs::read(scratch)?;
    fs::remove_file(scratch)?;
    Ok(bytes)
}

/// The smallest file that has a version. Windows refuses to run it, because it
/// is for no kind of processor.
pub fn unusable(version: &str) -> Vec<u8> {
    const SECTION: u32 = 0x1000;
    let mut image = vec![0; 0x200];
    let mut put = |at: usize, bytes: &[u8]| image[at..at + bytes.len()].copy_from_slice(bytes);
    let resource = version_resource(version);

    put(0, b"MZ");
    put(0x3c, &0x40u32.to_le_bytes());
    put(0x40, b"PE\0\0");
    put(0x46, &1u16.to_le_bytes()); // one section
    put(0x54, &240u16.to_le_bytes()); // length of the optional header
    put(0x58, &0x20bu16.to_le_bytes()); // for 64 bits
    put(0x58 + 108, &16u32.to_le_bytes()); // number of directories
    put(0x58 + 112 + 2 * 8, &SECTION.to_le_bytes()); // the resources
    let section = 0x58 + 240;
    put(section, b".rsrc");
    put(section + 12, &SECTION.to_le_bytes());
    put(section + 16, &(0x58 + resource.len() as u32).to_le_bytes());
    put(section + 20, &0x200u32.to_le_bytes());

    // A directory with one entry for each of type, name and language, then
    // where the resource is.
    for (id, next) in [
        (u32::from(VERSION_RESOURCE), 0x18 | 1 << 31),
        (1, 0x30 | 1 << 31),
        (0, 0x48u32),
    ] {
        image.extend([0; 14]);
        image.extend(1u16.to_le_bytes());
        image.extend(id.to_le_bytes());
        image.extend(next.to_le_bytes());
    }
    for number in [SECTION + 0x58, resource.len() as u32, 0, 0] {
        image.extend(number.to_le_bytes());
    }
    image.extend(resource);
    image
}

/// What a resource compiler makes of a `VERSIONINFO` with only this string.
pub fn version_resource(version: &str) -> Vec<u8> {
    // Only its signature and the version of the structure.
    let mut fixed = vec![0; 52];
    fixed[..8].copy_from_slice(&[0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]);
    let string = block("ProductVersion", 1, &utf16(version), &[]);
    let table = block("040904b0", 1, &[], &string);
    let strings = block("StringFileInfo", 1, &[], &table);
    block("VS_VERSION_INFO", 0, &fixed, &strings)
}

fn block(key: &str, kind: u16, value: &[u8], children: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 6];
    bytes.extend(utf16(key));
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(value);
    if !children.is_empty() {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend(children);
    }
    // Text is counted in characters.
    let value_length = if kind == 1 {
        value.len() / 2
    } else {
        value.len()
    };
    for (at, number) in [(0, bytes.len() as u16), (2, value_length as u16), (4, kind)] {
        bytes[at..at + 2].copy_from_slice(&number.to_le_bytes());
    }
    bytes
}

fn utf16(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}
