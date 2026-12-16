//! Drag-and-drop media protocol for the mod's own `.res` files.
//!
//! Portions adapted from `hf_manual` v0.1.0 (MIT, Copyright (c) 2026 Duumvir-hf).
//!
//! Scans the mod's asset folders for `*.res` files. Any missing `Include <relative path>` line is
//! appended once to `<game>/Media/media.res` (backing it up first); the game must then be closed
//! and relaunched because the engine only reads `media.res` during startup. The first launch
//! intentionally freezes every other process thread and prints a notice until the user closes the
//! game manually.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const ASSET_DIRS: &[&str] = &["Modloader/ext_ed", "Modloader/hf_extended_editor"];
const FLAT_MANUAL_DIR: &str = "Modloader/manual";
const BACKUP_NAME: &str = "media.res.before-ext-ed";

/// Game root derived from the running executable.
fn game_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

fn normalize_include(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_ascii_lowercase()
}

fn collect_res_files(directory: &Path, depth: u8, root: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_res_files(&path, depth - 1, root, out);
            }
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let is_res = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("res"));
        if !is_res {
            continue;
        }
        if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Relative `Modloader/...` paths of every `.res` file this mod should include.
fn asset_res_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for directory in ASSET_DIRS {
        collect_res_files(&root.join(directory), 4, root, &mut files);
    }
    // Also accept .res files dropped flat into Modloader/manual/ (without module subdirectories).
    let flat = root.join(FLAT_MANUAL_DIR);
    if let Ok(entries) = fs::read_dir(&flat) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_res = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("res"));
            if !is_res {
                continue;
            }
            if let Ok(relative) = path.strip_prefix(root) {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files.sort();
    files.dedup();
    files
}

/// Appends missing `Include` lines for this mod's `.res` files to `Media/media.res`.
/// Returns `Ok(true)` when the file was modified; the caller must freeze until the game is closed.
pub(crate) fn ensure_media_includes() -> Result<bool, String> {
    let root = game_root().ok_or_else(|| "cannot determine the game root".to_string())?;
    let includes = asset_res_files(&root);
    if includes.is_empty() {
        return Ok(false);
    }

    let media_path = root.join("Media").join("media.res");
    let bytes = fs::read(&media_path)
        .map_err(|error| format!("cannot read {}: {error}", media_path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut present = BTreeSet::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let line_bytes = trimmed.as_bytes();
        if line_bytes.len() > 7 && line_bytes[..7].eq_ignore_ascii_case(b"Include") {
            let rest = String::from_utf8_lossy(&line_bytes[7..]);
            let rest = rest.trim();
            if !rest.is_empty() {
                present.insert(normalize_include(rest));
            }
        }
    }
    let missing: Vec<&String> = includes
        .iter()
        .filter(|line| !present.contains(&normalize_include(line)))
        .collect();
    if missing.is_empty() {
        return Ok(false);
    }

    let backup = root.join("Media").join(BACKUP_NAME);
    if !backup.exists() {
        fs::copy(&media_path, &backup)
            .map_err(|error| format!("cannot back up media.res: {error}"))?;
    }

    let mut output = bytes;
    if !output.ends_with(b"\n") {
        output.extend_from_slice(b"\r\n");
    }
    for line in &missing {
        output.extend_from_slice(b"Include ");
        output.extend_from_slice(line.as_bytes());
        output.extend_from_slice(b"\r\n");
    }
    let mut file = fs::File::create(&media_path)
        .map_err(|error| format!("cannot write {}: {error}", media_path.display()))?;
    file.write_all(&output)
        .map_err(|error| format!("cannot write {}: {error}", media_path.display()))?;
    file.flush().ok();
    for line in &missing {
        log::info!("hf_extended_editor: media.res: appended Include {line}");
    }
    Ok(true)
}

/// Suspends every thread of this process except the current Modloader worker thread.
pub(crate) fn freeze_other_threads() {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetCurrentThreadId, OpenThread, SuspendThread, THREAD_SUSPEND_RESUME,
    };

    let process_id = unsafe { GetCurrentProcessId() };
    let self_thread = unsafe { GetCurrentThreadId() };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
        log::warn!("hf_extended_editor: could not snapshot threads for the intentional freeze");
        return;
    }
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        cntUsage: 0,
        th32ThreadID: 0,
        th32OwnerProcessID: 0,
        tpBasePri: 0,
        tpDeltaPri: 0,
        dwFlags: 0,
    };
    let mut suspended = 0_u32;
    if unsafe { Thread32First(snapshot, &mut entry) } != 0 {
        loop {
            if entry.th32OwnerProcessID == process_id && entry.th32ThreadID != self_thread {
                let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if !handle.is_null() {
                    if unsafe { SuspendThread(handle) } != u32::MAX {
                        suspended += 1;
                    }
                    unsafe { CloseHandle(handle) };
                }
            }
            if unsafe { Thread32Next(snapshot, &mut entry) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snapshot) };
    log::info!("hf_extended_editor: intentional freeze suspended {suspended} game thread(s)");
}

/// Prints the intentional-freeze notice, freezes the game, and parks this Modloader worker thread
/// until the user closes the game manually.
pub(crate) fn hold_until_closed() -> ! {
    let message = "hf_extended_editor: Media/media.res was updated with the mod's .res Include \
        lines. The game is now INTENTIONALLY FROZEN, not crashed: close the game manually, then \
        launch it again so the engine parses the new media.";
    log::info!("{message}");
    {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "\n{message}\n");
        let _ = out.flush();
        let mut err = std::io::stderr();
        let _ = writeln!(err, "\n{message}\n");
        let _ = err.flush();
    }
    freeze_other_threads();
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_paths_are_normalized() {
        assert_eq!(
            normalize_include(".\\Modloader\\ext_ed\\ext_ed.res"),
            "modloader/ext_ed/ext_ed.res"
        );
    }
}
