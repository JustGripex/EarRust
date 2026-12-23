use std::fs;
use std::time::{Duration, Instant};

use super::*;
use crate::install::testing::Folder;
use crate::install::testing::program::{stamp, unusable, version_resource};

fn version(text: &str) -> Version {
    Version::parse(text).expect("version")
}

#[test]
fn reads_the_version_of_a_program() {
    let folder = Folder::new("version");
    for text in ["1.2.3", "0.1.0", "10.20.30-rc.1+build.5"] {
        let exe = folder.file("ç.exe", &unusable(text));
        assert_eq!(embedded_version(&exe), Some(version(text)));
    }
    for contents in [
        &b""[..],
        b"MZ",
        b"text",
        &unusable("1.2"),
        &unusable("1.2.3.4"),
        &unusable("v1.2.3"),
        &unusable(""),
    ] {
        let exe = folder.file("ç.exe", contents);
        assert_eq!(embedded_version(&exe), None);
    }
    assert_eq!(embedded_version(&folder.path("missing.exe")), None);
    assert_eq!(embedded_version(folder.root()), None);
}

#[test]
fn reads_a_version_that_windows_wrote() {
    let folder = Folder::new("version-stamped");
    let own = fs::read(std::env::current_exe().expect("own path")).expect("readable");
    let exe = folder.file("own.exe", &own);
    assert_eq!(embedded_version(&exe), None);
    for text in ["1.2.3", "1.3.0"] {
        stamp(&exe, &version(text)).expect("stamped");
        assert_eq!(embedded_version(&exe), Some(version(text)));
    }
}

#[test]
fn reads_what_a_resource_compiler_wrote() {
    for name in ["PING.EXE", "where.exe", "cmd.exe"] {
        let image = fs::read(format!(r"C:\Windows\System32\{name}")).expect("readable");
        let version = product_version(&image).expect("a version");
        assert!(version.starts_with("10.0."), "{name}: {version}");
        // Four numbers are not a semantic version.
        assert_eq!(Version::parse(&version).ok(), None);
    }
}

#[test]
fn the_file_may_have_been_read_before() {
    let folder = Folder::new("version-open");
    let mut file = File::open(folder.file("a.exe", &unusable("1.2.3"))).expect("open");
    file.read_to_end(&mut Vec::new()).expect("readable");
    let found = version_of(&mut file).expect("readable");
    assert_eq!(found, Some(version("1.2.3")));
}

#[test]
fn a_damaged_file_does_no_harm() {
    let image = unusable("1.2.3");
    let limit = Instant::now() + Duration::from_secs(20);
    for length in 0..image.len() {
        // The last bytes are the end of the version itself.
        let _ = product_version(&image[..length]);
    }
    for at in 0..image.len() {
        for value in [0, 1, 0x7f, 0x80, 0xff] {
            let mut damaged = image.clone();
            damaged[at] = value;
            let _ = product_version(&damaged);
            // Lengths and offsets are up to four bytes long.
            let end = damaged.len().min(at + 4);
            damaged[at..end].fill(value);
            let _ = product_version(&damaged);
        }
    }
    assert!(Instant::now() < limit);
}

#[test]
fn directories_that_lead_back_to_themselves_end() {
    let mut image = unusable("1.2.3");
    // The resources begin at 0x200: every directory has as many entries as
    // possible, and all of them lead to the first directory.
    image.truncate(0x200);
    image.extend([0; 14]);
    image.extend([0xff; 2]);
    for _ in 0..0xffff {
        image.extend(VERSION_RESOURCE.to_le_bytes());
        image.extend(IS_DIRECTORY.to_le_bytes());
    }
    let start = Instant::now();
    assert_eq!(product_version(&image), None);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn blocks_without_a_length_end() {
    let mut resource = version_resource("1.2.3");
    assert_eq!(product_version_in(&resource).as_deref(), Some("1.2.3"));
    resource.truncate(0x60);
    resource.extend([0; 64]);
    resource[0] = 0x80;
    assert_eq!(product_version_in(&resource), None);
}
