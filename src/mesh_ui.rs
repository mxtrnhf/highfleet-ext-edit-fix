//! GEOMETRY panel additions: selected mesh point index, body-local point coordinate editing,
//! an on-click polygon area/perimeter readout and a two-index distance calculator.
//!
//! Mesh vertices live in `Body+0x1b8 -> Mesh` (`+0x48` vertices, `+0x50` count) in body-local
//! coordinates, the same values `parts.seria` serializes. `ED_MESH_PIN` widgets are the
//! world-space handles for those vertices, created and reordered in lockstep with the vertex
//! array; the editor's normal selection tool puts selected pins in the active selection vector
//! returned by `0x1400db090` (vector at `0x1403ef3a0` while `DAT_1403ef370` is set in pin modes).
//! Resolving the last selected pin against the pin ring (`0x1403ef410..0x1403ef418`) gives the
//! selected vertex index.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_MESH_PANEL\0";
const TEMPLATE_FIELD: &[u8] = b"ED_MESH_BOX_WIDTH\0";
const POINTS_SLIDER: &[u8] = b"ED_MESH_CIRCLE_POINTS\0";

// Native editor addresses (Steam 1.163, base 0x140000000).
const GET_TOP_ELEMENT: usize = 0x1_400d_b0b0;
const SELECTED_VECTOR: usize = 0x1_400d_b090;
const PIN_RING_BEGIN: usize = 0x1_403e_f410;
const PIN_RING_END: usize = 0x1_403e_f418;
const NODE_SET_PART_ARRAY: usize = 0x1_4001_db50;

const LINK_STRIDE: usize = 0x18;
const LINK_BODY: usize = 0x8;
const SELECTION_STRIDE: usize = 0x18;
const SELECTION_BODY: usize = 0x8;
const MAX_ENTRIES: usize = 256;
const MAX_VERTICES: usize = 500;

const BODY_MASTER: usize = 0x88;
const BODY_MESH: usize = 0x1b8;
const MESH_VERTICES: usize = 0x48;
const MESH_COUNT: usize = 0x50;
const BODY_VTABLE_REFLECT: usize = 0x90;
const BODY_VTABLE_DESTROY_PHYSICS: usize = 0x98;
const BODY_VTABLE_LOCAL_TO_WORLD: usize = 0xe8;

const GUI_VALUE: usize = 0xa80;
const GUI_MIN: usize = 0xa84;
const GUI_MAX: usize = 0xa88;
const GUI_FONT_COLOR: usize = 0xa8c;
const GUI_VALUE_STR: usize = engine::GUI_VALUE_STR;
const GUI_IS_EDITING: usize = 0xc98;
const GUI_SET_TEXT_AND_VALUE_SLOT: usize = 0x2e8;
const GUI_SET_VALUE_SLOT: usize = 0x2f0;

/// Native `ED_MESH_CIRCLE_POINTS` slider limit (Box2D polygon fixtures hold at most 8 vertices).
const POINTS_LIMIT: f32 = 8.0;
/// Body-local to "block" unit conversion used by `Editor_GenerateMesh` (`25/7`).
pub(crate) const MESH_UNIT: f32 = 3.571425;

const FONT_14: &[u8] = b"dinpro_14_reg\0";
const FONT_14_NAME: &str = "dinpro_14_reg";
const COLOR_WHITE: u32 = 0xffff_ffff;
const COLOR_MUTED: u32 = 0xff90_a4ae;
const COLOR_ACTIVE: u32 = 0xffff_d54f;
const COLOR_CAPTION: u32 = 0xffb0_bec5;

const OVERLAY_STAGE: i32 = 4;
const BUTTON_STAGE: i32 = 5;

// Local centre coordinates of the 500x845 ED_MESH_PANEL; native controls end near y=-191.
const ROW_W: f32 = 460.0;
const SECTION_HDR_Y: f32 = -168.0;
const INDEX_Y: f32 = -143.0;
const COORD_Y: f32 = -110.0;
const MEASURE_Y: f32 = -72.0;
const AREA_Y: f32 = -38.0;
const PERIM_Y: f32 = -14.0;
const DIST_SECTION_Y: f32 = 16.0;
const DIST_INPUT_Y: f32 = 46.0;
const DIST_BTN_Y: f32 = 84.0;
const DIST_RESULT_Y: f32 = 120.0;
const CAPTION_W: f32 = 28.0;
const FIELD_W: f32 = 124.0;
const FIELD_H: f32 = 26.0;
const X_CAPTION_X: f32 = -162.0;
const X_FIELD_X: f32 = -81.0;
const Y_CAPTION_X: f32 = 33.0;
const Y_FIELD_X: f32 = 114.0;
const INDEX_CAPTION_W: f32 = 74.0;
const INDEX_FIELD_W: f32 = 80.0;
const INDEX_1_CAPTION_X: f32 = -138.0;
const INDEX_1_FIELD_X: f32 = -56.0;
const INDEX_2_CAPTION_X: f32 = 53.0;
const INDEX_2_FIELD_X: f32 = 135.0;
const MEASURE_BTN_W: f32 = 260.0;
const MEASURE_BTN_H: f32 = 30.0;
const MEASURE_BTN_X: f32 = -100.0;

struct State {
    panel: usize,
    index_label: usize,
    x_field: usize,
    y_field: usize,
    measure_button: usize,
    area_label: usize,
    perim_label: usize,
    index1_field: usize,
    index2_field: usize,
    distance_button: usize,
    distance_label: usize,
    last_body: usize,
    last_selected: Option<usize>,
    point_key: Vec<u8>,
    area_key: Vec<u8>,
    perim_key: Vec<u8>,
    distance_key: Vec<u8>,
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

/// Active editor selection vector sentinel (`0x1403ef3a0` in pin modes, else `0x1403ef3d0`).
fn active_selection_vector() -> usize {
    let get: unsafe extern "C" fn() -> usize = unsafe { std::mem::transmute(SELECTED_VECTOR) };
    // SAFETY: the routine only reads the editor globals on the game thread.
    unsafe { get() }
}

/// Mesh pins currently in the editor pin ring, in vertex order.
fn pin_ring() -> Vec<usize> {
    let begin = mem::pointer(PIN_RING_BEGIN);
    let end = mem::pointer(PIN_RING_END);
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

/// Index into `pins` of the last selected mesh pin in the active selection vector.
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

/// Live mesh object pointer for `body`, validated readable.
fn mesh_pointer(body: usize) -> usize {
    if body == 0 || !mem::readable(body + BODY_MESH, 8) {
        return 0;
    }
    let mesh = mem::pointer(body + BODY_MESH);
    if mesh == 0 || !mem::readable(mesh, MESH_COUNT + 4) {
        0
    } else {
        mesh
    }
}

/// Vertex count of the body mesh, clamped to the engine's polygon draw limit.
fn mesh_count(body: usize) -> usize {
    let mesh = mesh_pointer(body);
    if mesh == 0 {
        return 0;
    }
    mem::i32_or(mesh + MESH_COUNT, 0).clamp(0, MAX_VERTICES as i32) as usize
}

/// Copies every mesh vertex as a body-local `(x, y)` pair.
fn read_mesh_points(body: usize) -> Vec<[f32; 2]> {
    let mesh = mesh_pointer(body);
    if mesh == 0 {
        return Vec::new();
    }
    let count = mesh_count(body);
    if count == 0 {
        return Vec::new();
    }
    let vertices = mem::pointer(mesh + MESH_VERTICES);
    if vertices == 0 || !mem::readable(vertices, count * 8) {
        return Vec::new();
    }
    (0..count)
        .map(|index| {
            [
                mem::f32_or(vertices + index * 8, 0.0),
                mem::f32_or(vertices + index * 8 + 4, 0.0),
            ]
        })
        .collect()
}

fn read_vertex(body: usize, index: usize) -> Option<[f32; 2]> {
    let mesh = mesh_pointer(body);
    if mesh == 0 {
        return None;
    }
    let count = mesh_count(body);
    if index >= count {
        return None;
    }
    let vertices = mem::pointer(mesh + MESH_VERTICES);
    if vertices == 0 || !mem::readable(vertices, (index + 1) * 8) {
        return None;
    }
    Some([
        mem::f32_or(vertices + index * 8, 0.0),
        mem::f32_or(vertices + index * 8 + 4, 0.0),
    ])
}

unsafe fn call_vtable_slot(this: usize, offset: usize) {
    let vtable = mem::pointer(this);
    if vtable == 0 {
        return;
    }
    let function = mem::pointer(vtable + offset);
    if function == 0 {
        return;
    }
    // SAFETY: `function` is the live Body virtual at `offset`; `this` is the live Body.
    let call: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(function) };
    unsafe { call(this) };
}

unsafe fn local_to_world(body: usize, point: &mut [f32; 2]) {
    let vtable = mem::pointer(body);
    if vtable == 0 {
        return;
    }
    let function = mem::pointer(vtable + BODY_VTABLE_LOCAL_TO_WORLD);
    if function == 0 {
        return;
    }
    // SAFETY: vtable +0xe8 is Body_TransformPointToWorld / get_world_pos, in-place on 8-byte Vec2.
    let transform: unsafe extern "C" fn(usize, *mut [f32; 2]) =
        unsafe { std::mem::transmute(function) };
    unsafe { transform(body, point as *mut [f32; 2]) };
}

/// Writes one body-local vertex, refreshes the derived bounds/physics, and moves its mesh pin.
fn set_vertex(body: usize, index: usize, x: f32, y: f32) -> bool {
    let mesh = mesh_pointer(body);
    if mesh == 0 {
        return false;
    }
    let count = mesh_count(body);
    if index >= count {
        return false;
    }
    let mut points = read_mesh_points(body);
    if points.len() != count {
        return false;
    }
    if points[index][0] == x && points[index][1] == y {
        return true;
    }
    points[index] = [x, y];

    let set_part_array: unsafe extern "C" fn(usize, *const [f32; 2], i32) =
        unsafe { std::mem::transmute(NODE_SET_PART_ARRAY) };
    // SAFETY: `points` is a live (x, y) array of `count` pairs; Node_SetPartArray copies it and
    // recomputes the body's mesh bounds (Body_ComputeMeshBounds via vtable +0x1f8).
    unsafe { set_part_array(body, points.as_ptr(), count as i32) };

    // Mirror Editor_ArrangePinsByAngle's refresh: attached bodies rebuild their physics fixture.
    if mem::pointer(body + BODY_MASTER) != 0 {
        unsafe {
            call_vtable_slot(body, BODY_VTABLE_DESTROY_PHYSICS);
            call_vtable_slot(body, BODY_VTABLE_REFLECT);
        }
    }

    let pins = pin_ring();
    for (pin_index, &pin) in pins.iter().enumerate().take(count) {
        if pin == 0 {
            continue;
        }
        let mut world = points[pin_index];
        // SAFETY: body is live and `world` is a local Vec2 pair.
        unsafe { local_to_world(body, &mut world) };
        engine::place(pin, world[0], world[1]);
    }
    true
}

/// `Editor_GenerateMesh`'s block conversion: 1 block == 25/7 mesh units.
pub(crate) fn area_in_blocks(area_units: f32) -> f32 {
    area_units / (MESH_UNIT * MESH_UNIT)
}

/// Native panel pixels per block (`25 px` is approximately 1 block).
pub(crate) const PIXELS_PER_BLOCK: f32 = 25.0;

/// Block-unit length from a mesh-unit length (distance or perimeter).
pub(crate) fn length_in_blocks(length_units: f32) -> f32 {
    length_units / MESH_UNIT
}

/// Block-unit perimeter from mesh-unit perimeter.
pub(crate) fn perimeter_in_blocks(perimeter_units: f32) -> f32 {
    length_in_blocks(perimeter_units)
}

/// Native panel pixel length from a mesh-unit length (`25 px` per block).
pub(crate) fn length_in_pixels(length_units: f32) -> f32 {
    length_in_blocks(length_units) * PIXELS_PER_BLOCK
}

/// Native panel square-pixel area from a mesh-unit area (`25 px` per block).
pub(crate) fn area_in_pixels2(area_units: f32) -> f32 {
    area_in_blocks(area_units) * PIXELS_PER_BLOCK * PIXELS_PER_BLOCK
}

/// Euclidean distance between two mesh points in mesh units.
pub(crate) fn point_distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] as f64 - a[0] as f64;
    let dy = b[1] as f64 - a[1] as f64;
    (dx * dx + dy * dy).sqrt() as f32
}

/// Parses a non-negative decimal mesh point index from a text field's bytes.
pub(crate) fn parse_mesh_index(bytes: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\0');
    text.parse::<usize>().ok()
}

/// Absolute polygon area in mesh units squared (shoelace formula).
pub(crate) fn polygon_area(points: &[[f32; 2]]) -> f32 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut twice = 0.0_f64;
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        twice += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
    }
    (twice.abs() * 0.5) as f32
}

/// Closed polygon perimeter in mesh units.
pub(crate) fn polygon_perimeter(points: &[[f32; 2]]) -> f32 {
    if points.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0_f64;
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        let dx = b[0] as f64 - a[0] as f64;
        let dy = b[1] as f64 - a[1] as f64;
        total += (dx * dx + dy * dy).sqrt();
    }
    total as f32
}

/// Formats a mesh coordinate with up to five decimals and no trailing zeroes.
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

pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() {
        log::error!("hf_extended_editor: GEOMETRY menu restyle panicked");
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
            log::error!("hf_extended_editor: GEOMETRY menu click panicked");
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
    if element == state.measure_button {
        if button == 1 {
            measure_mesh(state);
        }
        return true;
    }
    if element == state.distance_button {
        if button == 1 {
            measure_distance(state);
        }
        return true;
    }
    false
}

/// Computes area and perimeter once for a GEOMETRY button click (never per frame).
fn measure_mesh(state: &mut State) {
    let body = top_body();
    let points = read_mesh_points(body);
    let area = polygon_area(&points);
    let perimeter = polygon_perimeter(&points);
    let area_blocks = area_in_blocks(area);
    let area_px2 = area_in_pixels2(area);
    let perimeter_blocks = perimeter_in_blocks(perimeter);
    let perimeter_px = length_in_pixels(perimeter);

    let area_word = cap("AREA", "EXED_MESH_AREA");
    let perimeter_word = cap("PERIMETER", "EXED_MESH_PERIMETER");
    let unit2 = cap("mesh units^2", "EXED_MESH_UNIT2");
    let block2 = cap("blocks^2", "EXED_MESH_BLOCK2");
    let px2 = cap("px^2", "EXED_MESH_PX2");
    let unit1 = cap("mesh units", "EXED_MESH_UNIT1");
    let block1 = cap("blocks", "EXED_MESH_BLOCK1");
    let px1 = cap("px", "EXED_MESH_PX");

    let mut area_text = area_word;
    area_text.extend_from_slice(format!(": {area:.2} ").as_bytes());
    area_text.extend_from_slice(&unit2);
    area_text.extend_from_slice(format!(" ({area_blocks:.2} ").as_bytes());
    area_text.extend_from_slice(&block2);
    area_text.extend_from_slice(format!(", {area_px2:.2} ").as_bytes());
    area_text.extend_from_slice(&px2);
    area_text.push(b')');

    let mut perimeter_text = perimeter_word;
    perimeter_text.extend_from_slice(format!(": {perimeter:.2} ").as_bytes());
    perimeter_text.extend_from_slice(&unit1);
    perimeter_text.extend_from_slice(format!(" ({perimeter_blocks:.2} ").as_bytes());
    perimeter_text.extend_from_slice(&block1);
    perimeter_text.extend_from_slice(format!(", {perimeter_px:.2} ").as_bytes());
    perimeter_text.extend_from_slice(&px1);
    perimeter_text.push(b')');

    state.area_key = area_text.clone();
    state.perim_key = perimeter_text.clone();
    write_label(
        state.area_label,
        0,
        COLOR_WHITE,
        ROW_W - 8.0,
        FONT_14_NAME,
        &area_text,
    );
    write_label(
        state.perim_label,
        0,
        COLOR_WHITE,
        ROW_W - 8.0,
        FONT_14_NAME,
        &perimeter_text,
    );
    log::info!(
        "hf_extended_editor: GEOMETRY measure body=0x{body:x} points={} area={area:.4} ({area_blocks:.4} blocks^2, {area_px2:.4} px^2) perimeter={perimeter:.4} ({perimeter_blocks:.4} blocks, {perimeter_px:.4} px)",
        points.len()
    );
}

/// Computes the distance between two indexed mesh vertices once for a DISTANCE button click.
fn measure_distance(state: &mut State) {
    let body = top_body();
    let points = read_mesh_points(body);
    let index1 = read_index_field(state.index1_field);
    let index2 = read_index_field(state.index2_field);
    let distance_word = cap("DISTANCE", "EXED_MESH_DISTANCE");
    let pair = index1
        .zip(index2)
        .filter(|(a, b)| *a < points.len() && *b < points.len());

    let text = match pair {
        Some((a, b)) => {
            let distance = point_distance(points[a], points[b]);
            let distance_blocks = length_in_blocks(distance);
            let distance_px = length_in_pixels(distance);
            let unit1 = cap("mesh units", "EXED_MESH_UNIT1");
            let block1 = cap("blocks", "EXED_MESH_BLOCK1");
            let px1 = cap("px", "EXED_MESH_PX");
            let mut text = distance_word;
            text.extend_from_slice(format!(": {distance:.2} ").as_bytes());
            text.extend_from_slice(&unit1);
            text.extend_from_slice(format!(" ({distance_blocks:.2} ").as_bytes());
            text.extend_from_slice(&block1);
            text.extend_from_slice(format!(", {distance_px:.2} ").as_bytes());
            text.extend_from_slice(&px1);
            text.push(b')');
            log::info!(
                "hf_extended_editor: GEOMETRY distance body=0x{body:x} points={} index1={a} index2={b} distance={distance:.4} ({distance_blocks:.4} blocks, {distance_px:.4} px)",
                points.len()
            );
            text
        }
        None => {
            log::warn!(
                "hf_extended_editor: GEOMETRY distance rejected body=0x{body:x} points={} index1={index1:?} index2={index2:?}",
                points.len()
            );
            let mut text = distance_word;
            text.extend_from_slice(b": -");
            text
        }
    };
    state.distance_key = text.clone();
    write_label(
        state.distance_label,
        0,
        COLOR_WHITE,
        ROW_W - 8.0,
        FONT_14_NAME,
        &text,
    );
}

/// Reads one mesh index input field as a non-negative integer.
fn read_index_field(field: usize) -> Option<usize> {
    if field == 0 {
        return None;
    }
    let bytes = engine::read_escadra_bytes(field + GUI_VALUE_STR)?;
    parse_mesh_index(&bytes)
}

/// True when `gui` is one of the GEOMETRY point coordinate fields.
pub(crate) fn owns_field(gui: usize) -> bool {
    let guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_ref() else {
        return false;
    };
    (state.x_field != 0 && gui == state.x_field)
        || (state.y_field != 0 && gui == state.y_field)
        || (state.index1_field != 0 && gui == state.index1_field)
        || (state.index2_field != 0 && gui == state.index2_field)
}

/// Applies a committed X/Y coordinate field value to the selected mesh point's local vertex.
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
        // The distance index inputs are read when the DISTANCE button is clicked.
        return;
    }
    if !value.is_finite() {
        log::warn!("hf_extended_editor: GEOMETRY rejected non-finite point coordinate");
        return;
    }
    let body = top_body();
    let pins = pin_ring();
    let Some(index) = selected_pin_index(&pins) else {
        log::warn!("hf_extended_editor: GEOMETRY coordinate commit with no selected mesh point");
        return;
    };
    let Some(current) = read_vertex(body, index) else {
        log::warn!(
            "hf_extended_editor: GEOMETRY coordinate commit index {index} is outside the body mesh"
        );
        return;
    };
    let (x, y) = if is_x {
        (value, current[1])
    } else {
        (current[0], value)
    };
    if set_vertex(body, index, x, y) {
        log::info!(
            "hf_extended_editor: GEOMETRY point {index} local=({}, {}) body=0x{body:x}",
            format_number(x),
            format_number(y)
        );
    } else {
        log::warn!("hf_extended_editor: GEOMETRY could not write point {index} of body 0x{body:x}");
    }
}

/// Per-frame refresh of the selected point index and coordinate fields while GEOMETRY is visible.
pub(crate) fn tick() {
    if catch_unwind(AssertUnwindSafe(tick_inner)).is_err() {
        log::error!("hf_extended_editor: GEOMETRY menu tick panicked");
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
        return;
    }

    let body = top_body();
    if body != state.last_body {
        state.last_body = body;
        state.point_key.clear();
        state.area_key.clear();
        state.perim_key.clear();
        state.distance_key.clear();
        write_label(
            state.area_label,
            0,
            COLOR_WHITE,
            ROW_W - 8.0,
            FONT_14_NAME,
            b"",
        );
        write_label(
            state.perim_label,
            0,
            COLOR_WHITE,
            ROW_W - 8.0,
            FONT_14_NAME,
            b"",
        );
        write_label(
            state.distance_label,
            0,
            COLOR_WHITE,
            ROW_W - 8.0,
            FONT_14_NAME,
            b"",
        );
    }

    let count = mesh_count(body);
    let pins = pin_ring();
    let selected = selected_pin_index(&pins).filter(|index| *index < count);
    if selected != state.last_selected {
        state.last_selected = selected;
        log::info!(
            "hf_extended_editor: GEOMETRY selected point {:?} of {count} (pins={} body=0x{body:x})",
            selected,
            pins.len()
        );
    }

    let point_word = cap("POINT", "EXED_MESH_POINT");
    let mut point_text = point_word;
    point_text.extend_from_slice(b": ");
    let max_index = count.saturating_sub(1);
    match (selected, count) {
        (Some(index), _) => {
            point_text.extend_from_slice(format!("{index} / {max_index}").as_bytes());
        }
        (None, total) if total > 0 => {
            point_text.extend_from_slice(format!("- / {max_index}").as_bytes());
        }
        _ => point_text.push(b'-'),
    }
    if point_text != state.point_key && state.index_label != 0 {
        state.point_key = point_text.clone();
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
            &point_text,
        );
    }

    match selected.and_then(|index| read_vertex(body, index)) {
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

fn set_slider_value(slider: usize, value: f32) {
    let vtable = mem::pointer(slider);
    let setter = if vtable != 0 {
        mem::pointer(vtable + GUI_SET_VALUE_SLOT)
    } else {
        0
    };
    if setter != 0 {
        // SAFETY: Slider value setter virtual (Slider_SetValue); slider is a live Slider element.
        let set: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(setter) };
        unsafe { set(slider, value) };
    } else {
        // SAFETY: slider is a live element whose value field is at +0xa80.
        unsafe { mem::write::<f32>(slider + GUI_VALUE, value) };
    }
}

/// Caps the native `ED_MESH_CIRCLE_POINTS` slider at 8 so circles stay a single Box2D polygon.
fn clamp_points_slider() {
    let slider = engine::find(POINTS_SLIDER);
    if slider == 0 {
        log::warn!("hf_extended_editor: GEOMETRY points slider missing");
        return;
    }
    let min = mem::f32_or(slider + GUI_MIN, f32::NAN);
    let max = mem::f32_or(slider + GUI_MAX, f32::NAN);
    let value = mem::f32_or(slider + GUI_VALUE, f32::NAN);
    // SAFETY: slider is the live native slider element on the game thread.
    unsafe {
        if !max.is_finite() || max <= 0.0 || max > POINTS_LIMIT {
            mem::write::<f32>(slider + GUI_MAX, POINTS_LIMIT);
        }
        if min.is_finite() && min > POINTS_LIMIT {
            mem::write::<f32>(slider + GUI_MIN, POINTS_LIMIT);
        }
    }
    let clamped = if !value.is_finite() || value > POINTS_LIMIT {
        let clamped = if value.is_finite() && value > POINTS_LIMIT {
            POINTS_LIMIT
        } else {
            1.0
        };
        set_slider_value(slider, clamped);
        clamped
    } else {
        value
    };
    log::info!(
        "hf_extended_editor: GEOMETRY points slider min={min} max={max} value={value} -> clamped value={clamped} max={}",
        mem::f32_or(slider + GUI_MAX, f32::NAN)
    );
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
        log::warn!("hf_extended_editor: could not build GEOMETRY label");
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
        log::warn!("hf_extended_editor: could not build GEOMETRY button");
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
        log::warn!("hf_extended_editor: could not build GEOMETRY coordinate field");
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
        log::warn!("hf_extended_editor: ED_MESH_PANEL missing; skipping GEOMETRY menu");
        return;
    }
    log::info!(
        "hf_extended_editor: GEOMETRY menu restyle: {} children={}",
        engine::describe(panel),
        engine::children(panel).len()
    );
    clamp_points_slider();
    let template = engine::find(TEMPLATE_FIELD);
    if template == 0 {
        log::warn!("hf_extended_editor: GEOMETRY template field {TEMPLATE_FIELD:?} missing");
    }

    let section_hdr = build_label(
        panel,
        b"EXED_MESH_SECTION_HDR\0",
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
        &cap("POINT TOOLS", "EXED_MESH_SECTION"),
    );
    let index_label = build_label(
        panel,
        b"EXED_MESH_POINT_INDEX\0",
        ROW_W,
        20.0,
        (0.0, INDEX_Y),
    );
    write_label(
        index_label,
        0,
        COLOR_MUTED,
        ROW_W - 8.0,
        FONT_14_NAME,
        &cap("POINT", "EXED_MESH_POINT"),
    );

    let x_caption = build_label(
        panel,
        b"EXED_MESH_X_CAP\0",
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
        &cap("X", "EXED_MESH_X"),
    );
    let y_caption = build_label(
        panel,
        b"EXED_MESH_Y_CAP\0",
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
        &cap("Y", "EXED_MESH_Y"),
    );
    let x_field = build_text_field(
        panel,
        b"EXED_MESH_POINT_X\0",
        FIELD_W,
        FIELD_H,
        (X_FIELD_X, COORD_Y),
        template,
    );
    let y_field = build_text_field(
        panel,
        b"EXED_MESH_POINT_Y\0",
        FIELD_W,
        FIELD_H,
        (Y_FIELD_X, COORD_Y),
        template,
    );

    let measure_button = make_button(
        panel,
        b"EXED_MESH_MEASURE\0",
        MEASURE_BTN_W,
        MEASURE_BTN_H,
        (MEASURE_BTN_X, MEASURE_Y),
        &cap("AREA / PERIMETER", "EXED_MESH_MEASURE"),
    );
    let area_label = build_label(
        panel,
        b"EXED_MESH_AREA_RESULT\0",
        ROW_W,
        20.0,
        (0.0, AREA_Y),
    );
    let perim_label = build_label(
        panel,
        b"EXED_MESH_PERIM_RESULT\0",
        ROW_W,
        20.0,
        (0.0, PERIM_Y),
    );

    let distance_section = build_label(
        panel,
        b"EXED_MESH_DISTANCE_SECTION_HDR\0",
        ROW_W,
        18.0,
        (0.0, DIST_SECTION_Y),
    );
    write_label(
        distance_section,
        0,
        COLOR_ACTIVE,
        ROW_W - 8.0,
        FONT_14_NAME,
        &cap("DISTANCE", "EXED_MESH_DISTANCE_SECTION"),
    );
    let index1_caption = build_label(
        panel,
        b"EXED_MESH_INDEX_1_CAP\0",
        INDEX_CAPTION_W,
        FIELD_H,
        (INDEX_1_CAPTION_X, DIST_INPUT_Y),
    );
    write_label(
        index1_caption,
        2,
        COLOR_CAPTION,
        INDEX_CAPTION_W,
        FONT_14_NAME,
        &cap("INDEX 1", "EXED_MESH_INDEX_1"),
    );
    let index2_caption = build_label(
        panel,
        b"EXED_MESH_INDEX_2_CAP\0",
        INDEX_CAPTION_W,
        FIELD_H,
        (INDEX_2_CAPTION_X, DIST_INPUT_Y),
    );
    write_label(
        index2_caption,
        2,
        COLOR_CAPTION,
        INDEX_CAPTION_W,
        FONT_14_NAME,
        &cap("INDEX 2", "EXED_MESH_INDEX_2"),
    );
    let index1_field = build_text_field(
        panel,
        b"EXED_MESH_INDEX_1_FIELD\0",
        INDEX_FIELD_W,
        FIELD_H,
        (INDEX_1_FIELD_X, DIST_INPUT_Y),
        template,
    );
    set_field_text(index1_field, b"0");
    let index2_field = build_text_field(
        panel,
        b"EXED_MESH_INDEX_2_FIELD\0",
        INDEX_FIELD_W,
        FIELD_H,
        (INDEX_2_FIELD_X, DIST_INPUT_Y),
        template,
    );
    set_field_text(index2_field, b"1");
    let distance_button = make_button(
        panel,
        b"EXED_MESH_DISTANCE_BTN\0",
        MEASURE_BTN_W,
        MEASURE_BTN_H,
        (MEASURE_BTN_X, DIST_BTN_Y),
        &cap("DISTANCE", "EXED_MESH_DISTANCE"),
    );
    let distance_label = build_label(
        panel,
        b"EXED_MESH_DISTANCE_RESULT\0",
        ROW_W,
        20.0,
        (0.0, DIST_RESULT_Y),
    );

    let state = State {
        panel,
        index_label,
        x_field,
        y_field,
        measure_button,
        area_label,
        perim_label,
        index1_field,
        index2_field,
        distance_button,
        distance_label,
        last_body: usize::MAX,
        last_selected: None,
        point_key: Vec::new(),
        area_key: Vec::new(),
        perim_key: Vec::new(),
        distance_key: Vec::new(),
    };
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(state);
    log::info!(
        "hf_extended_editor: GEOMETRY menu built: index={index_label:#x} x={x_field:#x} y={y_field:#x} measure={measure_button:#x} area={area_label:#x} perim={perim_label:#x} index1={index1_field:#x} index2={index2_field:#x} distance_btn={distance_button:#x} distance={distance_label:#x}"
    );
    tick();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_area_and_perimeter_match_a_unit_square() {
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert!((polygon_area(&square) - 4.0).abs() < 1e-5);
        assert!((polygon_perimeter(&square) - 8.0).abs() < 1e-5);
    }

    #[test]
    fn polygon_area_uses_absolute_shoelace_for_clockwise_winding() {
        let triangle = [[0.0, 0.0], [0.0, 3.0], [4.0, 0.0]];
        assert!((polygon_area(&triangle) - 6.0).abs() < 1e-5);
        assert!((polygon_perimeter(&triangle) - 12.0).abs() < 1e-4);
    }

    #[test]
    fn degenerate_polygons_have_zero_area() {
        assert_eq!(polygon_area(&[]), 0.0);
        assert_eq!(polygon_area(&[[0.0, 0.0], [1.0, 1.0]]), 0.0);
        assert_eq!(polygon_perimeter(&[[0.0, 0.0]]), 0.0);
    }

    #[test]
    fn block_conversion_uses_the_native_25_over_7_unit() {
        let square = [
            [0.0, 0.0],
            [MESH_UNIT, 0.0],
            [MESH_UNIT, MESH_UNIT],
            [0.0, MESH_UNIT],
        ];
        let area = polygon_area(&square);
        let perimeter = polygon_perimeter(&square);
        assert!((area_in_blocks(area) - 1.0).abs() < 1e-5);
        assert!((perimeter_in_blocks(perimeter) - 4.0).abs() < 1e-5);
        assert!((area_in_pixels2(area) - 625.0).abs() < 1e-3);
        assert!((length_in_pixels(perimeter) - 100.0).abs() < 1e-4);
    }

    #[test]
    fn format_number_trims_and_normalises_zero() {
        assert_eq!(format_number(1.46429), "1.46429");
        assert_eq!(format_number(3.5), "3.5");
        assert_eq!(format_number(-0.0), "0");
        assert_eq!(format_number(f32::NAN), "0");
        assert_eq!(format_number(2.0), "2");
    }

    #[test]
    fn point_distance_matches_a_three_four_five_triangle() {
        let distance = point_distance([0.0, 0.0], [3.0, 4.0]);
        assert!((distance - 5.0).abs() < 1e-5);
        assert!((length_in_blocks(distance) - 5.0 / MESH_UNIT).abs() < 1e-5);
        assert!((point_distance([2.5, 2.5], [2.5, 2.5])).abs() < 1e-6);
        assert!((length_in_pixels(distance) - 35.0).abs() < 1e-4);
    }

    #[test]
    fn parse_mesh_index_accepts_plain_unsigned_integers() {
        assert_eq!(parse_mesh_index(b"0"), Some(0));
        assert_eq!(parse_mesh_index(b" 7 "), Some(7));
        assert_eq!(parse_mesh_index(b"3\0"), Some(3));
        assert_eq!(parse_mesh_index(b"1.0"), None);
        assert_eq!(parse_mesh_index(b"-1"), None);
        assert_eq!(parse_mesh_index(b""), None);
        assert_eq!(parse_mesh_index(&[0xff]), None);
    }
}
