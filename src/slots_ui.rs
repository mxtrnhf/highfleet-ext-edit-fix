//! COUPLINGS panel additions: selected coupling index, body-local coordinate editing and a button
//! that creates a blank coupling at the part origin.
//!
//! Runtime `Slot` records live in the body slot vector at `Body+0x350` (8-byte `Slot*` entries).
//! Each slot stores its body-local position at `+0x48/+0x4c`, its type mask at `+0xb8` and the
//! owning body link at `+0x70`. In COUPLINGS mode (`Editor_SetMode` case 6) the editor builds one
//! `ED_SLOT_PIN` GUI element per slot in slot order and appends them to the slot-pin ring at
//! `0x1403ef3e8`; selected pins are pushed into the active selection vector `0x1403ef3a0` because
//! the mode sets `DAT_1403ef370`. Native dragging moves only the GUI pin: `Sound_UpdateMapInstruments`
//! (`0x14013f4f0`) has no `ED_SLOT_PIN` branch (unlike `ED_MESH_PIN`, which writes the mesh back
//! through `Editor_ArrangePinsByAngle`), so the slot record never saw the new position. The hook on
//! `Sound_UpdateMapInstruments` at `+0x45` writes a released pin back into its slot.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_SLOTS_PANEL\0";
const TEMPLATE_FIELD: &[u8] = b"ED_MESH_BOX_WIDTH\0";

// Native editor addresses (Steam 1.163, base 0x140000000).
const GET_TOP_ELEMENT: usize = 0x1_400d_b0b0;
const SELECTED_VECTOR: usize = 0x1_400d_b090;
const SLOT_PIN_RING_BEGIN: usize = 0x1_403e_f3e8;
const SLOT_PIN_RING_END: usize = 0x1_403e_f3f0;
const ACTIVE_SELECTION_VECTOR: usize = 0x1_403e_f3a0;
const PIN_MODE_FLAG: usize = 0x1_403e_f370;
const CREATE_SLOT_ENTRY: usize = 0x1_4001_bca0;
const CLEAR_SLOT_PINS: usize = 0x1_400d_dbd0;
const CREATE_SLOT_PIN_ELEMENTS: usize = 0x1_400d_bf60;
const LINK_CLEAR_VECTOR: usize = 0x1_400c_2400;
const MODE_GLOBAL: usize = 0x1_403e_f36c;
const SET_MODE: usize = 0x1_400d_c300;

/// `Sound_UpdateMapInstruments` instruction hook site: `LEA RBX,[RDX+0xa40]` (7 bytes).
pub(crate) const DRAG_SYNC_SITE: usize = 0x1_4013_f535;
pub(crate) const DRAG_SYNC_STOLEN: [u8; 7] = [0x48, 0x8d, 0x9a, 0x40, 0x0a, 0x00, 0x00];

/// `Editor_SetMode` entry hook site (`MOV RAX,RSP; MOV [RAX+8],RBX`, 7 bytes).
pub(crate) const SET_MODE_SITE: usize = 0x1_400d_c300;
pub(crate) const SET_MODE_STOLEN: [u8; 7] = [0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x08];

const LINK_STRIDE: usize = 0x18;
const LINK_BODY: usize = 0x8;
const SELECTION_STRIDE: usize = 0x18;
const SELECTION_BODY: usize = 0x8;
const MAX_ENTRIES: usize = 256;

/// `Body::m_slots` vector begin/end (1.163).
const BODY_SLOTS_BEGIN: usize = 0x350;
const BODY_SLOTS_END: usize = 0x358;
const SLOT_STRIDE: usize = 8;
const SLOT_POSITION_X: usize = 0x48;
const SLOT_POSITION_Y: usize = 0x4c;
const SLOT_OWNER: usize = 0x70;

const BODY_VTABLE_LOCAL_TO_WORLD: usize = 0xe8;
const BODY_VTABLE_WORLD_TO_LOCAL: usize = 0xf8;

const GUI_VALUE_STR: usize = engine::GUI_VALUE_STR;
const GUI_FONT_COLOR: usize = 0xa8c;
const GUI_IS_EDITING: usize = 0xc98;
const GUI_SET_TEXT_AND_VALUE_SLOT: usize = 0x2e8;

const FONT_14: &[u8] = b"dinpro_14_reg\0";
const FONT_14_NAME: &str = "dinpro_14_reg";
const COLOR_MUTED: u32 = 0xff90_a4ae;
const COLOR_ACTIVE: u32 = 0xffff_d54f;
const COLOR_CAPTION: u32 = 0xffb0_bec5;

const OVERLAY_STAGE: i32 = 4;
const BUTTON_STAGE: i32 = 5;

// Local centre coordinates of the 500x845 ED_SLOTS_PANEL; native controls end near y=-257.
const ROW_W: f32 = 460.0;
const SECTION_HDR_Y: f32 = -230.0;
const INDEX_Y: f32 = -204.0;
const COORD_Y: f32 = -170.0;
const ADD_Y: f32 = -128.0;
const CAPTION_W: f32 = 28.0;
const FIELD_W: f32 = 124.0;
const FIELD_H: f32 = 26.0;
const X_CAPTION_X: f32 = -162.0;
const X_FIELD_X: f32 = -81.0;
const Y_CAPTION_X: f32 = 33.0;
const Y_FIELD_X: f32 = 114.0;
const ADD_BTN_W: f32 = 260.0;
const ADD_BTN_H: f32 = 30.0;
const ADD_BTN_X: f32 = -100.0;

/// New couplings are created with the vanilla wildcard master/slave flags and no type bits.
/// `m_type == 0` is accepted by `Slot_SerializeToStream` (the key is simply omitted) and by the
/// deserializer (default zero); the user then turns type buttons on.
pub(crate) const NEW_SLOT_TYPE: u64 = 0;
pub(crate) const NEW_SLOT_MASTER: u8 = 1;
pub(crate) const NEW_SLOT_SLAVE: u8 = 1;

struct State {
    panel: usize,
    index_label: usize,
    x_field: usize,
    y_field: usize,
    add_button: usize,
    last_body: usize,
    last_selected: Option<usize>,
    point_key: Vec<u8>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn cap(english: &str, key: &str) -> Vec<u8> {
    locale::localized_caption_keyed(english, key, None)
}

fn top_body() -> usize {
    let get: unsafe extern "C" fn() -> usize = unsafe { std::mem::transmute(GET_TOP_ELEMENT) };
    // SAFETY: game thread; returns the editor's last selected body (vector 0x1403ef3d0) or null.
    unsafe { get() }
}

/// Short diagnostic string of the slot-pin ring (begin/end/cap and entry pointers).
fn ring_summary() -> String {
    let begin = mem::pointer(SLOT_PIN_RING_BEGIN);
    let end = mem::pointer(SLOT_PIN_RING_END);
    let capacity = mem::pointer(SLOT_PIN_RING_END + 8);
    let count = if begin != 0 && end > begin {
        ((end - begin) / LINK_STRIDE).min(MAX_ENTRIES)
    } else {
        0
    };
    let mut text = format!("ring begin=0x{begin:x} end=0x{end:x} cap=0x{capacity:x} count={count}");
    if count > 0 && mem::readable(begin, count * LINK_STRIDE) {
        for index in 0..count.min(32) {
            let pin = mem::pointer(begin + index * LINK_STRIDE + LINK_BODY);
            text.push_str(&format!(" [{index}=0x{pin:x}]"));
        }
    }
    text
}

/// True when `pin` is a readable live GUI body with a callable vtable +0x48.
fn ring_pin_valid(pin: usize) -> bool {
    if pin == 0 || !mem::readable(pin, 0x50) {
        return false;
    }
    let code = mem::u32_or(pin + 0x28, 0);
    if code & 0x4000f != 0x4000f {
        return false;
    }
    let vtable = mem::pointer(pin);
    if vtable == 0 || !mem::readable(vtable + 0x48, 8) || mem::pointer(vtable + 0x48) == 0 {
        return false;
    }
    mem::i32_or(pin + 0x48, 0) != 0
}

/// Removes null/dead/invalid slot-pin links from the ring before a mode teardown walks them.
/// When every entry is valid this is a no-op. When damaged entries exist, every valid pin is
/// killed through its vtable +0x48, its Link is unlinked, bad Links are skipped, and the ring end
/// is reset to its begin. Returns the number of removed entries.
fn sanitize_slot_pin_ring(reason: &str) -> usize {
    let begin = mem::pointer(SLOT_PIN_RING_BEGIN);
    let end = mem::pointer(SLOT_PIN_RING_END);
    if begin == 0 || end <= begin {
        return 0;
    }
    let count = ((end - begin) / LINK_STRIDE).min(MAX_ENTRIES);
    if count == 0 || !mem::readable(begin, count * LINK_STRIDE) {
        return 0;
    }
    let mut entries = Vec::with_capacity(count);
    let mut bad = 0_usize;
    for index in 0..count {
        let entry = begin + index * LINK_STRIDE;
        let pin = mem::pointer(entry + LINK_BODY);
        let valid = ring_pin_valid(pin);
        if !valid {
            bad += 1;
        }
        entries.push((index, entry, pin, valid));
    }
    if bad == 0 {
        return 0;
    }
    log::warn!(
        "hf_extended_editor: COUPLINGS ring sanitize ({reason}): {bad} invalid of {count} entries ({})",
        ring_summary()
    );
    let unlink: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(0x1_4019_4d20_usize) };
    for (index, entry, pin, valid) in entries {
        if valid {
            let vtable = mem::pointer(pin);
            let kill_address = mem::pointer(vtable + 0x48);
            if kill_address != 0 {
                // SAFETY: vtable +0x48 is Body_Kill on a live GUI pin just validated.
                let kill: unsafe extern "C" fn(usize) =
                    unsafe { std::mem::transmute(kill_address) };
                unsafe { kill(pin) };
            }
            // SAFETY: entry is the ring Link for a live pin; Link_UnlinkFromNode detaches it.
            unsafe { unlink(entry) };
        } else {
            log::warn!(
                "hf_extended_editor: COUPLINGS ring sanitize ({reason}): dropped invalid entry {index} pin=0x{pin:x}"
            );
        }
    }
    // SAFETY: the ring vector header global is live while the editor session is active.
    unsafe { mem::write::<usize>(SLOT_PIN_RING_END, begin) };
    log::warn!(
        "hf_extended_editor: COUPLINGS ring sanitize ({reason}): cleared ring ({} kept {})",
        count - bad,
        ring_summary()
    );
    count
}

/// Callback placed at `Editor_SetMode` entry: logs the transition and sanitizes a damaged pin ring
/// before the native teardown loop calls Body_Kill on every ring entry.
pub(crate) extern "C" fn on_set_mode_entry(new_mode: u32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let old = mem::i32_or(MODE_GLOBAL, -1);
        let body = top_body();
        log::info!(
            "hf_extended_editor: COUPLINGS mode switch requested={new_mode} old={old} body=0x{body:x} {} slots={}",
            ring_summary(),
            body_slots(body).len()
        );
        if old == 6 || new_mode == 6 {
            sanitize_slot_pin_ring("Editor_SetMode");
        }
    }));
}

/// Active editor selection vector sentinel (`0x1403ef3a0` in pin modes, else `0x1403ef3d0`).
fn active_selection_vector() -> usize {
    let get: unsafe extern "C" fn() -> usize = unsafe { std::mem::transmute(SELECTED_VECTOR) };
    // SAFETY: the routine only reads the editor globals on the game thread.
    unsafe { get() }
}

/// Slot pins currently in the slot-pin ring, in slot order.
fn pin_ring() -> Vec<usize> {
    let begin = mem::pointer(SLOT_PIN_RING_BEGIN);
    let end = mem::pointer(SLOT_PIN_RING_END);
    let mut pins = Vec::new();
    if begin == 0 || end <= begin {
        return pins;
    }
    let count = ((end - begin) / LINK_STRIDE).min(MAX_ENTRIES);
    if count == 0 || !mem::readable(begin, count * LINK_STRIDE) {
        return pins;
    }
    for index in 0..count {
        let pin = mem::pointer(begin + index * LINK_STRIDE + LINK_BODY);
        pins.push(pin);
    }
    pins
}

/// Index into `pins` of the last selected slot pin in the active selection vector.
fn selected_pin_index(pins: &[usize]) -> Option<usize> {
    if pins.is_empty() {
        return None;
    }
    let vector = active_selection_vector();
    let begin = mem::pointer(vector);
    let end = mem::pointer(vector + 8);
    if begin == 0 || end <= begin {
        return None;
    }
    let count = ((end - begin) / SELECTION_STRIDE).min(MAX_ENTRIES);
    if count == 0 || !mem::readable(begin, count * SELECTION_STRIDE) {
        return None;
    }
    for entry in (0..count).rev() {
        let node = mem::pointer(begin + entry * SELECTION_STRIDE + SELECTION_BODY);
        if node == 0 {
            continue;
        }
        if let Some(index) = pins.iter().position(|&pin| pin == node) {
            return Some(index);
        }
    }
    None
}

/// Live `Slot*` pointers in the body's slot vector.
fn body_slots(body: usize) -> Vec<usize> {
    if body == 0 || !mem::readable(body + BODY_SLOTS_BEGIN, 16) {
        return Vec::new();
    }
    let begin = mem::pointer(body + BODY_SLOTS_BEGIN);
    let end = mem::pointer(body + BODY_SLOTS_END);
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    let count = ((end - begin) / SLOT_STRIDE).min(MAX_ENTRIES);
    if count == 0 || !mem::readable(begin, count * SLOT_STRIDE) {
        return Vec::new();
    }
    (0..count)
        .map(|index| mem::pointer(begin + index * SLOT_STRIDE))
        .collect()
}

fn read_slot_position(slot: usize) -> Option<[f32; 2]> {
    if slot == 0 || !mem::readable(slot + SLOT_POSITION_X, 8) {
        return None;
    }
    Some([
        mem::f32_or(slot + SLOT_POSITION_X, 0.0),
        mem::f32_or(slot + SLOT_POSITION_Y, 0.0),
    ])
}

fn write_slot_position(slot: usize, position: [f32; 2]) -> bool {
    if slot == 0 || !mem::readable(slot + SLOT_POSITION_X, 8) {
        return false;
    }
    let old = read_slot_position(slot).unwrap_or([f32::NAN, f32::NAN]);
    if old[0].to_bits() == position[0].to_bits() && old[1].to_bits() == position[1].to_bits() {
        return false;
    }
    // SAFETY: the slot record was just proved readable at the position fields.
    unsafe {
        mem::write::<f32>(slot + SLOT_POSITION_X, position[0]);
        mem::write::<f32>(slot + SLOT_POSITION_Y, position[1]);
    }
    true
}

unsafe fn body_transform(body: usize, offset: usize, point: &mut [f32; 2]) -> bool {
    let vtable = mem::pointer(body);
    if vtable == 0 {
        return false;
    }
    let function = mem::pointer(vtable + offset);
    if function == 0 {
        return false;
    }
    // SAFETY: vtable +0xe8 is body local->world; vtable +0xf8 is body world->local. Both
    // transform a body-local/world Vec2 pair in place.
    let transform: unsafe extern "C" fn(usize, *mut [f32; 2]) =
        unsafe { std::mem::transmute(function) };
    unsafe { transform(body, point as *mut [f32; 2]) };
    true
}

fn local_to_world(body: usize, point: [f32; 2]) -> Option<[f32; 2]> {
    let mut world = point;
    // SAFETY: body is a live Body on the game thread.
    if unsafe { body_transform(body, BODY_VTABLE_LOCAL_TO_WORLD, &mut world) } {
        Some(world)
    } else {
        None
    }
}

fn world_to_local(body: usize, point: [f32; 2]) -> Option<[f32; 2]> {
    let mut local = point;
    // SAFETY: body is a live Body on the game thread.
    if unsafe { body_transform(body, BODY_VTABLE_WORLD_TO_LOCAL, &mut local) } {
        Some(local)
    } else {
        None
    }
}

/// Owning body of a slot (`Slot+0x70`), falling back to the editor's selected body.
fn slot_owner(slot: usize, fallback: usize) -> usize {
    if slot != 0 && mem::readable(slot + SLOT_OWNER, 8) {
        let owner = mem::pointer(slot + SLOT_OWNER);
        if owner != 0 && mem::readable(owner, 0x20) {
            return owner;
        }
    }
    fallback
}

/// Writes a dragged pin's world position back into its `Slot` record as body-local coordinates.
fn sync_pin_to_slot(pin: usize) {
    if pin == 0 {
        return;
    }
    let pins = pin_ring();
    let Some(index) = pins.iter().position(|&candidate| candidate == pin) else {
        return;
    };
    let body = top_body();
    if body == 0 {
        return;
    }
    let slots = body_slots(body);
    let Some(&slot) = slots.get(index) else {
        return;
    };
    let (px, py) = engine::position(pin);
    if !px.is_finite() || !py.is_finite() {
        return;
    }
    let owner = slot_owner(slot, body);
    let Some(local) = world_to_local(owner, [px, py]) else {
        log::warn!(
            "hf_extended_editor: COUPLINGS could not convert pin {index} to local coordinates"
        );
        return;
    };
    if write_slot_position(slot, local) {
        log::info!(
            "hf_extended_editor: COUPLINGS synced pin {index} -> slot local=({}, {}) world=({}, {}) slot=0x{slot:x} body=0x{owner:x}",
            format_number(local[0]),
            format_number(local[1]),
            format_number(px),
            format_number(py)
        );
    }
}

/// Callback placed before `Sound_UpdateMapInstruments`'s identifier comparisons.
///
/// `RCX` is the unused context and `RDX` is the live GUI element, exactly as the native function
/// receives them. Only `ED_SLOT_PIN` elements are synced; every other call is untouched.
pub(crate) extern "C" fn on_drag_reset(_ctx: usize, element: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if element != 0 && engine::name_is(element, b"ED_SLOT_PIN\0") {
            sync_pin_to_slot(element);
        }
    }));
}

/// Formats a coupling coordinate with up to five decimals and no trailing zeroes.
pub(crate) fn format_number(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let rounded = (value as f64 * 100_000.0).round() / 100_000.0;
    if rounded == 0.0 {
        return "0".to_string();
    }
    let mut text = format!("{rounded:.5}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

/// Label text for the selected coupling index (`index / (count - 1)`, matching GEOMETRY).
pub(crate) fn index_label_text(selected: Option<usize>, count: usize) -> String {
    let max_index = count.saturating_sub(1);
    match (selected, count) {
        (Some(index), _) => format!("{index} / {max_index}"),
        (None, total) if total > 0 => format!("- / {max_index}"),
        _ => "-".to_string(),
    }
}

pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() {
        log::error!("hf_extended_editor: COUPLINGS menu restyle panicked");
    }
}

pub(crate) fn cleanup() {
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

pub(crate) fn handle_click(element: usize, button: u32) -> bool {
    match catch_unwind(AssertUnwindSafe(|| handle_click_inner(element, button))) {
        Ok(handled) => handled,
        Err(_) => {
            log::error!("hf_extended_editor: COUPLINGS menu click panicked");
            false
        }
    }
}

fn handle_click_inner(element: usize, button: u32) -> bool {
    if element == 0 {
        return false;
    }
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_mut() else {
        return false;
    };
    if state.panel == 0 || engine::state(state.panel) != Some(2) {
        return false;
    }
    if element != state.add_button {
        return false;
    }
    if button == 1 {
        add_coupling();
    }
    true
}

/// Creates one blank coupling at body-local `(0, 0)` and rebuilds the slot-pin overlay.
pub(crate) fn add_coupling() -> bool {
    let body = top_body();
    if body == 0 || !mem::readable(body + BODY_SLOTS_BEGIN, 16) {
        log::warn!("hf_extended_editor: COUPLINGS add found no selected body");
        return false;
    }
    let before = body_slots(body).len();
    log::info!(
        "hf_extended_editor: COUPLINGS add requested: body=0x{body:x} slots={before} mode={} {}",
        mem::i32_or(MODE_GLOBAL, -1),
        ring_summary()
    );
    sanitize_slot_pin_ring("before add");
    let create: unsafe extern "C" fn(usize, f32, f32, u64, u8, u8) -> usize =
        unsafe { std::mem::transmute(CREATE_SLOT_ENTRY) };
    // SAFETY: body is the live selected Body; `Editor_CreateSlotEntry` allocates and appends a
    // Slot with the (local) coordinates, type mask and M/S flags.
    let slot = unsafe {
        create(
            body,
            0.0,
            0.0,
            NEW_SLOT_TYPE,
            NEW_SLOT_MASTER,
            NEW_SLOT_SLAVE,
        )
    };
    if slot == 0 {
        log::warn!("hf_extended_editor: COUPLINGS Editor_CreateSlotEntry returned null");
        return false;
    }

    // Selected slot pins live in the active (pin-mode) selection vector; unlink them before the
    // native rebuild destroys and recreates the `ED_SLOT_PIN` elements.
    let pin_mode = mem::u8_or(PIN_MODE_FLAG, 0) != 0;
    if pin_mode {
        let clear: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(LINK_CLEAR_VECTOR) };
        // SAFETY: the flag proves the selection vector is the pin selection vector at
        // 0x1403ef3a0; `Link_ClearVector` only unlinks its links.
        unsafe { clear(ACTIVE_SELECTION_VECTOR) };
    }
    let clear_pins: unsafe extern "C" fn() -> bool =
        unsafe { std::mem::transmute(CLEAR_SLOT_PINS) };
    // SAFETY: destroys the current ED_SLOT_PIN overlay and resets the ring, the same sequence
    // ClickFunc uses after regenerating preset slots.
    unsafe { clear_pins() };
    log::info!(
        "hf_extended_editor: COUPLINGS after clear pins: {}",
        ring_summary()
    );
    let create_pins: unsafe extern "C" fn(usize) -> usize =
        unsafe { std::mem::transmute(CREATE_SLOT_PIN_ELEMENTS) };
    // SAFETY: recreates one ED_SLOT_PIN per body slot including the newly appended one.
    unsafe { create_pins(body) };
    log::info!(
        "hf_extended_editor: COUPLINGS after create pins: {}",
        ring_summary()
    );
    sanitize_slot_pin_ring("after add");

    let after = body_slots(body).len();
    log::info!(
        "hf_extended_editor: COUPLINGS added coupling {} local=(0, 0) type=0x{NEW_SLOT_TYPE:x} M={NEW_SLOT_MASTER} S={NEW_SLOT_SLAVE} body=0x{body:x} slots={before}->{after} slot=0x{slot:x} (existing slots are the part's own/prototype slots; exactly one slot was appended)",
        before
    );
    true
}

/// True when `gui` is one of the COUPLINGS coordinate fields.
pub(crate) fn owns_field(gui: usize) -> bool {
    let guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_ref() else {
        return false;
    };
    (state.x_field != 0 && gui == state.x_field) || (state.y_field != 0 && gui == state.y_field)
}

/// Applies a committed X/Y coordinate field value to the selected coupling's local position.
pub(crate) fn commit_field(gui: usize, value: f32) {
    let _ = catch_unwind(AssertUnwindSafe(|| commit_field_inner(gui, value)));
}

fn commit_field_inner(gui: usize, value: f32) {
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_mut() else {
        return;
    };
    if state.panel == 0 || engine::state(state.panel) != Some(2) {
        return;
    }
    let is_x = state.x_field != 0 && gui == state.x_field;
    let is_y = state.y_field != 0 && gui == state.y_field;
    if !is_x && !is_y {
        return;
    }
    if !value.is_finite() {
        log::warn!("hf_extended_editor: COUPLINGS rejected non-finite coupling coordinate");
        return;
    }
    let body = top_body();
    let pins = pin_ring();
    let Some(index) = selected_pin_index(&pins) else {
        log::warn!("hf_extended_editor: COUPLINGS coordinate commit with no selected coupling");
        return;
    };
    let slots = body_slots(body);
    let Some(&slot) = slots.get(index) else {
        log::warn!(
            "hf_extended_editor: COUPLINGS coordinate commit index {index} is outside the body slots"
        );
        return;
    };
    let Some(current) = read_slot_position(slot) else {
        log::warn!("hf_extended_editor: COUPLINGS slot 0x{slot:x} position is unreadable");
        return;
    };
    let position = if is_x {
        [value, current[1]]
    } else {
        [current[0], value]
    };
    write_slot_position(slot, position);
    let owner = slot_owner(slot, body);
    if let Some(&pin) = pins.get(index) {
        if let Some(world) = local_to_world(owner, position) {
            engine::place(pin, world[0], world[1]);
        }
    }
    log::info!(
        "hf_extended_editor: COUPLINGS coupling {index} local=({}, {}) body=0x{owner:x} slot=0x{slot:x}",
        format_number(position[0]),
        format_number(position[1])
    );
}

/// Per-frame refresh of the selected coupling index and coordinate fields while COUPLINGS is visible.
pub(crate) fn tick() {
    if catch_unwind(AssertUnwindSafe(tick_inner)).is_err() {
        log::error!("hf_extended_editor: COUPLINGS menu tick panicked");
    }
}

fn tick_inner() {
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_mut() else {
        return;
    };
    if state.panel == 0 || engine::find(PANEL_NAME) != state.panel {
        return;
    }
    if engine::state(state.panel) != Some(2) {
        // Exiting the EDIT tool / clicking the active tab can hide ED_SLOTS_PANEL without
        // calling Editor_SetMode(0); mode 6 would stay locked (pins visible, parts unselectable).
        // Leave the coupling mode ourselves once the panel is no longer shown.
        if mem::i32_or(MODE_GLOBAL, 0) == 6 {
            log::info!(
                "hf_extended_editor: COUPLINGS panel hidden while mode=6; leaving coupling mode ({})",
                ring_summary()
            );
            sanitize_slot_pin_ring("panel hidden");
            let set_mode: unsafe extern "C" fn(i32) -> usize =
                unsafe { std::mem::transmute(SET_MODE) };
            // SAFETY: game thread in the editor label pass; Editor_SetMode tears down mode 6.
            unsafe { set_mode(0) };
        }
        return;
    }

    let body = top_body();
    if body != state.last_body {
        state.last_body = body;
        state.point_key.clear();
    }

    let slots = body_slots(body);
    let pins = pin_ring();
    let selected = selected_pin_index(&pins).filter(|index| *index < slots.len());
    if selected != state.last_selected {
        state.last_selected = selected;
        log::info!(
            "hf_extended_editor: COUPLINGS selected coupling {:?} of {} (pins={} body=0x{body:x})",
            selected,
            slots.len(),
            pins.len()
        );
    }

    let coupling_word = cap("COUPLING", "EXED_SLOTS_COUPLING");
    let mut label = coupling_word;
    label.extend_from_slice(b": ");
    label.extend_from_slice(index_label_text(selected, slots.len()).as_bytes());
    if label != state.point_key && state.index_label != 0 {
        state.point_key = label.clone();
        write_label(
            state.index_label,
            0,
            if selected.is_some() {
                COLOR_ACTIVE
            } else {
                COLOR_MUTED
            },
            ROW_W - 8.0,
            FONT_14_NAME,
            &label,
        );
    }

    match selected
        .and_then(|index| slots.get(index).copied())
        .and_then(read_slot_position)
    {
        Some([x, y]) => {
            let x_text = format_number(x);
            let y_text = format_number(y);
            sync_field(state.x_field, x_text.as_bytes());
            sync_field(state.y_field, y_text.as_bytes());
        }
        None => {
            sync_field(state.x_field, b"");
            sync_field(state.y_field, b"");
        }
    }
}

/// Updates a coordinate field unless the user is currently editing it.
fn sync_field(field: usize, text: &[u8]) {
    if field == 0 || mem::u8_or(field + GUI_IS_EDITING, 0) != 0 {
        return;
    }
    let current = engine::read_escadra_bytes(field + GUI_VALUE_STR).unwrap_or_default();
    if current != text {
        set_field_text(field, text);
    }
}

fn set_field_text(field: usize, text: &[u8]) {
    if field == 0 || !mem::readable(field, 8) {
        return;
    }
    let vtable = mem::pointer(field);
    if vtable == 0 {
        return;
    }
    let set_fn = mem::pointer(vtable + GUI_SET_TEXT_AND_VALUE_SLOT);
    if set_fn == 0 {
        return;
    }
    let mut terminated = Vec::with_capacity(text.len() + 1);
    terminated.extend_from_slice(text);
    terminated.push(0);
    // SAFETY: field is one of our live text fields and the temporary is NUL-terminated.
    unsafe {
        let set: unsafe extern "C" fn(*mut u8, *const u8) = std::mem::transmute(set_fn);
        set(field as *mut u8, terminated.as_ptr());
    }
}

fn write_label(gui: usize, align: i32, color: u32, max_width: f32, font: &str, bytes: &[u8]) {
    if gui == 0 {
        return;
    }
    let mut markup =
        format!("{{font={font}}}{{align={align}}}{{max={max_width}}}{{color={color}}}")
            .into_bytes();
    markup.extend_from_slice(bytes);
    // SAFETY: gui is one of our live panel children on the game thread.
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
}

fn apply_button_caption(gui: usize, width: f32, caption: &[u8]) {
    if gui == 0 {
        return;
    }
    let mut markup =
        format!("{{font={FONT_14_NAME}}}{{align=2}}{{max={}}}", width - 10.0).into_bytes();
    markup.extend_from_slice(caption);
    // SAFETY: gui is one of our live panel children on the game thread.
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
}

fn clear_background(gui: usize) {
    engine::reset_gui_strings(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, b"");
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::gui_load(gui);
}

fn build_label(parent: usize, name: &[u8], width: f32, height: f32, position: (f32, f32)) -> usize {
    let gui = unsafe {
        engine::build_child(
            parent,
            &RootSpec {
                name,
                markup: b"\0",
                width,
                height,
                position,
                stage: OVERLAY_STAGE,
                font: FONT_14,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    };
    let Some(gui) = gui else {
        log::warn!("hf_extended_editor: could not build COUPLINGS label");
        return 0;
    };
    clear_background(gui);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 0.0);
    }
    gui
}

fn build_button(
    parent: usize,
    name: &[u8],
    width: f32,
    height: f32,
    position: (f32, f32),
) -> usize {
    let gui = unsafe {
        engine::build_child(
            parent,
            &RootSpec {
                name,
                markup: b"\0",
                width,
                height,
                position,
                stage: BUTTON_STAGE,
                font: FONT_14,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: true,
                clickable: true,
            },
        )
    };
    let Some(gui) = gui else {
        log::warn!("hf_extended_editor: could not build COUPLINGS button");
        return 0;
    };
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, b"gui_std");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, b"gui_std_focus");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, b"gui_std_click");
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, b"dinpro_14_reg");
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 4.0);
    }
    engine::gui_load(gui);
    gui
}

fn make_button(
    parent: usize,
    name: &[u8],
    width: f32,
    height: f32,
    position: (f32, f32),
    caption: &[u8],
) -> usize {
    let gui = build_button(parent, name, width, height, position);
    if gui != 0 {
        apply_button_caption(gui, width, caption);
    }
    gui
}

/// Copies a string attribute from the native mesh field template, with an ASCII fallback.
fn copy_template_string(
    destination: usize,
    destination_offset: usize,
    template: usize,
    source_offset: usize,
    fallback: &[u8],
) {
    if template != 0 {
        if let Some(bytes) = engine::read_escadra_bytes(template + source_offset) {
            engine::assign_escadra_bytes(destination + destination_offset, &bytes);
            return;
        }
    }
    engine::assign_escadra_bytes(destination + destination_offset, fallback);
}

/// Builds a textable numeric field styled like the native `ED_MESH_BOX_WIDTH` text field.
fn build_text_field(
    parent: usize,
    name: &[u8],
    width: f32,
    height: f32,
    position: (f32, f32),
    template: usize,
) -> usize {
    let gui = unsafe {
        engine::build_child(
            parent,
            &RootSpec {
                name,
                markup: b"\0",
                width,
                height,
                position,
                stage: BUTTON_STAGE,
                font: FONT_14,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: true,
                clickable: true,
            },
        )
    };
    let Some(gui) = gui else {
        log::warn!("hf_extended_editor: could not build COUPLINGS coordinate field");
        return 0;
    };
    engine::reset_gui_strings(gui);
    engine::clear_sprites(gui);
    copy_template_string(
        gui,
        engine::GUI_BACKNAME,
        template,
        engine::GUI_BACKNAME,
        b"gui_std",
    );
    copy_template_string(
        gui,
        engine::GUI_BACKNAME_FOCUS,
        template,
        engine::GUI_BACKNAME_FOCUS,
        b"gui_std_focus",
    );
    copy_template_string(
        gui,
        engine::GUI_BACKNAME_USE,
        template,
        engine::GUI_BACKNAME_USE,
        b"gui_std_text",
    );
    copy_template_string(
        gui,
        engine::GUI_FONT,
        template,
        engine::GUI_FONT,
        b"dinpro_14_reg",
    );
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    let (font_scale, font_blend, align, shift_x, shift_y, text_color) = if template != 0 {
        (
            mem::f32_or(template + engine::GUI_FONT_SCALE, 1.0),
            mem::u32_or(template + engine::GUI_FONT_BLEND, 2),
            mem::i32_or(template + engine::GUI_ALIGN, 0),
            mem::f32_or(template + engine::GUI_TEXT_SHIFT_X, 4.0),
            mem::f32_or(template + engine::GUI_TEXT_SHIFT_Y, 0.0),
            mem::u32_or(template + GUI_FONT_COLOR, 0x00ff_ffff),
        )
    } else {
        (1.0, 2, 0, 4.0, 0.0, 0x00ff_ffff)
    };
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, font_scale);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, font_blend);
        mem::write::<i32>(gui + engine::GUI_ALIGN, align);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, shift_x);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, shift_y);
        mem::write::<u32>(gui + GUI_FONT_COLOR, text_color);
        mem::write::<u8>(gui + engine::GUI_TEXTABLE, 1);
        mem::write::<u8>(gui + engine::GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + engine::BODY_FOCUSABLE, 1);
    }
    engine::gui_load(gui);
    set_field_text(gui, b"");
    gui
}

fn restyle() {
    let panel = engine::find(PANEL_NAME);
    if panel == 0 {
        log::warn!("hf_extended_editor: ED_SLOTS_PANEL missing; skipping COUPLINGS menu");
        return;
    }
    log::info!(
        "hf_extended_editor: COUPLINGS menu restyle: {} children={}",
        engine::describe(panel),
        engine::children(panel).len()
    );
    let template = engine::find(TEMPLATE_FIELD);
    if template == 0 {
        log::warn!("hf_extended_editor: COUPLINGS template field {TEMPLATE_FIELD:?} missing");
    }

    let section_hdr = build_label(
        panel,
        b"EXED_SLOTS_SECTION\0",
        ROW_W,
        18.0,
        (0.0, SECTION_HDR_Y),
    );
    write_label(
        section_hdr,
        0,
        COLOR_ACTIVE,
        ROW_W - 8.0,
        FONT_14_NAME,
        &cap("COUPLING TOOLS", "EXED_SLOTS_TOOLS"),
    );
    let index_label = build_label(panel, b"EXED_SLOTS_INDEX\0", ROW_W, 20.0, (0.0, INDEX_Y));
    write_label(
        index_label,
        0,
        COLOR_MUTED,
        ROW_W - 8.0,
        FONT_14_NAME,
        &cap("COUPLING", "EXED_SLOTS_COUPLING"),
    );

    let x_caption = build_label(
        panel,
        b"EXED_SLOTS_X_CAP\0",
        CAPTION_W,
        FIELD_H,
        (X_CAPTION_X, COORD_Y),
    );
    write_label(
        x_caption,
        2,
        COLOR_CAPTION,
        CAPTION_W,
        FONT_14_NAME,
        &cap("X", "EXED_SLOTS_X"),
    );
    let y_caption = build_label(
        panel,
        b"EXED_SLOTS_Y_CAP\0",
        CAPTION_W,
        FIELD_H,
        (Y_CAPTION_X, COORD_Y),
    );
    write_label(
        y_caption,
        2,
        COLOR_CAPTION,
        CAPTION_W,
        FONT_14_NAME,
        &cap("Y", "EXED_SLOTS_Y"),
    );
    let x_field = build_text_field(
        panel,
        b"EXED_SLOTS_POINT_X\0",
        FIELD_W,
        FIELD_H,
        (X_FIELD_X, COORD_Y),
        template,
    );
    let y_field = build_text_field(
        panel,
        b"EXED_SLOTS_POINT_Y\0",
        FIELD_W,
        FIELD_H,
        (Y_FIELD_X, COORD_Y),
        template,
    );

    let add_button = make_button(
        panel,
        b"EXED_SLOTS_ADD_BTN\0",
        ADD_BTN_W,
        ADD_BTN_H,
        (ADD_BTN_X, ADD_Y),
        &cap("ADD COUPLING", "EXED_SLOTS_ADD"),
    );

    let state = State {
        panel,
        index_label,
        x_field,
        y_field,
        add_button,
        last_body: usize::MAX,
        last_selected: None,
        point_key: Vec::new(),
    };
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(state);
    log::info!(
        "hf_extended_editor: COUPLINGS menu built: index={index_label:#x} x={x_field:#x} y={y_field:#x} add={add_button:#x}"
    );
    tick();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_number_trims_and_normalises_zero() {
        assert_eq!(format_number(1.46429), "1.46429");
        assert_eq!(format_number(3.5), "3.5");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(f32::NAN), "0");
        assert_eq!(format_number(2.0), "2");
    }

    #[test]
    fn index_label_matches_the_geometry_convention() {
        assert_eq!(index_label_text(Some(0), 4), "0 / 3");
        assert_eq!(index_label_text(Some(3), 4), "3 / 3");
        assert_eq!(index_label_text(None, 4), "- / 3");
        assert_eq!(index_label_text(None, 0), "-");
        assert_eq!(index_label_text(Some(0), 1), "0 / 0");
    }

    #[test]
    fn new_slot_defaults_are_the_vanilla_wildcard_flags() {
        assert_eq!(NEW_SLOT_MASTER, 1);
        assert_eq!(NEW_SLOT_SLAVE, 1);
        assert_eq!(NEW_SLOT_TYPE, 0);
    }

    #[test]
    fn drag_sync_hook_targets_the_recorded_lea() {
        assert_eq!(DRAG_SYNC_STOLEN, [0x48, 0x8d, 0x9a, 0x40, 0x0a, 0x00, 0x00]);
        assert_eq!(DRAG_SYNC_SITE, 0x1_4013_f535);
    }

    #[test]
    fn mode_hook_targets_the_recorded_set_mode_head() {
        assert_eq!(SET_MODE_STOLEN, [0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x08]);
        assert_eq!(SET_MODE_SITE, 0x1_400d_c300);
    }
}
