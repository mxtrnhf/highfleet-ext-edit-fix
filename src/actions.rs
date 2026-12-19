//! MAIN TOOLS action buttons: NEW SHIP, CLEAR SHIPS and NEW PART.
//!
//! All three actions run on the game thread from `GUI_ClickFunc` and keep the extended editor's
//! world usable: ground bricks (`lnd_*`) and the editor's own GUI elements are never removed, while
//! stale creature links and leftover regular-editor ship bodies are cleaned up together.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::engine;
use crate::mem;

pub(crate) const NEW_SHIP_NAME: &[u8] = b"EXED_NEW_SHIP\0";
pub(crate) const CLEAR_SHIPS_NAME: &[u8] = b"EXED_CLEAR_SHIPS\0";
pub(crate) const NEW_PART_NAME: &[u8] = b"EXED_NEW_PART\0";
pub(crate) const SIMULATE_BATTLE_NAME: &[u8] = b"EXED_SIMULATE_BATTLE\0";

// Steam 1.163 addresses (image base 0x140000000).
const PHYSICS_BODY_ARRAY: usize = 0x1_43a3_3c90;
const PHYSICS_BODY_COUNT: usize = 0x1_43a5_1150;
const LEVEL_WORLD_PTR: usize = 0x1_47fc_6f88;
const CURSOR_BODY_GLOBAL: usize = 0x1_403c_0d40;
const TARGET_SCREEN_X: usize = 0x1_4807_5ce8;

const WORLD_CREATURE_LIST: usize = 0x1_43fa_a5d8;
const AI_CREATURE_LIST: usize = 0x1_43fa_a608;
const NEGATIVE_CREATURE_LIST: usize = 0x1_43fa_a5f0;
const POSITIVE_CREATURE_LIST: usize = 0x1_43fa_a638;
const NEUTRAL_CREATURE_LIST: usize = 0x1_43fa_a650;

const LINK_CLEAR_VECTOR: usize = 0x1_400c_2400;
const DTOR_GLOBAL_LINK_REGISTRY: usize = 0x1_4018_5e60;
const NATIVE_NEW: usize = 0x1_4033_4094;
const CREATURE_CTOR: usize = 0x1_4005_d390;
const CREATURE_LOAD_SLOT: usize = 0x88;
const CREATURE_ADD_COMBRIDGE: usize = 0x1_401b_10e0;
const CREATURE_CALCULATE_STATS: usize = 0x1_4007_fcf0;
const SET_POSITION: usize = 0x1_4005_20b0;
const HGE_GLOBAL: usize = 0x1_43a1_19e0;
const HGE_RAND_SLOT: usize = 0x108;
const TEXT_RIGHT_PAD_INTEGER: usize = 0x1_4026_92d0;
const RIGHT_PAD_ESCADRA_WITH_PARAM: usize = 0x1_4001_c250;
const STRING_TIDY: usize = 0x1_4000_6d70;

const ALL_PARTS_GLOBAL: usize = 0x1_43a1_39f0;
const ALL_PARTS_FIND_OID_SLOT: usize = 0xc8;
const COPY_OBJECT: usize = 0x1_401b_fd00;
const BODY_RELINK_SLOT: usize = 0x80;
const BODY_LOAD_SLOT: usize = 0x88;
const ASSIGN_RANDOM_ID: usize = 0x1_4028_0840;
const BODIES_REFRESH_EACH: usize = 0x1_4002_7f90;
const BODY_SET_ANGLE: usize = 0x1_4005_1850;
const NODE_ADD_CHILD_SLOT: usize = 0x50;

const NODE_STATE: usize = 0x48;
const BODY_NAME: usize = 0xc8;
const BODY_STATS_INDEX: usize = 0x188;
const BODY_OID: usize = 0x190;
const BODY_COUNT: usize = 0x7a8;
const BODY_IS_BLUEPRINT: usize = 0x7ad;
const CREATURE_ALIGNMENT: usize = 0xad4;
const CREATURE_BIO_SNAPSHOT: usize = 0x1948;
const CREATURE_SIZE: usize = 0x1a50;

/// `Node` name prefix and the trailing separator used by `Editor_CreateNewProfile`.
const PROFILE_NAME_PREFIX: &[u8] = b"PROFILE@\xe2\x84\x96";
const PROFILE_RANDOM_MAX: i32 = 1000;
const DUMMY_PART_OID: &[u8] = b"DUMMYPART_01";
const NEW_PART_PROTO_OIDS: [&std::ffi::CStr; 3] =
    [c"MDL_FERMA1X1_01", c"MDL_ARMOR1X1_01", c"MDL_FERMA2X2_01"];
/// Spawn point for the dummy part: near the origin, offset so it does not sit under a fresh
/// NEW SHIP bridge at (0,0).
const NEW_PART_SPAWN: (f32, f32) = (24.0, 0.0);

type KillFn = unsafe extern "C" fn(*mut u8);

/// Handles clicks on the three MAIN TOOLS action buttons.
pub(crate) fn handle_click(element: usize, button: u32) -> bool {
    let matched = catch_unwind(AssertUnwindSafe(|| {
        if engine::name_is(element, NEW_SHIP_NAME) {
            Some(Action::NewShip)
        } else if engine::name_is(element, CLEAR_SHIPS_NAME) {
            Some(Action::ClearShips)
        } else if engine::name_is(element, NEW_PART_NAME) {
            Some(Action::NewPart)
        } else if engine::name_is(element, SIMULATE_BATTLE_NAME) {
            Some(Action::SimulateBattle)
        } else {
            None
        }
    }))
    .unwrap_or(None);
    let Some(action) = matched else {
        return false;
    };
    if button != 1 {
        return true;
    }
    if let Action::ClearShips = action {
        if !crate::modal::open_clear_ships_confirm() {
            log::error!("hf_extended_editor: CLEAR SHIPS confirmation unavailable; action aborted");
        }
        return true;
    }
    let result = catch_unwind(AssertUnwindSafe(|| unsafe { run(action) }));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            log::error!("hf_extended_editor: {:?} failed: {error}", action);
        }
        Err(_) => log::error!("hf_extended_editor: {:?} action panicked", action),
    }
    true
}

/// Runs the confirmed CLEAR SHIPS action from the modal dialog, containing any panic.
pub(crate) fn run_clear_ships_safely() {
    let result = catch_unwind(AssertUnwindSafe(|| unsafe { clear_ships() }));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => log::error!("hf_extended_editor: ClearShips failed: {error}"),
        Err(_) => log::error!("hf_extended_editor: ClearShips action panicked"),
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    NewShip,
    ClearShips,
    NewPart,
    SimulateBattle,
}

unsafe fn run(action: Action) -> Result<(), String> {
    match action {
        Action::NewShip => unsafe { new_ship() },
        Action::ClearShips => unsafe { clear_ships() },
        Action::NewPart => unsafe { new_part() },
        Action::SimulateBattle => crate::battle::simulate(),
    }
}

/// Removes every non-GUI, non-ground body in the world and clears stray creature links so the
/// ship stats overlay disappears too.
unsafe fn clear_ships() -> Result<(), String> {
    let report = unsafe { clear_world_bodies() };
    log::info!(
        "hf_extended_editor: CLEAR SHIPS killed {} body(ies), kept {} ground body(ies), skipped {} GUI element(s) + cursor {}, body {:#x}; creature lists cleared",
        report.killed,
        report.kept_ground,
        report.skipped_gui,
        report.skipped_cursor,
        report.cursor_body,
    );
    Ok(())
}

#[derive(Default)]
struct ClearReport {
    killed: usize,
    kept_ground: usize,
    skipped_gui: usize,
    skipped_cursor: usize,
    cursor_body: usize,
}

/// Native `Editor_CreateNewProfile`-style cleanup of `somethingBodyArray_`, except `lnd_*` ground
/// bodies are preserved. Also clears the global creature lists (which the regular editor's RESET
/// path leaves alone) so a stale first-entry Link can never keep the stats overlay alive.
unsafe fn clear_world_bodies() -> ClearReport {
    let mut report = ClearReport::default();
    // Cancel any part currently held on the cursor before the body under it is killed, matching
    // the native held-part drop path.
    let drop_held: extern "C" fn(usize, u8) = std::mem::transmute(DTOR_GLOBAL_LINK_REGISTRY);
    drop_held(0, 0);
    // The mouse cursor is a world body at 0x1403c0d40 created by Gui_ShowCursor; native
    // Editor_CreateNewProfile skips it explicitly, otherwise the cursor dies and the editor
    // loses its mouse pointer / top-centre coordinate readout.
    let cursor_body = mem::pointer(CURSOR_BODY_GLOBAL);
    report.cursor_body = cursor_body;
    let count = mem::i32_or(PHYSICS_BODY_COUNT, 0).max(0) as usize;
    let mut bodies = Vec::with_capacity(count.min(4096));
    for index in 0..count.min(14999) {
        let body = mem::pointer(PHYSICS_BODY_ARRAY + index * std::mem::size_of::<usize>());
        if body != 0 && mem::readable(body, 0x200) {
            bodies.push(body);
        }
    }

    for body in bodies {
        if body == cursor_body {
            report.skipped_cursor += 1;
            continue;
        }
        let code = mem::u32_or(body + 0x28, 0);
        if (code & 0x4000f) == 0x4000f {
            report.skipped_gui += 1;
            continue;
        }
        if is_ground_body(body) {
            report.kept_ground += 1;
            continue;
        }
        let vtable = mem::pointer(body);
        let kill_address = if vtable != 0 {
            mem::pointer(vtable + 0x48)
        } else {
            0
        };
        if kill_address == 0 {
            log::warn!("hf_extended_editor: body {body:#x} has no kill virtual; skipped");
            continue;
        }
        let kill: KillFn = std::mem::transmute(kill_address);
        // SAFETY: body is a live non-GUI node from somethingBodyArray_; vtable+0x48 is its
        // queued-kill virtual (Body_Kill / Node kill).
        kill(body as *mut u8);
        report.killed += 1;
    }

    unsafe {
        clear_creature_lists();
        mem::write::<i32>(TARGET_SCREEN_X, 0);
    }
    crate::battle::clear_tracked_ships();
    report
}

/// Ground bricks generated by `generateCityLandscape` keep their `lnd_close_0N` oid; decorative
/// rocks also use `lnd_*`. Be generous and keep anything whose oid or name identifies ground.
fn is_ground_body(body: usize) -> bool {
    let oid = engine::read_escadra_bytes(body + BODY_OID).unwrap_or_default();
    if oid.starts_with(b"lnd_") {
        return true;
    }
    let name = engine::read_escadra_bytes(body + BODY_NAME).unwrap_or_default();
    name.starts_with(b"lnd_") || name == b"lnd_brick"
}

unsafe fn clear_creature_lists() {
    let clear: extern "C" fn(usize) = unsafe { std::mem::transmute(LINK_CLEAR_VECTOR) };
    // SAFETY: both are the game's global CVec<Link> headers.
    clear(WORLD_CREATURE_LIST);
    clear(AI_CREATURE_LIST);
    // Side lists are raw `CVec<Creature*>`; dropping their end pointers removes the stale
    // entries without freeing the backing storage.
    for header in [
        NEGATIVE_CREATURE_LIST,
        POSITIVE_CREATURE_LIST,
        NEUTRAL_CREATURE_LIST,
    ] {
        let begin = mem::pointer(header);
        if mem::readable(header + 8, 8) {
            unsafe { mem::write::<usize>(header + 8, begin) };
        }
    }
}

/// Replicates `Editor_CreateNewProfile` (`0x1400da620`): clears the world (keeping ground) and
/// creates a `PROFILE###` creature with its `MDL_COMBRIDGE_01` bridge at `(0,0)`, without
/// registering the creature in the battle world list (the regular-editor greeting has no stats
/// overlay either).
unsafe fn new_ship() -> Result<(), String> {
    let report = unsafe { clear_world_bodies() };
    let allocate: extern "C" fn(usize) -> *mut u8 = unsafe { std::mem::transmute(NATIVE_NEW) };
    let raw = allocate(CREATURE_SIZE);
    if raw.is_null() {
        return Err("could not allocate Creature".to_string());
    }
    let construct: extern "C" fn(*mut u8) -> *mut u8 =
        unsafe { std::mem::transmute(CREATURE_CTOR) };
    // SAFETY: raw is a fresh 0x1a50-byte allocation.
    let creature = construct(raw) as usize;
    if creature == 0 {
        return Err("Creature constructor returned null".to_string());
    }

    mem::write::<f32>(creature + CREATURE_ALIGNMENT, -1.0);
    engine::assign_escadra_bytes(creature + BODY_NAME, PROFILE_NAME_PREFIX);
    append_profile_number(creature)?;
    engine::assign_escadra_bytes(creature + CREATURE_BIO_SNAPSHOT, b"no_photo");
    let vtable = mem::pointer(creature);
    let load_address = mem::pointer(vtable + CREATURE_LOAD_SLOT);
    if load_address != 0 {
        let load: extern "C" fn(usize) = std::mem::transmute(load_address);
        load(creature);
    }
    let add_bridge: extern "C" fn(usize, usize) = std::mem::transmute(CREATURE_ADD_COMBRIDGE);
    add_bridge(creature, 0);

    let bridge = mem::pointer(creature + 0x88);
    if bridge != 0 {
        let world = mem::live_pointer(LEVEL_WORLD_PTR);
        if world != 0 {
            let world_vtable = mem::pointer(world);
            let add_address = mem::pointer(world_vtable + NODE_ADD_CHILD_SLOT);
            if add_address != 0 {
                let add: extern "C" fn(usize, usize, usize, usize) =
                    std::mem::transmute(add_address);
                add(world, bridge, 0, 0);
            }
        }
        let position = [0.0_f32, 0.0_f32];
        let set_position: extern "C" fn(usize, *const f32) = std::mem::transmute(SET_POSITION);
        set_position(bridge, position.as_ptr());
    } else {
        log::warn!("hf_extended_editor: NEW SHIP creature has no bridge master");
    }
    mem::write::<i32>(TARGET_SCREEN_X, 0);
    let calculate: extern "C" fn(usize, u8, u8) = std::mem::transmute(CREATURE_CALCULATE_STATS);
    calculate(creature, 0, 0);

    let bridge = mem::pointer(creature + 0x88);
    let oid = if bridge != 0 {
        engine::read_escadra_bytes(bridge + BODY_OID)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    } else {
        String::new()
    };
    log::info!(
        "hf_extended_editor: NEW SHIP created creature {creature:#x} with bridge {bridge:#x} oid='{oid}' at (0,0); cleared {} body(ies), kept {} ground, skipped {} GUI + cursor {} (body {:#x})",
        report.killed,
        report.kept_ground,
        report.skipped_gui,
        report.skipped_cursor,
        report.cursor_body,
    );
    Ok(())
}

/// Appends the random `Text_RightPadInteger` suffix to the `PROFILE` creature name exactly like
/// `Editor_CreateNewProfile`.
unsafe fn append_profile_number(creature: usize) -> Result<(), String> {
    #[repr(C, align(8))]
    struct NameBuffer([u8; 0x20]);
    let mut buffer = NameBuffer([0; 0x20]);
    let hge = mem::pointer(HGE_GLOBAL);
    if hge == 0 {
        return Err("HGE global is null".to_string());
    }
    let hge_vtable = mem::pointer(hge);
    let rand_address = mem::pointer(hge_vtable + HGE_RAND_SLOT);
    if rand_address == 0 {
        return Err("HGE rand slot is null".to_string());
    }
    let rand: extern "C" fn(*mut u8, i32, i32) -> i32 = std::mem::transmute(rand_address);
    // SAFETY: same call Editor_CreateNewProfile makes for its random profile number.
    let number = rand(hge as *mut u8, 0, PROFILE_RANDOM_MAX);
    let pad: extern "C" fn(*mut u8, i32) -> *mut u8 = std::mem::transmute(TEXT_RIGHT_PAD_INTEGER);
    // SAFETY: buffer is a zeroed EscadraName-sized stack object.
    let padded = pad(buffer.0.as_mut_ptr(), number);
    let tidy: extern "C" fn(*mut u8) = std::mem::transmute(STRING_TIDY);
    let source = if padded.is_null() {
        buffer.0.as_mut_ptr()
    } else {
        padded
    };
    let length = mem::u64_or(source as usize + 0x10, 0) as usize;
    if length > 1 << 20 {
        tidy(buffer.0.as_mut_ptr());
        return Err("profile number string is too long".to_string());
    }
    let capacity = mem::u64_or(source as usize + 0x18, 0) as usize;
    let text_pointer = if capacity < 16 {
        source as usize
    } else {
        mem::pointer(source as usize)
    };
    if text_pointer != 0 && length > 0 && !mem::readable(text_pointer, length) {
        tidy(buffer.0.as_mut_ptr());
        return Err("profile number string is unreadable".to_string());
    }
    let append: extern "C" fn(usize, *const u8, usize) -> usize =
        std::mem::transmute(RIGHT_PAD_ESCADRA_WITH_PARAM);
    // SAFETY: creature+0xc8 is the live EscadraName; source points at the padded number bytes.
    append(creature + BODY_NAME, text_pointer as *const u8, length);
    tidy(buffer.0.as_mut_ptr());
    Ok(())
}

/// Creates a dummy world part cloned from a plain library prototype: oid/name `DUMMYPART_01`,
/// unknown Stats link (`part_index = -1`). The user will supply its real stats later; editing a
/// property in PROPERTIES makes `stats.rs` create the new `OL.seria` Stats record for it.
unsafe fn new_part() -> Result<(), String> {
    let library = mem::live_pointer(ALL_PARTS_GLOBAL);
    if library == 0 {
        return Err("ALL_PARTS library is null".to_string());
    }
    let library_vtable = mem::pointer(library);
    let find_address = mem::pointer(library_vtable + ALL_PARTS_FIND_OID_SLOT);
    if find_address == 0 {
        return Err("ALL_PARTS lookup virtual is null".to_string());
    }
    let find: extern "C" fn(usize, *const std::ffi::c_char) -> usize =
        unsafe { std::mem::transmute(find_address) };
    let mut prototype = 0usize;
    let mut prototype_oid = "<none>";
    for oid in NEW_PART_PROTO_OIDS {
        // SAFETY: oid is a static NUL-terminated C string.
        let found = find(library, oid.as_ptr());
        if found != 0 {
            prototype = found;
            prototype_oid = oid.to_str().unwrap_or("<unknown>");
            break;
        }
    }
    if prototype == 0 {
        return Err("none of the dummy part prototype oids exist in ALL_PARTS".to_string());
    }

    let copy_object: extern "C" fn(usize) -> usize = std::mem::transmute(COPY_OBJECT);
    // SAFETY: prototype is a live Body from the shared parts library.
    let copy = copy_object(prototype);
    if copy == 0 {
        return Err("CopyObject returned null".to_string());
    }

    unsafe {
        let vtable = mem::pointer(copy);
        let relink_address = mem::pointer(vtable + BODY_RELINK_SLOT);
        if relink_address != 0 {
            let relink: extern "C" fn(usize, usize) -> bool = std::mem::transmute(relink_address);
            relink(copy, 0);
        }
        let assign: extern "C" fn(usize, u8) = std::mem::transmute(ASSIGN_RANDOM_ID);
        assign(copy, 1);
        let refresh: extern "C" fn(usize) = std::mem::transmute(BODIES_REFRESH_EACH);
        refresh(copy);
        let load_address = mem::pointer(vtable + BODY_LOAD_SLOT);
        if load_address != 0 {
            let load: extern "C" fn(usize) = std::mem::transmute(load_address);
            load(copy);
        }
        mem::write::<i32>(copy + BODY_COUNT, 1);
        let set_angle: extern "C" fn(usize, f32) = std::mem::transmute(BODY_SET_ANGLE);
        set_angle(copy, 0.0);
        mem::write::<u8>(copy + BODY_IS_BLUEPRINT, 0);

        engine::assign_escadra_bytes(copy + BODY_OID, DUMMY_PART_OID);
        engine::assign_escadra_bytes(copy + BODY_NAME, DUMMY_PART_OID);
        mem::write::<i32>(copy + BODY_STATS_INDEX, -1);

        let world = mem::live_pointer(LEVEL_WORLD_PTR);
        if world == 0 {
            return Err("Level_m_world is null".to_string());
        }
        let world_vtable = mem::pointer(world);
        let add_address = mem::pointer(world_vtable + NODE_ADD_CHILD_SLOT);
        if add_address == 0 {
            return Err("Level_m_world add-child virtual is null".to_string());
        }
        let add: extern "C" fn(usize, usize, usize, usize) = std::mem::transmute(add_address);
        add(world, copy, 0, 0);
        let position = [NEW_PART_SPAWN.0, NEW_PART_SPAWN.1];
        let set_position: extern "C" fn(usize, *const f32) = std::mem::transmute(SET_POSITION);
        set_position(copy, position.as_ptr());
    }

    let state = mem::i32_or(copy + NODE_STATE, -1);
    log::info!(
        "hf_extended_editor: NEW PART cloned prototype '{prototype_oid}' {prototype:#x} -> body {copy:#x} oid='DUMMYPART_01' at ({:.1},{:.1}) state={state}",
        NEW_PART_SPAWN.0,
        NEW_PART_SPAWN.1,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_ids_cover_close_and_rock_parts() {
        assert!(b"lnd_close_01".starts_with(b"lnd_"));
        assert!(b"lnd_close_06".starts_with(b"lnd_"));
        assert!(b"lnd_rock_03".starts_with(b"lnd_"));
        assert!(!b"MDL_FERMA1X1_01".starts_with(b"lnd_"));
    }

    #[test]
    fn dummy_part_oid_is_the_requested_placeholder() {
        assert_eq!(DUMMY_PART_OID, b"DUMMYPART_01");
        assert_eq!(PROFILE_NAME_PREFIX, &b"PROFILE@\xe2\x84\x96"[..]);
    }

    #[test]
    fn action_button_names_are_nul_terminated() {
        assert_eq!(NEW_SHIP_NAME.last(), Some(&0));
        assert_eq!(CLEAR_SHIPS_NAME.last(), Some(&0));
        assert_eq!(NEW_PART_NAME.last(), Some(&0));
        assert_eq!(SIMULATE_BATTLE_NAME.last(), Some(&0));
    }
}
