//! OL.seria (`Stats`) editing from the extended editor PROPERTIES panel.
//!
//! The native commit routine (`0x14015a600`) only writes `Body` fields. The panel also displays
//! `Stats` record fields through `setupPropsSecondaryMapModes`; those edits were dropped because
//! the commit routine has no branch for them. This module wraps the single call to that routine
//! and applies the `Stats` fields to the live table. The table is serialized to `Libraries/OL.seria`
//! only when leaving the editor, with a temporary file and a backup of the previous file.

use std::ffi::{c_char, CStr};
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::engine;
use crate::mem;

const GET_STATS: usize = 0x1_4028_1e00;
const GET_PART_INDEX: usize = 0x1_4028_1cc0;
const BUILD_STATS_NAME_MAP: usize = 0x1_4028_1fa0;
const STATS_COPY_CONSTRUCTOR: usize = 0x1_4028_15d0;
const STATS_DEFAULT_CONSTRUCTOR: usize = 0x1_4028_1660;
const STATS_ALLOCATE: usize = 0x1_4033_4094;
const VECTOR_STRIDE8_INSERT: usize = 0x1_4028_7b20;
const STAT_LIST_VECTOR: usize = 0x1_43a_33bf0;
const SELECTED_BODIES: usize = 0x1_400d_b090;
const COMMIT_PROPERTY_EDIT: usize = 0x1_4015_a600;
const OBJECTS_LIBRARY: usize = 0x1_43a_1c428;
const SERIALIZE_TO_FILE: usize = 0x1_4024_e3e0;

/// `Body::part_index`, the bounds-checked index into the `Stats*` table.
const BODY_STATS_INDEX: usize = 0x188;
/// `Body::oid` (`EscadraName`).
const BODY_OID: usize = 0x190;
/// `Stats` allocation size and `m_oid` (`EscadraName`) offset.
const STATS_SIZE: usize = 0x188;
const STATS_OID: usize = 0x48;
/// `Stats.m_resources` vector (`begin`, `end`).
const STATS_RESOURCES_BEGIN: usize = 0x98;
const STATS_RESOURCES_END: usize = 0xa0;

const GUI_CODE_MASK_OFFSET: usize = 0x28;
const GUI_CODE_MASK: u32 = 0x4000f;
const GUI_NORM_VALUE_SLOT: usize = 0x2f8;
/// `GUI` list selection index read by the native `ED_PROP_RESOURCE` display branch.
const GUI_LIST_SELECTED: usize = 0xee8;
const SELECTION_STRIDE: usize = 0x18;
const SELECTION_BODY: usize = 0x8;

const OL_PATH: &str = "Libraries/OL.seria";
const OL_TMP_PATH: &str = "Libraries/OL.seria.exted_tmp";
const OL_TMP_PATH_C: &CStr = c"Libraries/OL.seria.exted_tmp";
const OL_BACKUP_PATH: &str = "Libraries/OL.seria.exted.bak";

static DIRTY: AtomicBool = AtomicBool::new(false);

/// One PROPERTIES field that lives in the `Stats` record rather than on the `Body`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatsField {
    Price,
    Resource,
    BurnIgnite,
    BurnHeat,
    Armor,
    FuelNeed,
    Power,
    PowerNeed,
    PowerPriority,
    AmmoBox,
    AmmoBoxNeed,
    AmmoBoxPriority,
    Thrust,
    At,
    LegForce,
    Rotation,
    WeaponType,
    WeaponAmmo,
    WeaponLoad,
    WeaponReload,
    WeaponRate,
}

impl StatsField {
    /// Maps a GUI identifier to the `Stats` field it edits.
    fn from_identifier(identifier: &str) -> Option<Self> {
        Some(match identifier {
            "ED_PROP_PRICE" => Self::Price,
            "ED_PROP_RESOURCE" => Self::Resource,
            "ED_PROP_BURN_TEMP" => Self::BurnIgnite,
            "ED_PROP_BURN_GEN" => Self::BurnHeat,
            "ED_PROP_ARMOR" => Self::Armor,
            "ED_PROP_FUEL_NEED" => Self::FuelNeed,
            "ED_PROP_POWER" => Self::Power,
            "ED_PROP_POWER_NEED" => Self::PowerNeed,
            "ED_PROP_POWER_PRIORITY" => Self::PowerPriority,
            "ED_PROP_AMMOBOX" => Self::AmmoBox,
            "ED_PROP_AMMOBOX_NEED" => Self::AmmoBoxNeed,
            "ED_PROP_AMMOBOX_PRI" => Self::AmmoBoxPriority,
            "ED_PROP_THRUST" => Self::Thrust,
            "ED_PROP_AT" => Self::At,
            "ED_PROP_LEGFORCE" => Self::LegForce,
            "ED_PROP_ROTATION" => Self::Rotation,
            "ED_PROP_WEAPON_TYPE" => Self::WeaponType,
            "ED_PROP_WEAPON_AMMO" => Self::WeaponAmmo,
            "ED_PROP_WEAPON_LOAD" => Self::WeaponLoad,
            "ED_PROP_WEAPON_RELOAD" => Self::WeaponReload,
            "ED_PROP_WEAPON_RATE" => Self::WeaponRate,
            _ => return None,
        })
    }

    fn identifier(self) -> &'static str {
        match self {
            Self::Price => "ED_PROP_PRICE",
            Self::Resource => "ED_PROP_RESOURCE",
            Self::BurnIgnite => "ED_PROP_BURN_TEMP",
            Self::BurnHeat => "ED_PROP_BURN_GEN",
            Self::Armor => "ED_PROP_ARMOR",
            Self::FuelNeed => "ED_PROP_FUEL_NEED",
            Self::Power => "ED_PROP_POWER",
            Self::PowerNeed => "ED_PROP_POWER_NEED",
            Self::PowerPriority => "ED_PROP_POWER_PRIORITY",
            Self::AmmoBox => "ED_PROP_AMMOBOX",
            Self::AmmoBoxNeed => "ED_PROP_AMMOBOX_NEED",
            Self::AmmoBoxPriority => "ED_PROP_AMMOBOX_PRI",
            Self::Thrust => "ED_PROP_THRUST",
            Self::At => "ED_PROP_AT",
            Self::LegForce => "ED_PROP_LEGFORCE",
            Self::Rotation => "ED_PROP_ROTATION",
            Self::WeaponType => "ED_PROP_WEAPON_TYPE",
            Self::WeaponAmmo => "ED_PROP_WEAPON_AMMO",
            Self::WeaponLoad => "ED_PROP_WEAPON_LOAD",
            Self::WeaponReload => "ED_PROP_WEAPON_RELOAD",
            Self::WeaponRate => "ED_PROP_WEAPON_RATE",
        }
    }

    /// Byte offset in the `Stats` record.
    fn offset(self) -> usize {
        match self {
            Self::Price => 0x88,
            Self::Resource => 0x98,
            Self::BurnIgnite => 0xbc,
            Self::BurnHeat => 0xc0,
            Self::Armor => 0xc4,
            Self::FuelNeed => 0xd0,
            Self::Power => 0xdc,
            Self::PowerNeed => 0xe0,
            Self::PowerPriority => 0xe4,
            Self::AmmoBox => 0xe8,
            Self::AmmoBoxNeed => 0xec,
            Self::AmmoBoxPriority => 0xf0,
            Self::Thrust => 0xf8,
            Self::At => 0x100,
            Self::LegForce => 0x104,
            Self::Rotation => 0x108,
            // The panel caption says TYPE but the native display reads `m_weapon_priority` (+0x140),
            // while AMMO reads `m_weapon_caliber` (+0x144).
            Self::WeaponType => 0x140,
            Self::WeaponAmmo => 0x144,
            Self::WeaponLoad => 0x148,
            Self::WeaponReload => 0x14c,
            Self::WeaponRate => 0x150,
        }
    }

    fn is_integer(self) -> bool {
        matches!(
            self,
            Self::Price
                | Self::PowerPriority
                | Self::AmmoBoxPriority
                | Self::WeaponType
                | Self::WeaponAmmo
                | Self::WeaponLoad
        )
    }
}

/// Resets the per-session dirty flag when a new editor session starts.
pub(crate) fn on_editor_entry() {
    DIRTY.store(false, Relaxed);
}

/// Replacement for the single native call to `Shipworks_CommitPropertyEdit` at `0x14012ec8b`.
///
/// # Safety
///
/// Called by the patched call site on the game thread with the original `RCX`/`RDX` arguments.
pub(crate) unsafe extern "C" fn commit_property_edit(owner: usize, gui: usize) {
    let commit: unsafe extern "C" fn(usize, usize) =
        unsafe { std::mem::transmute(COMMIT_PROPERTY_EDIT) };
    let identifier = engine::name_of(gui);
    let old_value = unsafe { gui_norm_value(gui) };
    // The native text-entry path reparses the field text into its value only when a printable
    // character is appended, not when the last key was Backspace. Reparse here so a commit
    // after backspaces only uses the visible text.
    unsafe { refresh_value_from_text(gui) };
    let value = unsafe { gui_norm_value(gui) };
    let is_mesh_field = crate::session_active() && crate::mesh_ui::owns_field(gui);
    let is_slots_field = crate::session_active() && crate::slots_ui::owns_field(gui);
    let is_custom_field = is_mesh_field || is_slots_field;
    let body_states = if is_custom_field {
        Vec::new()
    } else {
        unsafe { capture_body_states() }
    };
    let before = if is_custom_field {
        String::new()
    } else {
        unsafe { bodies_snapshot() }
    };
    // SAFETY: The call site passes the native owner and GUI pointers unchanged.
    unsafe { commit(owner, gui) };
    let after = if is_custom_field {
        String::new()
    } else {
        unsafe { bodies_snapshot() }
    };
    log::info!(
        "hf_extended_editor: commit id='{identifier}' value={value} (field_value={old_value}) before:{before} after:{after}"
    );

    if !crate::session_active() {
        return;
    }
    if is_mesh_field {
        crate::mesh_ui::commit_field(gui, value);
        return;
    }
    if is_slots_field {
        crate::slots_ui::commit_field(gui, value);
        return;
    }

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: Called on the game thread from the native commit seam.
        unsafe {
            ensure_stats_records(&body_states);
            apply_stats_edit(gui);
        }
    }));
    if result.is_err() {
        log::error!("hf_extended_editor: panic while committing an OL.seria property edit");
    }
}

struct BodyState {
    body: usize,
    old_index: i32,
    old_stats: usize,
}

/// Captures the selection's Stats links before native commit can clear `part_index` on an OID edit.
unsafe fn capture_body_states() -> Vec<BodyState> {
    let get_stats: unsafe extern "C" fn(i32) -> usize = unsafe { std::mem::transmute(GET_STATS) };
    let mut states = Vec::new();
    for body in unsafe { selected_bodies() } {
        let old_index = mem::i32_or(body + BODY_STATS_INDEX, -1);
        let old_stats = if old_index >= 0 {
            // SAFETY: GetStats bounds-checks the part index.
            unsafe { get_stats(old_index) }
        } else {
            0
        };
        states.push(BodyState {
            body,
            old_index,
            old_stats,
        });
    }
    states
}

/// Gives every selected Body without a Stats link an `OL.seria` Stats record for its current oid.
///
/// New oids are cloned from the Body's pre-commit Stats record (so an OID edit becomes a new
/// part); Bodies that never had a valid link get a default Stats record.
unsafe fn ensure_stats_records(states: &[BodyState]) {
    if states.is_empty() {
        return;
    }
    let get_part_index: unsafe extern "C" fn(*const u8) -> i32 =
        unsafe { std::mem::transmute(GET_PART_INDEX) };

    for state in states {
        let body = state.body;
        if !mem::readable(body + BODY_STATS_INDEX, 4) {
            continue;
        }
        if mem::i32_or(body + BODY_STATS_INDEX, -1) >= 0 {
            continue;
        }
        let Some(oid) = engine::read_escadra_bytes(body + BODY_OID) else {
            continue;
        };
        if oid.is_empty() {
            continue;
        }

        // Another selected body (or an earlier edit) may already own this oid.
        // SAFETY: GetPartIndex reads the global name tree against a live EscadraName.
        let existing = unsafe { get_part_index((body + BODY_OID) as *const u8) };
        if existing >= 0 {
            let get_stats: unsafe extern "C" fn(i32) -> usize =
                unsafe { std::mem::transmute(GET_STATS) };
            // SAFETY: GetStats bounds-checks the part index and returns null for invalid ones.
            let stats = unsafe { get_stats(existing) };
            if stats != 0 && mem::readable(stats, STATS_SIZE) {
                unsafe { mem::write::<i32>(body + BODY_STATS_INDEX, existing) };
                log::info!(
                    "hf_extended_editor: linked body 0x{body:x} oid='{}' to existing Stats[{existing}]",
                    String::from_utf8_lossy(&oid)
                );
                continue;
            }
        }

        let template = if state.old_stats != 0 {
            state.old_stats
        } else {
            states
                .iter()
                .map(|candidate| candidate.old_stats)
                .find(|stats| *stats != 0)
                .unwrap_or(0)
        };
        match unsafe { create_stats_record(template, &oid) } {
            Some(index) => {
                unsafe { mem::write::<i32>(body + BODY_STATS_INDEX, index as i32) };
                DIRTY.store(true, Relaxed);
                log::info!(
                    "hf_extended_editor: created OL.seria Stats[{index}] oid='{}' from Stats[{}] for body 0x{body:x}; {} record(s) now",
                    String::from_utf8_lossy(&oid),
                    state.old_index,
                    stats_count()
                );
            }
            None => {
                log::warn!(
                    "hf_extended_editor: could not create OL.seria Stats entry for body 0x{body:x} oid='{}'",
                    String::from_utf8_lossy(&oid)
                );
            }
        }
    }
}

unsafe fn stats_count() -> usize {
    let begin = mem::pointer(STAT_LIST_VECTOR);
    let end = mem::pointer(STAT_LIST_VECTOR + 8);
    end.saturating_sub(begin) / 8
}

/// Allocates and appends a new `Stats` record with the given oid.
unsafe fn create_stats_record(template: usize, oid: &[u8]) -> Option<usize> {
    let allocate: unsafe extern "C" fn(usize) -> *mut u8 =
        unsafe { std::mem::transmute(STATS_ALLOCATE) };
    // SAFETY: Native allocator used by the game's serializable constructors.
    let raw = unsafe { allocate(STATS_SIZE) };
    if raw.is_null() {
        return None;
    }
    let destination = raw as usize;

    if template != 0 && mem::readable(template, STATS_SIZE) {
        let copy: unsafe extern "C" fn(usize, usize) =
            unsafe { std::mem::transmute(STATS_COPY_CONSTRUCTOR) };
        // SAFETY: destination is fresh 0x188 storage, template is a live Stats record.
        unsafe { copy(destination, template) };
    } else {
        let default: unsafe extern "C" fn(usize) =
            unsafe { std::mem::transmute(STATS_DEFAULT_CONSTRUCTOR) };
        // SAFETY: destination is fresh 0x188 storage.
        unsafe { default(destination) };
    }
    if !engine::assign_escadra_bytes(destination + STATS_OID, oid) {
        return None;
    }

    let vector = STAT_LIST_VECTOR;
    let end = mem::pointer(vector + 8);
    let mut value = destination;
    let insert: unsafe extern "C" fn(usize, usize, *const usize) -> usize =
        unsafe { std::mem::transmute(VECTOR_STRIDE8_INSERT) };
    // SAFETY: the global StatList vector header is live and `value` is a local pointer copy.
    unsafe { insert(vector, end, &value) };
    let count = unsafe { stats_count() };
    let index = count.checked_sub(1)?;

    let rebuild: unsafe extern "C" fn() -> bool =
        unsafe { std::mem::transmute(BUILD_STATS_NAME_MAP) };
    // SAFETY: rebuilds the global oid -> Stats index map from StatList.
    unsafe { rebuild() };
    Some(index)
}

unsafe fn bodies_snapshot() -> String {
    let mut text = String::new();
    for body in unsafe { selected_bodies() } {
        let part = mem::i32_or(body + BODY_STATS_INDEX, -2);
        let density = mem::f32_or(body + 0x1d0, f32::NAN);
        let oid = engine::read_escadra_bytes(body + 0x190)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_else(|| "?".to_string());
        text.push_str(&format!(
            " [body=0x{body:x} part={part} density={density} oid='{oid}']"
        ));
    }
    text
}

/// Reparses the field's visible text into its float value through vtable +0x2e8.
unsafe fn refresh_value_from_text(gui: usize) {
    if gui == 0 || !mem::readable(gui, 0x10) || mem::u8_or(gui + 0xc98, 0) == 0 {
        return;
    }
    let Some(mut text) = engine::read_escadra_bytes(gui + 0xa60) else {
        return;
    };
    text.push(0);
    let vtable = mem::pointer(gui);
    let setter = mem::pointer(vtable + 0x2e8);
    if setter == 0 {
        return;
    }
    let set: unsafe extern "C" fn(*mut u8, *const u8) = unsafe { std::mem::transmute(setter) };
    // SAFETY: `gui` is the live edited element and `text` is a NUL-terminated temporary copy.
    unsafe { set(gui as *mut u8, text.as_ptr()) };
}

unsafe fn apply_stats_edit(gui: usize) {
    if gui == 0
        || !mem::readable(gui + GUI_CODE_MASK_OFFSET, 4)
        || mem::u32_or(gui + GUI_CODE_MASK_OFFSET, 0) & GUI_CODE_MASK != GUI_CODE_MASK
    {
        return;
    }

    let identifier = engine::name_of(gui);
    let Some(field) = StatsField::from_identifier(&identifier) else {
        return;
    };
    let value = gui_norm_value(gui);

    let resource_index = if field == StatsField::Resource {
        let Some(index) = resource_list_selection() else {
            log::warn!(
                "hf_extended_editor: {} has no selected resource row",
                field.identifier()
            );
            return;
        };
        index
    } else {
        0
    };

    let mut written = 0_usize;
    let mut changed = false;
    // SAFETY: `selected_bodies` returns live `Body*` entries from the editor selection list.
    for body in unsafe { selected_bodies() } {
        if !mem::readable(body + BODY_STATS_INDEX, 4) {
            continue;
        }
        let index = mem::i32_or(body + BODY_STATS_INDEX, -1);
        if index < 0 {
            continue;
        }
        let get_stats: unsafe extern "C" fn(i32) -> usize =
            unsafe { std::mem::transmute(GET_STATS) };
        // SAFETY: `GetStats` bounds-checks the part index and returns null for an invalid one.
        let stats = unsafe { get_stats(index) };
        if stats == 0 || !mem::readable(stats, STATS_SIZE) {
            continue;
        }

        if field == StatsField::Resource {
            let begin = mem::pointer(stats + STATS_RESOURCES_BEGIN);
            let end = mem::pointer(stats + STATS_RESOURCES_END);
            let in_range = begin != 0
                && end > begin
                && resource_index < (end - begin) / 4
                && mem::readable(begin, end - begin);
            if !in_range {
                continue;
            }
            let address = begin + resource_index * 4;
            // SAFETY: the resource vector span was proved readable and the index is in range.
            changed |= unsafe { write_i32_if_changed(address, value as i32) };
        } else if field.is_integer() {
            let address = stats + field.offset();
            // SAFETY: `Stats` records are 0x188 bytes; all edited offsets are within the record.
            changed |= unsafe { write_i32_if_changed(address, value as i32) };
        } else {
            let address = stats + field.offset();
            // SAFETY: `Stats` records are 0x188 bytes; all edited offsets are within the record.
            changed |= unsafe { write_f32_if_changed(address, value) };
        }
        written += 1;
    }

    if written == 0 {
        log::warn!(
            "hf_extended_editor: {} commit found no selected part with a Stats record; {}",
            field.identifier(),
            unsafe { selection_summary() }
        );
        return;
    }

    if changed {
        DIRTY.store(true, Relaxed);
        log::info!(
            "hf_extended_editor: OL.seria edit {} = {value} applied to {written} record(s)",
            field.identifier()
        );
    }
}

unsafe fn write_i32_if_changed(address: usize, value: i32) -> bool {
    if !mem::readable(address, 4) {
        return false;
    }
    // SAFETY: just proved readable for 4 bytes; the same address is then written.
    let old = unsafe { mem::read::<i32>(address) };
    if old == value {
        return false;
    }
    // SAFETY: just proved readable (and `Stats` records are writable heap objects).
    unsafe { mem::write::<i32>(address, value) };
    true
}

unsafe fn write_f32_if_changed(address: usize, value: f32) -> bool {
    if !mem::readable(address, 4) {
        return false;
    }
    // SAFETY: just proved readable for 4 bytes; the same address is then written.
    let old = unsafe { mem::read::<f32>(address) };
    if old.to_bits() == value.to_bits() {
        return false;
    }
    // SAFETY: just proved readable (and `Stats` records are writable heap objects).
    unsafe { mem::write::<f32>(address, value) };
    true
}

/// Typed value returned by the GUI's `GetNormValue` virtual (`vtable + 0x2f8`).
unsafe fn gui_norm_value(gui: usize) -> f32 {
    let vtable = mem::pointer(gui);
    let getter = mem::pointer(vtable + GUI_NORM_VALUE_SLOT);
    if getter == 0 {
        return 0.0;
    }
    // SAFETY: the vtable slot is the native float getter used by the commit routine itself.
    let get: unsafe extern "C" fn(*mut u8) -> f32 = unsafe { std::mem::transmute(getter) };
    // SAFETY: `gui` is the live element being committed on the game thread.
    unsafe { get(gui as *mut u8) }
}

/// Diagnostic dump of the editor selection vectors for probe logging.
pub(crate) unsafe fn selection_summary() -> String {
    let mode = mem::u8_or(0x1_403e_f370, 0xff);
    let active = unsafe { selected_vector() };
    // SAFETY: the routine only reads the selection global on the game thread.
    let top = {
        let get_top: unsafe extern "C" fn() -> usize =
            unsafe { std::mem::transmute(0x1_400d_b0b0usize) };
        // SAFETY: the routine only reads the selection global on the game thread.
        get_top()
    };
    let describe = |label: &str, vector: usize| -> String {
        let begin = mem::pointer(vector);
        let end = mem::pointer(vector + 8);
        let capacity = mem::pointer(vector + 16);
        let mut text =
            format!("{label}@0x{vector:x} begin=0x{begin:x} end=0x{end:x} cap=0x{capacity:x}");
        if begin == 0
            || end <= begin
            || !mem::readable(begin, end.saturating_sub(begin).min(0x1000))
        {
            text.push_str(" count=0");
            return text;
        }
        let count = (end - begin) / SELECTION_STRIDE;
        text.push_str(&format!(" count={count}"));
        for index in 0..count.min(16) {
            let entry = begin + index * SELECTION_STRIDE;
            let node = mem::pointer(entry);
            let body = mem::pointer(entry + SELECTION_BODY);
            let part_index = mem::i32_or(body + BODY_STATS_INDEX, -2);
            let stats = if part_index >= 0 {
                let get_stats: unsafe extern "C" fn(i32) -> usize =
                    unsafe { std::mem::transmute(GET_STATS) };
                unsafe { get_stats(part_index) }
            } else {
                0
            };
            text.push_str(&format!(
                " [{index}:node=0x{node:x},body=0x{body:x},part={part_index},stats=0x{stats:x}]"
            ));
        }
        text
    };
    format!(
        "mode1403ef370={mode} top=0x{top:x} active: {} | A: {} | B: {}",
        describe("active", active),
        describe("A", 0x1_403e_f3a0),
        describe("B", 0x1_403e_f3d0),
    )
}

unsafe fn selected_vector() -> usize {
    let vector: unsafe extern "C" fn() -> usize = unsafe { std::mem::transmute(SELECTED_BODIES) };
    // SAFETY: the routine reads the editor's global selection vector on the game thread.
    unsafe { vector() }
}

/// Bodies currently selected in the editor, copied out so the list is not held while writing.
unsafe fn selected_bodies() -> Vec<usize> {
    let vector = unsafe { selected_vector() };
    let begin = mem::pointer(vector);
    let end = mem::pointer(vector + 8);
    let mut bodies = Vec::new();
    if vector == 0 || begin == 0 || end <= begin {
        return bodies;
    }

    let count = (end - begin) / SELECTION_STRIDE;
    for index in 0..count {
        let body = mem::pointer(begin + index * SELECTION_STRIDE + SELECTION_BODY);
        if body == 0 {
            continue;
        }
        // Selectable GUI elements (e.g. ED_MESH_PIN in GEOMETRY mode) share the Body class low
        // bits but set the GUI code bit; they are not part Bodies and must not reach Stats code.
        if mem::u32_or(body + GUI_CODE_MASK_OFFSET, 0) & GUI_CODE_MASK == GUI_CODE_MASK {
            continue;
        }
        bodies.push(body);
    }
    bodies
}

/// Selected row of the `ED_PROP_RESOURCES` list, used by `ED_PROP_RESOURCE`.
fn resource_list_selection() -> Option<usize> {
    let list = engine::find(b"ED_PROP_RESOURCES\0");
    if list == 0 {
        return None;
    }
    let selected = mem::i32_or(list + GUI_LIST_SELECTED, -1);
    (selected >= 0).then_some(selected as usize)
}

/// Writes the live `Stats` table to `Libraries/OL.seria` if a property edit changed it.
pub(crate) fn save_on_exit() {
    if !DIRTY.swap(false, Relaxed) {
        return;
    }
    if let Err(error) = write_ol_seria() {
        DIRTY.store(true, Relaxed);
        log::error!("hf_extended_editor: OL.seria was not saved: {error}");
    }
}

fn write_ol_seria() -> Result<(), String> {
    let library = mem::live_pointer(OBJECTS_LIBRARY);
    if library == 0 {
        return Err("ObjectsLibrary singleton is null".to_string());
    }

    let serialize: unsafe extern "C" fn(usize, *const c_char) -> bool =
        unsafe { std::mem::transmute(SERIALIZE_TO_FILE) };
    // SAFETY: the singleton was just proved non-null; the path is a static NUL-terminated C string.
    let ok = unsafe { serialize(library, OL_TMP_PATH_C.as_ptr()) };
    if !ok {
        let _ = fs::remove_file(OL_TMP_PATH);
        return Err("native serializer returned false".to_string());
    }

    let length = fs::metadata(OL_TMP_PATH)
        .map_err(|error| format!("cannot stat {OL_TMP_PATH}: {error}"))?
        .len();
    if length == 0 {
        let _ = fs::remove_file(OL_TMP_PATH);
        return Err("native serializer wrote an empty file".to_string());
    }

    if let Ok(file) = OpenOptions::new().write(true).open(OL_TMP_PATH) {
        let _ = file.sync_all();
    }

    if Path::new(OL_PATH).is_file() {
        fs::copy(OL_PATH, OL_BACKUP_PATH)
            .map_err(|error| format!("cannot back up {OL_PATH} to {OL_BACKUP_PATH}: {error}"))?;
    }
    fs::rename(OL_TMP_PATH, OL_PATH)
        .map_err(|error| format!("cannot replace {OL_PATH} with {OL_TMP_PATH}: {error}"))?;

    log::info!(
        "hf_extended_editor: saved {OL_PATH} ({length} bytes); previous file kept at {OL_BACKUP_PATH}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_panel_stats_identifier_maps_to_one_field() {
        let identifiers = [
            "ED_PROP_PRICE",
            "ED_PROP_RESOURCE",
            "ED_PROP_BURN_TEMP",
            "ED_PROP_BURN_GEN",
            "ED_PROP_ARMOR",
            "ED_PROP_FUEL_NEED",
            "ED_PROP_POWER",
            "ED_PROP_POWER_NEED",
            "ED_PROP_POWER_PRIORITY",
            "ED_PROP_AMMOBOX",
            "ED_PROP_AMMOBOX_NEED",
            "ED_PROP_AMMOBOX_PRI",
            "ED_PROP_THRUST",
            "ED_PROP_AT",
            "ED_PROP_LEGFORCE",
            "ED_PROP_ROTATION",
            "ED_PROP_WEAPON_TYPE",
            "ED_PROP_WEAPON_AMMO",
            "ED_PROP_WEAPON_LOAD",
            "ED_PROP_WEAPON_RELOAD",
            "ED_PROP_WEAPON_RATE",
        ];
        for identifier in identifiers {
            let field = StatsField::from_identifier(identifier).expect(identifier);
            assert_eq!(field.identifier(), identifier);
            assert_eq!(StatsField::from_identifier(field.identifier()), Some(field));
        }
        assert_eq!(StatsField::from_identifier("ED_PROP_HP"), None);
        assert_eq!(StatsField::from_identifier("ED_IMAGE_STAGE"), None);
    }

    #[test]
    fn stats_offsets_and_types_match_the_panel_getters() {
        assert_eq!(StatsField::Price.offset(), 0x88);
        assert!(StatsField::Price.is_integer());
        assert_eq!(StatsField::BurnIgnite.offset(), 0xbc);
        assert!(!StatsField::BurnIgnite.is_integer());
        assert_eq!(StatsField::BurnHeat.offset(), 0xc0);
        assert_eq!(StatsField::Armor.offset(), 0xc4);
        assert_eq!(StatsField::FuelNeed.offset(), 0xd0);
        assert_eq!(StatsField::Power.offset(), 0xdc);
        assert_eq!(StatsField::PowerNeed.offset(), 0xe0);
        assert_eq!(StatsField::PowerPriority.offset(), 0xe4);
        assert!(StatsField::PowerPriority.is_integer());
        assert_eq!(StatsField::AmmoBox.offset(), 0xe8);
        assert_eq!(StatsField::AmmoBoxNeed.offset(), 0xec);
        assert_eq!(StatsField::AmmoBoxPriority.offset(), 0xf0);
        assert!(StatsField::AmmoBoxPriority.is_integer());
        assert_eq!(StatsField::Thrust.offset(), 0xf8);
        assert_eq!(StatsField::At.offset(), 0x100);
        assert_eq!(StatsField::LegForce.offset(), 0x104);
        assert_eq!(StatsField::Rotation.offset(), 0x108);
        assert_eq!(StatsField::WeaponType.offset(), 0x140);
        assert!(StatsField::WeaponType.is_integer());
        assert_eq!(StatsField::WeaponAmmo.offset(), 0x144);
        assert!(StatsField::WeaponAmmo.is_integer());
        assert_eq!(StatsField::WeaponLoad.offset(), 0x148);
        assert!(StatsField::WeaponLoad.is_integer());
        assert_eq!(StatsField::WeaponReload.offset(), 0x14c);
        assert_eq!(StatsField::WeaponRate.offset(), 0x150);
    }
}
