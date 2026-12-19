//! Safe save of the extended editor's part library (`Libraries/parts.seria`).
//!
//! The native close path (`Shipworks_CloseScreen` -> `ISerializable_SerializeToFile`) writes
//! `Libraries/parts.seria` directly. During a transient-profile session this module instead
//! serializes to a temporary file, syncs it, backs up the previous file, and renames the temp
//! over the original, matching the `OL.seria` save pipeline.

use std::ffi::{c_char, CStr};
use std::fs::{self, OpenOptions};
use std::path::Path;

const SERIALIZE_TO_FILE: usize = 0x1_4024_e3e0;

const PARTS_PATH: &str = "Libraries/parts.seria";
const PARTS_TMP_PATH: &str = "Libraries/parts.seria.exted_tmp";
const PARTS_TMP_PATH_C: &CStr = c"Libraries/parts.seria.exted_tmp";
const PARTS_BACKUP_PATH: &str = "Libraries/parts.seria.exted.bak";

/// Replacement for the native call at `0x1400d230e`.
///
/// Outside a mod session the original native write runs unchanged. Inside a session the
/// library is written through the atomic temp/backup/rename path.
///
/// # Safety
///
/// Called by the patched call site on the game thread with the live library pointer and path.
pub(crate) unsafe fn serialize_parts(library: usize, path: *const c_char) {
    if !crate::session_active() && !crate::battle::protects_library() {
        let serialize: unsafe extern "C" fn(usize, *const c_char) -> bool =
            unsafe { std::mem::transmute(SERIALIZE_TO_FILE) };
        // SAFETY: the call site passes the native library pointer and path unchanged.
        unsafe { serialize(library, path) };
        return;
    }

    if let Err(error) = write_parts_library(library) {
        log::error!("hf_extended_editor: parts.seria was not saved: {error}");
    }
}

fn write_parts_library(library: usize) -> Result<(), String> {
    if library == 0 {
        return Err("parts library is null".to_string());
    }

    let serialize: unsafe extern "C" fn(usize, *const c_char) -> bool =
        unsafe { std::mem::transmute(SERIALIZE_TO_FILE) };
    // SAFETY: the library was just proved non-null; the path is a static NUL-terminated C string.
    let ok = unsafe { serialize(library, PARTS_TMP_PATH_C.as_ptr()) };
    if !ok {
        let _ = fs::remove_file(PARTS_TMP_PATH);
        return Err("native serializer returned false".to_string());
    }

    let length = fs::metadata(PARTS_TMP_PATH)
        .map_err(|error| format!("cannot stat {PARTS_TMP_PATH}: {error}"))?
        .len();
    if length == 0 {
        let _ = fs::remove_file(PARTS_TMP_PATH);
        return Err("native serializer wrote an empty file".to_string());
    }

    if let Ok(file) = OpenOptions::new().write(true).open(PARTS_TMP_PATH) {
        let _ = file.sync_all();
    }

    if Path::new(PARTS_PATH).is_file() {
        fs::copy(PARTS_PATH, PARTS_BACKUP_PATH).map_err(|error| {
            format!("cannot back up {PARTS_PATH} to {PARTS_BACKUP_PATH}: {error}")
        })?;
    }
    fs::rename(PARTS_TMP_PATH, PARTS_PATH)
        .map_err(|error| format!("cannot replace {PARTS_PATH} with {PARTS_TMP_PATH}: {error}"))?;

    log::info!(
        "hf_extended_editor: saved {PARTS_PATH} ({length} bytes); previous file kept at {PARTS_BACKUP_PATH}"
    );
    Ok(())
}
