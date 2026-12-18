//! Standalone `Media/media.res` Include loader for `Modloader/assets`.
//!
//! Portions adapted from `hf_manual` v0.1.0 (MIT, Copyright (c) 2026 Duumvir-hf).
//!
//! Scans only `<game>/Modloader/assets` recursively for `*.res` files and appends any missing
//! `Include <relative path>` line once to `<game>/Media/media.res` (backing it up first); the game
//! must then be closed and relaunched because the engine only reads `media.res` during startup.
//! The first launch intentionally freezes every other game thread and prints a notice until the
//! user closes the game manually.

highfleet_mod_api::export_logger!();

use std::collections::BTreeSet;
use std::ffi::{c_char, CStr};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const ASSET_DIR: &str = "Modloader/assets";
const MAX_ASSET_DEPTH: u8 = 16;
const BACKUP_NAME: &str = "media.res.before-assets";

#[no_mangle]
unsafe extern "C" fn version(version: *const c_char) -> bool {
    // SAFETY: Modloader supplies a NUL-terminated version string.
    !version.is_null() && CStr::from_ptr(version).to_bytes() == b"Steam 1.163"
}

#[no_mangle]
extern "C" fn init() -> bool {
    match ensure_media_includes() {
        Ok(true) => hold_until_closed(),
        Ok(false) => {}
        Err(error) => log::warn!("hf_media_loader: media.res protocol skipped: {error}"),
    }
    true
}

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

/// Relative `Modloader/assets/...` paths of every `.res` file under the shared assets folder.
fn asset_res_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_res_files(&root.join(ASSET_DIR), MAX_ASSET_DEPTH, root, &mut files);
    files.sort();
    files.dedup();
    files
}

/// Appends missing `Include` lines for `Modloader/assets` `.res` files to `Media/media.res`.
/// Returns `Ok(true)` when the file was modified; the caller must freeze until the game is closed.
fn ensure_media_includes() -> Result<bool, String> {
    let root = game_root().ok_or_else(|| "cannot determine the game root".to_string())?;
    ensure_media_includes_at(&root)
}

fn ensure_media_includes_at(root: &Path) -> Result<bool, String> {
    let includes = asset_res_files(root);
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
        log::info!("hf_media_loader: media.res: appended Include {line}");
    }
    Ok(true)
}

/// Suspends every thread of this process except the current Modloader worker thread.
fn freeze_other_threads() {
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
        log::warn!("hf_media_loader: could not snapshot threads for the intentional freeze");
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
    log::info!("hf_media_loader: intentional freeze suspended {suspended} game thread(s)");
}

/// Prints the intentional-freeze notice, freezes the game, and parks this Modloader worker thread
/// until the user closes the game manually.
fn hold_until_closed() -> ! {
    let message = "hf_media_loader: Media/media.res was updated with Modloader/assets .res \
        Include lines. The game is now INTENTIONALLY FROZEN, not crashed: close the game \
        manually, then launch it again so the engine parses the new media.";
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

    fn temp_root(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "hf_media_loader_{name}_{}_{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temp root");
        root
    }

    #[test]
    fn include_paths_are_normalized() {
        assert_eq!(
            normalize_include(".\\Modloader\\assets\\ext_ed.res"),
            "modloader/assets/ext_ed.res"
        );
    }

    #[test]
    fn scans_only_modloader_assets_recursively() {
        let root = temp_root("scan");
        let write = |relative: &str| {
            let path = root.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent");
            }
            fs::write(path, b"res").expect("write placeholder");
        };
        write("Modloader/assets/exted.res");
        write("Modloader/assets/nested/extra.RES");
        write("Modloader/assets/notes.txt");
        write("Modloader/ext_ed/exted.res");
        write("Modloader/hf_extended_editor/legacy.res");
        write("Modloader/manual/Testmodule.res");
        write("Modloader/assets_other/ignored.res");

        let mut found = asset_res_files(&root);
        found.sort();
        assert_eq!(
            found,
            vec![
                "Modloader/assets/exted.res".to_string(),
                "Modloader/assets/nested/extra.RES".to_string(),
            ]
        );
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn appends_missing_assets_includes_once_and_backs_up() {
        let root = temp_root("append");
        fs::create_dir_all(root.join("Modloader/assets")).expect("create assets");
        fs::create_dir_all(root.join("Modloader/ext_ed")).expect("create old assets");
        fs::create_dir_all(root.join("Media")).expect("create media dir");
        fs::write(root.join("Modloader/assets/exted.res"), b"assets").expect("write assets res");
        fs::write(root.join("Modloader/ext_ed/old.res"), b"old").expect("write old res");
        let original = b"Include Media/Fnt/fonts.res\r\nInclude Modloader/ext_ed/old.res";
        fs::write(root.join("Media/media.res"), original).expect("write media.res");

        assert!(ensure_media_includes_at(&root).expect("first include pass updates"));
        let updated = fs::read(root.join("Media/media.res")).expect("read media.res");
        let text = String::from_utf8(updated).expect("utf8 media.res");
        assert_eq!(
            text.matches("Include Modloader/assets/exted.res").count(),
            1
        );
        assert!(text.contains("Include Modloader/ext_ed/old.res"));
        assert!(text.ends_with("Include Modloader/assets/exted.res\r\n"));
        assert_eq!(
            fs::read(root.join("Media/media.res.before-assets")).expect("read backup"),
            original
        );
        assert!(!ensure_media_includes_at(&root).expect("second include pass is a no-op"));
        fs::remove_dir_all(&root).ok();
    }
}
