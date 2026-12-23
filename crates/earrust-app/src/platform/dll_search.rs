//! Where Windows looks for DLLs. By default that is the program's own folder
//! first, which for a downloaded program is full of files from anywhere.

use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};

/// From now on DLLs that are asked for by name come from System32 only, also
/// those that a DLL needs in turn. What is loaded before the program begins is
/// taken care of in `build.rs`.
///
/// Drivers, input methods and overlays that keep DLLs beside themselves are not
/// affected: whoever loads one by its path, in a way that finds the others at
/// all, still finds them. Only the folders in `PATH` are no longer searched.
pub fn system_only() {
    // SAFETY: takes nothing but flags.
    if let Err(error) = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } {
        eprintln!("earrust: could not restrict where DLLs come from: {error}");
    }
}
