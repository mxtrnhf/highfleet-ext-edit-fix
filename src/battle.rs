//! Simulated battle between all ships loaded in the extended editor.
//!
//! In 1.151 the native extended-editor ESC exit called `City_EnterShipworks` while the editor was
//! still in extended (`constructor_mode == 0`) mode. That took the campaign/shipworks branch:
//! `Shipworks_CloseScreen` closed the editor UI and cleared `IsInEditor`, then the next update of
//! the extended-editor level script queued `City.seria`. The loaded editor ships, which are live
//! `Creature` nodes inside the level world, then fell into the town scene and were driven by the
//! normal AI/physics tasks.
//!
//! This module reproduces that path behind an explicit MAIN TOOLS button while protecting the
//! active campaign profile. `Saves/Profile_1/profile.seria` is backed up before the native exit
//! flow runs and restored when the town is left, when the title screen returns, or on the next
//! launch if the process ended inside the town.

use std::ffi::{c_char, CStr, CString};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

use crate::engine;
use crate::mem;

pub(crate) const PROFILE_SAVE: &str = "Saves/Profile_1/profile.seria";
pub(crate) const BACKUP_SAVE: &str = "Saves/Profile_1/profile.seria.hf_exted_bak";
const RESTORE_TMP_SUFFIX: &str = ".hf_exted_restore_tmp";

/// Native `City_EnterShipworks` (`0x140211220` in Steam 1.163).
const CITY_ENTER_SHIPWORKS: usize = 0x1_4021_1220;
/// Native `Volume_LoadAndRecenter` (`0x140225c00` in Steam 1.163).
const VOLUME_LOAD_AND_RECENTER: usize = 0x1_4022_5c00;
/// `CVec<Link>` headers for creatures currently in the world and in the AI list.
const WORLD_CREATURE_LIST: usize = 0x1_43fa_a5d8;
const AI_CREATURE_LIST: usize = 0x1_43fa_a608;
const PHYSICS_BODY_COUNT: usize = 0x1_43a5_1150;
const CREATURE_POSITION_X: usize = 0x128;
const CREATURE_POSITION_Y: usize = 0x12c;

#[derive(Clone)]
struct ShipRecord {
    path: String,
    x: f32,
    y: f32,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static TRACKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static LOADED_SHIPS: Mutex<Vec<ShipRecord>> = Mutex::new(Vec::new());

/// True while the simulated town battle owns the session/profile.
pub(crate) fn active() -> bool {
    ACTIVE.load(Relaxed)
}

/// Keep `Libraries/parts.seria` on the atomic backup path even though the editor session
/// profile is parked during the battle flow.
pub(crate) fn protects_library() -> bool {
    active()
}

fn profile_paths() -> (PathBuf, PathBuf) {
    (PathBuf::from(PROFILE_SAVE), PathBuf::from(BACKUP_SAVE))
}

fn temp_restore_path(profile: &Path) -> PathBuf {
    let mut name = profile.as_os_str().to_os_string();
    name.push(RESTORE_TMP_SUFFIX);
    PathBuf::from(name)
}

fn sync_file(path: &Path) -> Result<(), String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| format!("cannot open {} for sync: {error}", path.display()))?;
    file.sync_all()
        .map_err(|error| format!("cannot sync {}: {error}", path.display()))
}

/// Copy `backup` over `profile` through a same-directory temp file and rename.
fn restore_from_backup_to(profile: &Path, backup: &Path) -> Result<(), String> {
    let temp = temp_restore_path(profile);
    if let Some(parent) = profile.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    fs::copy(backup, &temp).map_err(|error| {
        format!(
            "cannot copy backup {} to {}: {error}",
            backup.display(),
            temp.display()
        )
    })?;
    sync_file(&temp)?;
    fs::rename(&temp, profile).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!(
            "cannot replace {} with {}: {error}",
            profile.display(),
            temp.display()
        )
    })?;
    Ok(())
}

/// Before triggering: keep the pre-battle profile in `backup`. If a backup already exists
/// (a previous battle ended without a restore), the backup is known good, so recover `profile`
/// from it first instead of overwriting it with possibly corrupted data.
fn backup_profile_in(profile: &Path, backup: &Path) -> Result<bool, String> {
    if !profile.is_file() {
        return Err(format!("profile save {} does not exist", profile.display()));
    }
    if backup.is_file() {
        restore_from_backup_to(profile, backup)?;
        sync_file(backup)?;
        log::warn!(
            "hf_extended_editor: stale battle backup {} found; restored {} from it before reusing it",
            backup.display(),
            profile.display()
        );
        return Ok(false);
    }
    if let Some(parent) = backup.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    fs::copy(profile, backup).map_err(|error| {
        format!(
            "cannot back up {} to {}: {error}",
            profile.display(),
            backup.display()
        )
    })?;
    sync_file(backup)?;
    let length = fs::metadata(backup)
        .map_err(|error| format!("cannot stat {}: {error}", backup.display()))?
        .len();
    log::info!(
        "hf_extended_editor: backed up {} -> {} ({length} bytes)",
        profile.display(),
        backup.display()
    );
    Ok(true)
}

/// Restore `profile` from `backup` and remove the backup after a successful restore.
/// Returns whether a backup existed.
fn restore_if_backup_in(profile: &Path, backup: &Path) -> Result<bool, String> {
    if !backup.is_file() {
        return Ok(false);
    }
    restore_from_backup_to(profile, backup)?;
    let length = fs::metadata(profile)
        .map_err(|error| format!("cannot stat {}: {error}", profile.display()))?
        .len();
    fs::remove_file(backup).map_err(|error| {
        format!(
            "restored {} but could not remove backup {}: {error}",
            profile.display(),
            backup.display()
        )
    })?;
    log::info!(
        "hf_extended_editor: restored {} from backup ({length} bytes); backup removed",
        profile.display()
    );
    Ok(true)
}

/// Recover a leftover battle backup on game launch, before any profile is loaded.
pub(crate) fn recover_on_launch() {
    let (profile, backup) = profile_paths();
    match restore_if_backup_in(&profile, &backup) {
        Ok(true) => log::warn!(
            "hf_extended_editor: found leftover battle backup; profile save restored on launch"
        ),
        Ok(false) => {}
        Err(error) => {
            log::error!("hf_extended_editor: launch battle-backup recovery failed: {error}")
        }
    }
}

fn link_vec_count(header: usize) -> usize {
    if !mem::readable(header, 16) {
        return 0;
    }
    let begin = mem::pointer(header);
    let end = mem::pointer(header + 8);
    if end < begin {
        return 0;
    }
    (end - begin) / 0x18
}

fn collect_creatures(header: usize) -> Vec<usize> {
    let count = link_vec_count(header).min(2048);
    let begin = mem::pointer(header);
    if begin == 0 {
        return Vec::new();
    }
    let mut creatures = Vec::with_capacity(count);
    for index in 0..count {
        let link = begin + index * 0x18;
        if !mem::readable(link, 0x10) {
            break;
        }
        let creature = mem::pointer(link + 8);
        if creature != 0 {
            creatures.push(creature);
        }
    }
    creatures
}

fn readable_position(creature: usize) -> Option<(f32, f32)> {
    if !mem::readable(creature + CREATURE_POSITION_Y + 4, 4) {
        return None;
    }
    let x = f32::from_bits(mem::u32_or(creature + CREATURE_POSITION_X, 0));
    let y = f32::from_bits(mem::u32_or(creature + CREATURE_POSITION_Y, 0));
    Some((x, y))
}

fn log_state(label: &str) {
    let world = collect_creatures(WORLD_CREATURE_LIST);
    let ai = collect_creatures(AI_CREATURE_LIST);
    let bodies = mem::i32_or(PHYSICS_BODY_COUNT, 0).max(0);
    log::info!(
        "hf_extended_editor: battle[{label}] world_creatures={} ai_creatures={} physics_bodies={} tracked={}",
        world.len(),
        ai.len(),
        bodies,
        TRACKED.lock().map(|items| items.len()).unwrap_or(0),
    );
    let tracked = match TRACKED.lock() {
        Ok(items) => items.clone(),
        Err(_) => Vec::new(),
    };
    if tracked.is_empty() {
        return;
    }
    let ai_contains = |creature: usize| ai.iter().any(|item| *item == creature);
    let world_contains = |creature: usize| world.iter().any(|item| *item == creature);
    for (index, creature) in tracked.iter().take(8).enumerate() {
        let readable = mem::readable(*creature, 0x140);
        let position = readable_position(*creature);
        log::info!(
            "hf_extended_editor: battle[{label}] ship[{index}] {:#x} readable={} in_world={} in_ai={} pos={:?}",
            creature,
            readable,
            world_contains(*creature),
            ai_contains(*creature),
            position,
        );
    }
}

/// Entry hook for `Volume_LoadAndRecenter`: remembers each ship design loaded from SAVE/LOAD
/// during an editor session together with the recenter target, so the town can respawn the same
/// ships after `City.seria` replaces the editor world.
pub(crate) extern "C" fn on_volume_load(path: *const c_char, target_bits: u64) {
    if !crate::session_active() || active() || path.is_null() {
        return;
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let path_text = CStr::from_ptr(path).to_string_lossy().into_owned();
        if path_text.is_empty() || path_text.len() > 1024 {
            return;
        }
        let mut x = f32::from_bits((target_bits & 0xffff_ffff) as u32);
        let mut y = f32::from_bits((target_bits >> 32) as u32);
        if !x.is_finite() || x.abs() > 1.0e6 {
            x = 0.0;
        }
        if !y.is_finite() || y.abs() > 1.0e6 {
            y = 0.0;
        }
        let count = match LOADED_SHIPS.lock() {
            Ok(mut ships) => {
                ships.push(ShipRecord {
                    path: path_text.clone(),
                    x,
                    y,
                });
                ships.len()
            }
            Err(_) => 0,
        };
        log::info!(
            "hf_extended_editor: tracked loaded ship '{path_text}' at ({x:.1},{y:.1}); loaded ship count={count}"
        );
    }));
    if result.is_err() {
        log::error!("hf_extended_editor: ship-load tracking panicked");
    }
}

pub(crate) fn clear_tracked_ships() {
    if let Ok(mut ships) = LOADED_SHIPS.lock() {
        ships.clear();
    }
}

/// Starts the simulated battle: backs up Profile 1, parks the transient editor profile so the
/// native path sees the real campaign profile, and runs `City_EnterShipworks` with the editor
/// still in extended mode. The extended-editor level script then queues `City.seria` natively.
pub(crate) fn simulate() -> Result<(), String> {
    if active() {
        return Err("battle simulation is already active".to_string());
    }
    if !crate::session_active() {
        return Err("extended editor session is not active".to_string());
    }
    let (profile, backup) = profile_paths();
    backup_profile_in(&profile, &backup)?;
    TRACKED
        .lock()
        .map(|mut items| {
            *items = collect_creatures(AI_CREATURE_LIST);
        })
        .ok();
    log_state("trigger");
    let world_creatures = collect_creatures(WORLD_CREATURE_LIST).len();
    let ai_creatures = collect_creatures(AI_CREATURE_LIST).len();
    if !crate::park_profile_for_battle() {
        let _ = restore_if_backup_in(&profile, &backup);
        return Err("no active editor profile to park".to_string());
    }
    ACTIVE.store(true, Relaxed);
    log::info!(
        "hf_extended_editor: SIMULATE BATTLE starting native extended-editor exit flow (profile_1 backed up; world creatures={world_creatures}, ai creatures={ai_creatures})"
    );
    let enter_shipworks: unsafe extern "C" fn() =
        unsafe { std::mem::transmute(CITY_ENTER_SHIPWORKS) };
    // SAFETY: game thread, live editor level; the mod hooks are bypassed because the session
    // profile is parked, so `exit_editor` returns false and `City_EnterShipworks` runs natively.
    unsafe {
        enter_shipworks();
    }
    log::info!(
        "hf_extended_editor: SIMULATE BATTLE native City_EnterShipworks returned; waiting for editor script to queue City.seria"
    );
    Ok(())
}

/// Called from the level-load hook before the new level is installed. When the town is left
/// (any level other than `City.seria` is requested), restore the backed-up profile.
pub(crate) fn on_level_load() {
    if !active() {
        return;
    }
    let pending = engine::read_escadra_bytes(crate::PENDING_LEVEL).unwrap_or_default();
    let pending_text = String::from_utf8_lossy(&pending);
    log::info!(
        "hf_extended_editor: battle level load pending='{}'",
        pending_text
    );
    log_state("level-load");
    if pending.as_slice() != b"City.seria" {
        restore_and_finish(&format!("left town for '{}'", pending_text));
    }
}

/// Called after the native level-load call inside `App_ReloadSeria`. Once `City.seria` is in
/// place, reload the ships that were loaded in the editor into the town world at their captured
/// positions (spreading exact overlaps) so the town scene has the same ships to simulate.
pub(crate) fn on_level_loaded() {
    if !active() {
        return;
    }
    let pending = engine::read_escadra_bytes(crate::PENDING_LEVEL).unwrap_or_default();
    if pending.as_slice() != b"City.seria" {
        return;
    }
    log_state("city-load-post");
    respawn_town_ships();
}

fn respawn_town_ships() {
    let records = match LOADED_SHIPS.lock() {
        Ok(ships) => ships.clone(),
        Err(_) => Vec::new(),
    };
    if records.is_empty() {
        log::warn!(
            "hf_extended_editor: SIMULATE BATTLE found no tracked loaded ships; town has no respawned editor ships"
        );
        return;
    }
    let volume_load: unsafe extern "C" fn(*const c_char, u64, usize, usize) -> u8 =
        unsafe { std::mem::transmute(VOLUME_LOAD_AND_RECENTER) };
    let mut placed: Vec<(f32, f32)> = Vec::new();
    let mut ok_count = 0usize;
    for record in &records {
        let mut x = record.x;
        let mut y = record.y;
        let mut attempt = 0usize;
        while placed
            .iter()
            .any(|(px, py)| (x - *px).abs() < 80.0 && (y - *py).abs() < 80.0)
        {
            attempt += 1;
            let slot = ((attempt + 1) / 2) as f32;
            let sign = if attempt % 2 == 1 { 1.0 } else { -1.0 };
            x = record.x + sign * slot * 320.0;
        }
        let Ok(c_path) = CString::new(record.path.as_str()) else {
            log::warn!(
                "hf_extended_editor: could not respawn ship '{}': path has NUL",
                record.path
            );
            continue;
        };
        let bits = (x.to_bits() as u64) | ((y.to_bits() as u64) << 32);
        // SAFETY: game thread during App_ReloadSeria after the new level was parsed; the path is
        // a live NUL-terminated C string and the target Vec2 bits match the native RDX argument.
        let ok = unsafe { volume_load(c_path.as_ptr(), bits, 0, 0) };
        log::info!(
            "hf_extended_editor: respawn ship '{}' at ({x:.1},{y:.1}) -> ok={ok}",
            record.path
        );
        if ok != 0 {
            placed.push((x, y));
            ok_count += 1;
        }
    }
    log::info!(
        "hf_extended_editor: SIMULATE BATTLE respawned {ok_count}/{} tracked ship(s) in town",
        records.len()
    );
    log_state("town-respawn");
}

/// Called from `finish_title_menu`: if a battle is active (or a stale backup exists), restore the
/// profile save and release the parked editor profile.
pub(crate) fn on_title_menu() {
    let (profile, backup) = profile_paths();
    if active() {
        restore_and_finish("title menu");
        return;
    }
    if backup.is_file() {
        match restore_if_backup_in(&profile, &backup) {
            Ok(true) => {
                log::warn!("hf_extended_editor: restored leftover battle backup on title menu");
                crate::release_battle_profile();
            }
            Ok(false) => {}
            Err(error) => {
                log::error!("hf_extended_editor: title battle-backup restore failed: {error}")
            }
        }
    }
}

fn restore_and_finish(reason: &str) {
    let (profile, backup) = profile_paths();
    match restore_if_backup_in(&profile, &backup) {
        Ok(_) => {
            ACTIVE.store(false, Relaxed);
            crate::release_battle_profile();
            if let Ok(mut items) = TRACKED.lock() {
                items.clear();
            }
            log::info!("hf_extended_editor: SIMULATE BATTLE finished ({reason}); profile restored");
        }
        Err(error) => {
            log::error!(
                "hf_extended_editor: SIMULATE BATTLE restore failed ({reason}): {error}; backup kept for retry"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir() -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "hf_exted_battle_test_{}_{}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn backup_then_restore_round_trips_profile_bytes() {
        let dir = temp_dir();
        let profile = dir.join("profile.seria");
        let backup = dir.join("profile.seria.hf_exted_bak");
        fs::write(&profile, b"original-save-data").unwrap();

        assert!(backup_profile_in(&profile, &backup).unwrap());
        assert_eq!(fs::read(&backup).unwrap(), b"original-save-data");

        fs::write(&profile, b"corrupted-town-save").unwrap();
        assert!(restore_if_backup_in(&profile, &backup).unwrap());
        assert_eq!(fs::read(&profile).unwrap(), b"original-save-data");
        assert!(!backup.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_backup_recovers_before_reuse_without_overwriting_backup() {
        let dir = temp_dir();
        let profile = dir.join("profile.seria");
        let backup = dir.join("profile.seria.hf_exted_bak");
        fs::write(&profile, b"bad-current").unwrap();
        fs::write(&backup, b"good-original").unwrap();

        assert!(!backup_profile_in(&profile, &backup).unwrap());
        assert_eq!(fs::read(&profile).unwrap(), b"good-original");
        assert_eq!(fs::read(&backup).unwrap(), b"good-original");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_requires_existing_profile_and_restore_is_noop_without_backup() {
        let dir = temp_dir();
        let profile = dir.join("missing.seria");
        let backup = dir.join("missing.seria.hf_exted_bak");

        assert!(backup_profile_in(&profile, &backup).is_err());
        assert!(!restore_if_backup_in(&profile, &backup).unwrap());
        assert!(!profile.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
