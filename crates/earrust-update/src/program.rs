//! What a program file says about its own version.
//!
//! The file is read as plain bytes and never mapped or loaded, because it may
//! come from anywhere. Every offset and length in it is a claim that may be
//! wrong, so all access is checked, and nothing is searched without a limit.

use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::Path;

use semver::Version;

use crate::release::MAX_SIZE;

/// `RT_VERSION`, the type of a version resource.
const VERSION_RESOURCE: u32 = 16;
/// The place of the resources in the list of data directories.
const RESOURCES: usize = 2;
/// How many resources of that type, and languages of each, are looked at.
const MAX_ALTERNATIVES: usize = 16;
/// Set in a resource directory for "this leads to another directory".
const IS_DIRECTORY: u32 = 1 << 31;

/// The version a program carries in its version resource, as `ProductVersion`.
/// `None` when there is none, or when it is not a semantic version. The program
/// is not run.
pub fn embedded_version(exe: &Path) -> Option<Version> {
    version_of(&mut File::open(exe).ok()?).ok()?
}

/// Like [`embedded_version`], for a file that is already open.
pub(crate) fn version_of(file: &mut File) -> io::Result<Option<Version>> {
    file.rewind()?;
    let mut image = Vec::new();
    // Nothing larger is ever released; the rest of such a file is left out.
    file.take(MAX_SIZE).read_to_end(&mut image)?;
    Ok(product_version(&image).and_then(|text| Version::parse(&text).ok()))
}

fn product_version(image: &[u8]) -> Option<String> {
    version_resources(image)?.find_map(product_version_in)
}

/// Every version resource of a program, in all languages.
fn version_resources(image: &[u8]) -> Option<impl Iterator<Item = &[u8]>> {
    let headers = Headers::read(image)?;
    let tree = image.get(headers.offset(headers.resources)?..)?;
    // Three levels: the type, the name and the language.
    let (_, versions) = directory(tree, 0).find(|(id, _)| *id == VERSION_RESOURCE)?;
    let languages = directory(tree, subdirectory(versions)?)
        .take(MAX_ALTERNATIVES)
        .filter_map(|(_, name)| subdirectory(name))
        .flat_map(|languages| directory(tree, languages).take(MAX_ALTERNATIVES));
    Some(languages.filter_map(move |(_, entry)| {
        let entry = entry as usize;
        let start = headers.offset(u32_at(tree, entry)?)?;
        let length = u32_at(tree, entry.checked_add(4)?)? as usize;
        image.get(start..start.checked_add(length)?)
    }))
}

/// The ids and values of a resource directory. Names count as ids that do not
/// exist: they have the highest bit set.
fn directory(tree: &[u8], at: usize) -> impl Iterator<Item = (u32, u32)> {
    let entries = tree.get(at..).unwrap_or_default();
    let count = |at| u16_at(entries, at).map_or(0, usize::from);
    let count = count(12) + count(14);
    let entries = entries.get(16..).unwrap_or_default();
    let entries = entries.chunks(8).take(count);
    entries.map_while(|entry| Some((u32_at(entry, 0)?, u32_at(entry, 4)?)))
}

fn subdirectory(value: u32) -> Option<usize> {
    (value & IS_DIRECTORY != 0).then_some((value & !IS_DIRECTORY) as usize)
}

/// The parts of the headers that lead to the resources.
struct Headers<'a> {
    /// Where the resources are when the program is loaded.
    resources: u32,
    /// One entry of 40 bytes for each section.
    sections: &'a [u8],
}

impl<'a> Headers<'a> {
    fn read(image: &'a [u8]) -> Option<Self> {
        let start = u32_at(image, 0x3c)? as usize;
        let headers = image.get(start..)?;
        if !image.starts_with(b"MZ") || !headers.starts_with(b"PE\0\0") {
            return None;
        }
        let section_count = u16_at(headers, 6)? as usize;
        let optional_length = u16_at(headers, 20)? as usize;
        let optional = headers.get(24..24 + optional_length)?;
        let directories = match u16_at(optional, 0)? {
            0x10b => 96,
            0x20b => 112,
            _ => return None,
        };
        if u32_at(optional, directories - 4)? as usize <= RESOURCES {
            return None;
        }
        let sections = headers.get(24 + optional_length..)?;
        Some(Self {
            resources: u32_at(optional, directories + RESOURCES * 8)?,
            sections: sections.get(..section_count * 40)?,
        })
    }

    /// Where in the file something is that has this address when loaded.
    fn offset(&self, address: u32) -> Option<usize> {
        self.sections
            .as_chunks::<40>()
            .0
            .iter()
            .find_map(|section| {
                let within = address.checked_sub(u32_at(section, 12)?)?;
                let start = u32_at(section, 20)? as usize;
                let is_in_file = within < u32_at(section, 16)?;
                is_in_file.then(|| start.checked_add(within as usize))?
            })
    }
}

/// Finds `StringFileInfo`, any language, `ProductVersion`.
fn product_version_in(resource: &[u8]) -> Option<String> {
    let root = blocks(resource).next()?;
    if root.key != "VS_VERSION_INFO" {
        return None;
    }
    let children = root.body.get(aligned(root.value_length)..)?;
    blocks(children)
        .filter(|block| block.key == "StringFileInfo")
        .flat_map(|strings| blocks(strings.body))
        .flat_map(|language| blocks(language.body))
        .find(|string| string.key == "ProductVersion")
        // Its length is not used: tools do not agree on how to count it.
        .map(|string| text(string.body).trim().to_owned())
}

/// The building block of a version resource: a name, a value and more blocks.
struct Block<'a> {
    key: String,
    value_length: usize,
    /// The value, if any, and then the blocks within.
    body: &'a [u8],
}

fn blocks(mut bytes: &[u8]) -> impl Iterator<Item = Block<'_>> {
    const HEAD: usize = 6;
    std::iter::from_fn(move || {
        let length = usize::from(u16_at(bytes, 0)?);
        // At least the head, so that every step makes progress.
        let block = bytes.get(..length).filter(|_| length >= HEAD)?;
        let key = text(&block[HEAD..]);
        let after_key = aligned(HEAD + (key.encode_utf16().count() + 1) * 2);
        let value_length = usize::from(u16_at(block, 2)?);
        bytes = bytes.get(aligned(length)..).unwrap_or_default();
        Some(Block {
            key,
            value_length,
            body: block.get(after_key..).unwrap_or_default(),
        })
    })
}

/// UTF-16 up to the first zero.
fn text(bytes: &[u8]) -> String {
    let (units, _) = bytes.as_chunks();
    let units = units.iter().map(|unit| u16::from_le_bytes(*unit));
    let units = units.take_while(|unit| *unit != 0);
    char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn aligned(length: usize) -> usize {
    length.next_multiple_of(4)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_le_bytes(*bytes))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

#[cfg(test)]
mod tests;
