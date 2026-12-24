//! Gives the exe its icon and version information and keeps foreign DLLs out.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

/// `LOAD_LIBRARY_SEARCH_SYSTEM32`: the DLLs the exe is linked to come from
/// System32 and never from the folder the program was downloaded to.
const DEPENDENT_LOAD_FLAG: &str = "/DEPENDENTLOADFLAG:0x800";

/// The flag does not reach what these DLLs are linked to in turn: `icu.dll` and
/// `Microsoft.Internal.WarpPal.dll` would come from the program's folder. So
/// they are loaded at their first use, when `platform::dll_search` is in effect.
const DELAYED: [&str; 4] = ["dcomp", "icuuc", "propsys", "uiautomationcore"];

/// What Explorer, the taskbar and Alt+Tab show: 16, 20, 24, 32, 48 and 256 px.
/// Made by `assets/logo/make_icon.py` from the drawings next to it.
const ICON: &str = "assets/earrust.ico";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    let is = |name: &str, value: &str| env::var(name).is_ok_and(|it| it == value);
    if !is("CARGO_CFG_TARGET_OS", "windows") {
        return Ok(());
    }
    if is("CARGO_CFG_TARGET_ENV", "msvc") {
        println!("cargo:rustc-link-arg-bins={DEPENDENT_LOAD_FLAG}");
        for dll in DELAYED {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }

    println!("cargo:rerun-if-changed={ICON}");
    let icon = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join(ICON);
    let file = Path::new(&env::var("OUT_DIR")?).join("resources.rc");
    fs::write(&file, icon_resource(&icon) + &version_resource())?;
    embed_resource::compile(&file, embed_resource::NONE).manifest_required()?;
    Ok(())
}

/// Windows takes the icon with the lowest id for the program, and GPUI gives
/// its windows the one with the id 1.
fn icon_resource(icon: &Path) -> String {
    // The resource compiler reads a backslash as the start of an escape.
    format!("1 ICON \"{}\"\n", icon.display().to_string().replace('\\', "/"))
}

/// The updater compares `ProductVersion` with the version of a release, so it
/// has to be the complete version from Cargo.toml.
fn version_resource() -> String {
    let part = |name: &str| env::var(name).unwrap_or_default();
    let version = part("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        part("CARGO_PKG_VERSION_MAJOR"),
        part("CARGO_PKG_VERSION_MINOR"),
        part("CARGO_PKG_VERSION_PATCH")
    );
    format!(
        r#"1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "EarRust"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "earrust"
      VALUE "LegalCopyright", "(c) The EarRust contributors. Licensed under AGPL-3.0-or-later."
      VALUE "OriginalFilename", "earrust.exe"
      VALUE "ProductName", "EarRust"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    )
}
