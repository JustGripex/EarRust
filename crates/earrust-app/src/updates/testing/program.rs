//! The smallest file that counts as a program with a version. Windows refuses
//! to run it, because it is for no kind of processor.

const VERSION_RESOURCE: u32 = 16;
/// Where the resources begin, in the file and in memory.
const IN_FILE: usize = 0x200;
const IN_MEMORY: u32 = 0x1000;
/// Length of three directories and of what says where the resource is.
const TREE: u32 = 0x58;
const IS_DIRECTORY: u32 = 1 << 31;

pub fn with_version(version: &str) -> Vec<u8> {
    let resource = version_resource(version);
    let length = resource.len() as u32;

    let mut image = vec![0; IN_FILE];
    let mut put = |at: usize, bytes: &[u8]| image[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"MZ");
    put(0x3c, &0x40u32.to_le_bytes());
    put(0x40, b"PE\0\0");
    put(0x46, &1u16.to_le_bytes()); // one section
    let optional = 0x58;
    put(0x54, &240u16.to_le_bytes()); // length of the optional header
    put(optional, &0x20bu16.to_le_bytes()); // for 64 bits
    put(optional + 108, &16u32.to_le_bytes()); // number of data directories
    put(optional + 128, &IN_MEMORY.to_le_bytes()); // the one of the resources
    let section = optional + 240;
    put(section, b".rsrc");
    put(section + 12, &IN_MEMORY.to_le_bytes());
    put(section + 16, &(TREE + length).to_le_bytes());
    put(section + 20, &(IN_FILE as u32).to_le_bytes());

    // One entry for each of type, name and language.
    for (id, next) in [
        (VERSION_RESOURCE, 0x18 | IS_DIRECTORY),
        (1, 0x30 | IS_DIRECTORY),
        (0, 0x48),
    ] {
        image.extend([0; 14]);
        image.extend(1u16.to_le_bytes());
        image.extend(id.to_le_bytes());
        image.extend(next.to_le_bytes());
    }
    for number in [IN_MEMORY + TREE, length, 0, 0] {
        image.extend(number.to_le_bytes());
    }
    image.extend(resource);
    image
}

/// What a resource compiler makes of a `VERSIONINFO` with only this string.
fn version_resource(version: &str) -> Vec<u8> {
    let mut fixed = vec![0; 52];
    // Its signature and the version of the structure.
    fixed[..8].copy_from_slice(&[0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]);
    let string = block("ProductVersion", 1, &utf16(version), &[]);
    let table = block("000004b0", 1, &[], &string);
    let strings = block("StringFileInfo", 1, &[], &table);
    block("VS_VERSION_INFO", 0, &fixed, &strings)
}

fn block(key: &str, kind: u16, value: &[u8], children: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 6];
    bytes.extend(utf16(key));
    for part in [value, children] {
        if !part.is_empty() {
            bytes.resize(bytes.len().next_multiple_of(4), 0);
            bytes.extend(part);
        }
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
