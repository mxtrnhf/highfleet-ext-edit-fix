//! Native GUI construction and inspection for the 1.163 build.
//!
//! Portions adapted from `hf_manual` v0.1.0 (MIT, Copyright (c) 2026 Duumvir-hf).
//! The construction recipe is the same one `hf_cargo::reset` uses for its fresh panel child:
//! allocate with `New(0xe70)`, run `GUI_DefaultConstructor`, write the shell fields directly (the
//! `+0x2c0` initializer's caller-side stack arguments are unsafe from a Patchy callback), build a
//! 4-gon mesh, register by identifier, attach to the world root or a parent, set the final
//! stage/flags, load the media and lay out the rich label.

use std::sync::Mutex;

use crate::mem;

pub(crate) const IMAGE_BASE: usize = 0x1_4000_0000;
const _: () = assert!(IMAGE_BASE == 0x140000000);

// Functions (Steam 1.163).
const GUI_NEW: usize = 0x1_4033_4094;
const GUI_CONSTRUCTOR: usize = 0x1_4012_a910;
const GUI_FIND_ELEMENT: usize = 0x1_401a_9170;
const GUI_REGISTER: usize = 0x1_4016_36b0;
const STRING_ASSIGN: usize = 0x1_4001_5390;
const GUI_SET_POSITION: usize = 0x1_4005_20b0;
const SET_BACKGROUND: usize = 0x1_4001_be50;
const LAYOUT_TEXT: usize = 0x1_4016_36d0;
const MESH_CONSTRUCTOR: usize = 0x1_4027_e9e0;
const HANDLE_BODY_MESH: usize = 0x1_4001_c300;
const BODY_UPDATE_HUD_MARKERS: usize = 0x1_4002_d7b0;
const MEDIA_RES: usize = 0x1_43a_119e8;
const LOAD_MEDIA: usize = 0x1_4017_0230;
const GUI_LOOKUP_STRING: usize = 0x1_401a_e090;
const GUI_SET_SPRITE_ANIMATION: usize = 0x1_4005_2a10;
const STRING_ASSIGN_LEN: usize = 0x1_4000_56e0;
const STRING_TIDY: usize = 0x1_4000_6d70;
const RESET_GUI_STRINGS: usize = 0x1_4015_cc30;
const OBJECT_ARRAY_DELETE_ALL: usize = 0x1_4004_bb10;
const BODY_GET_INHERITED_STAGE: usize = 0x1_4003_3b00;

const NODE_ADD_SLOT: usize = 0x50;
const GUI_LOAD_SLOT: usize = 0x88;

// Node / Body / Gui fields.
pub(crate) const NODE_STATE: usize = 0x48;
pub(crate) const BODY_MASTER_TARGET: usize = 0x88;
pub(crate) const BODY_CODE: usize = 0x28;
pub(crate) const BODY_POSITION_X: usize = 0x128;
pub(crate) const BODY_POSITION_Y: usize = 0x12c;
/// Stored home position the map panel shake adds its offset to.
pub(crate) const BODY_HOME_X: usize = 0x488;
pub(crate) const BODY_HOME_Y: usize = 0x48c;
pub(crate) const BODY_HITBOX_WIDTH: usize = 0x218;
pub(crate) const BODY_HITBOX_HEIGHT: usize = 0x21c;
pub(crate) const BODY_MESH: usize = 0x1b8;
pub(crate) const BODY_META: usize = 0x1c0;
pub(crate) const BODY_LAYER: usize = 0x1f0;
pub(crate) const BODY_STAGE: usize = 0x8d8;
pub(crate) const NODE_CHILDREN: usize = 0x100;
pub(crate) const BODY_HUD_READY: usize = 0x910;
/// When set, `Body_Draw` renders the body's mesh polygon filled with `BODY_MESH_COLOR`.
pub(crate) const BODY_MESH_RENDER: usize = 0x8ec;
/// ARGB fill for the mesh polygon (alpha is multiplied by computed opacity).
pub(crate) const BODY_MESH_COLOR: usize = 0x8f0;
pub(crate) const BODY_OPACITY: usize = 0x8f8;
pub(crate) const BODY_SPRITES: usize = 0x8c0;
pub(crate) const BODY_GUI: usize = 0x91c;
pub(crate) const BODY_SCALABLE: usize = 0x91d;
pub(crate) const BODY_SHAKE_ENABLED: usize = 0x91e;
pub(crate) const BODY_RENDERLINES: usize = 0x929;
pub(crate) const BODY_SHADOW: usize = 0x944;
pub(crate) const BODY_COMPUTED_OPACITY: usize = 0x98c;
pub(crate) const BODY_AMBIENT: usize = 0xa14;
pub(crate) const BODY_HELP_INDEX: usize = 0xa34;
pub(crate) const BODY_FOCUSABLE: usize = 0xa38;
pub(crate) const BODY_DRAGABLE: usize = 0xa39;
pub(crate) const BODY_SELECTABLE: usize = 0xa3c;
pub(crate) const GUI_IDENTIFIER: usize = 0xa40;
pub(crate) const GUI_IDENTIFIER_LENGTH: usize = 0xa50;
pub(crate) const GUI_IDENTIFIER_CAPACITY: usize = 0xa58;
pub(crate) const GUI_REGISTRY_CELL: usize = 0xba8;
pub(crate) const GUI_CLICKABLE: usize = 0xca0;
pub(crate) const GUI_CHECKABLE: usize = 0xca1;
pub(crate) const GUI_TEXTABLE: usize = 0xca2;
pub(crate) const GUI_TEXT: usize = 0xca8;
pub(crate) const GUI_NOTE: usize = 0xce8;
pub(crate) const GUI_VALUE_STR: usize = 0xa60;
pub(crate) const GUI_RICH_LABEL_LENGTH: usize = 0xd18;
pub(crate) const GUI_RICH_LABEL: usize = 0xd08;
pub(crate) const GUI_RICH_LABEL_CAPACITY: usize = 0xd20;
pub(crate) const GUI_LABEL_VECTOR: usize = 0xd28;
pub(crate) const GUI_LABEL_VECTOR_END: usize = 0xd30;
pub(crate) const GUI_LABEL_VECTOR_CAPACITY: usize = 0xd38;
pub(crate) const GUI_TEXT_WIDTH: usize = 0xd70;
pub(crate) const GUI_TEXT_HEIGHT: usize = 0xd74;
pub(crate) const GUI_GLYPH_COUNT: usize = 0xd7c;
pub(crate) const GUI_LABEL_COLOUR: usize = 0xd84;
/// Legacy `Gui` fields used by the main-tools restyle: value names for the state `Distortion`
/// resources, the resolved `TextGrid` handle and the `Panel` top-hat name.
pub(crate) const GUI_BACKNAME: usize = 0xab8;
pub(crate) const GUI_BACKNAME_FOCUS: usize = 0xad8;
pub(crate) const GUI_BACKNAME_USE: usize = 0xaf8;
pub(crate) const GUI_MEDIA_HANDLE: usize = 0xb78;
pub(crate) const GUI_FONT: usize = 0xd88;
pub(crate) const GUI_FONT_SCALE: usize = 0xda8;
pub(crate) const GUI_FONT_BLEND: usize = 0xdac;
/// Set on `GL_GLOSSARY` children created by `Gui_LayoutText`.
pub(crate) const GUI_GLOSSARY_LINK: usize = 0xe04;
pub(crate) const GUI_ALIGN: usize = 0xdb4;
pub(crate) const GUI_TEXT_SHIFT_X: usize = 0xdbc;
pub(crate) const GUI_TEXT_SHIFT_Y: usize = 0xdc0;
pub(crate) const BODY_DENSITY: usize = 0x1d0;
pub(crate) const BODY_SCALE_X: usize = 0x920;
pub(crate) const BODY_SCALE_Y: usize = 0x924;
pub(crate) const BODY_INTERACTIVE_OPACITY: usize = 0xca4;
pub(crate) const BODY_FRAME_STAMP: usize = 0x958;
pub(crate) const BODY_SCREEN_X: usize = 0x95c;
pub(crate) const BODY_SCREEN_Y: usize = 0x960;

// Sprite node fields.
pub(crate) const SPRITE_POS_X: usize = 0x58;
pub(crate) const SPRITE_POS_Y: usize = 0x5c;
pub(crate) const SPRITE_SCALE_X: usize = 0x68;
pub(crate) const SPRITE_SCALE_Y: usize = 0x6c;
pub(crate) const SPRITE_ANIM: usize = 0x78;
pub(crate) const SPRITE_STAGE_OFFSET: usize = 0x114;

// Animation cell fields (hgeAnimation, 0x1c8 bytes).
pub(crate) const ANIM_COLOUR: usize = 0x118;
pub(crate) const ANIM_TEXTURE: usize = 0x160;
pub(crate) const ANIM_BLEND: usize = 0x168;
pub(crate) const ANIM_EXTENT_X: usize = 0x188;
pub(crate) const ANIM_EXTENT_Y: usize = 0x18c;
pub(crate) const ANIM_ORIGIN_X: usize = 0x198;
pub(crate) const ANIM_ORIGIN_Y: usize = 0x19c;
pub(crate) const ANIM_FRAMES: usize = 0x1c0;

/// The world root pointer global: `*0x147fc6f88` is the `Level_m_world` GUI node.
const GLOBAL_NODE: usize = 0x1_47fc_6f88;
/// `GUI_ELEMENTS` sentinel and count.
const GUI_ELEMENTS: usize = 0x1_43a_13ac8;
const GUI_ELEMENTS_COUNT: usize = 0x1_43a_13ad0;

const GUI_SIZE: usize = 0xe70;
const MESH_SIZE: usize = 0x58;
const MESH_SIDES: i32 = 4;
const MESH_VERTEX: f32 = 0.707_106_77;
const NAME_SIZE: usize = 0x20;
const SCAN_SLACK: usize = 24;
const SCAN_MIN: usize = 256;
const SCAN_MAX: usize = 4096;

const SHOWN: i32 = 2;
/// `Body_ConfigureGuiShell`'s meta value plus bits 0 and 2.
const GUI_META: u64 = 0x8_0000_0000_0005;

type NewFn = unsafe extern "C" fn(usize) -> *mut u8;
type ConstructorFn = unsafe extern "C" fn(*mut u8, usize) -> *mut u8;
type MeshConstructorFn = unsafe extern "C" fn(*mut u8) -> *mut u8;
type HandleMeshFn = unsafe extern "C" fn(*mut u8, i32, f32, f32);
type FindFn = unsafe extern "C" fn(*const u8) -> usize;
type AssignFn = unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8;
type SetPositionFn = unsafe extern "C" fn(*mut u8, *const f32);
type SetBgFn = unsafe extern "C" fn(*mut u8, i32, *const u8, f32, u8, i32) -> *mut u8;
type LayoutTextFn = unsafe extern "C" fn(*mut u8, *mut u8);
type AddFn = unsafe extern "C" fn(*mut u8, *mut u8, usize, usize);
type MarkersFn = unsafe extern "C" fn(*mut u8, u8);
type CallFn = unsafe extern "C" fn(*mut u8);

/// An `EscadraName` (32 bytes, 8-aligned) that `Gui_LayoutText` may free.
#[repr(C, align(8))]
struct NameBuffer([u8; NAME_SIZE]);

static MARKUP: Mutex<NameBuffer> = Mutex::new(NameBuffer([0; NAME_SIZE]));

/// The world root pointer (`Level_m_world`), or `0`.
pub(crate) fn world_root() -> usize {
    mem::live_pointer(GLOBAL_NODE)
}

/// `FindGuiElement(name)` (active elements only).
pub(crate) fn find(name: &[u8]) -> usize {
    let find: FindFn = unsafe { std::mem::transmute(GUI_FIND_ELEMENT) };
    // SAFETY: `name` is a NUL-terminated static.
    unsafe { find(name.as_ptr()) }
}

/// Reads a `Gui` identifier into a lossy string.
pub(crate) fn name_of(gui: usize) -> String {
    if gui == 0 || !mem::readable(gui + GUI_IDENTIFIER, NAME_SIZE) {
        return String::new();
    }
    let length = mem::u64_or(gui + GUI_IDENTIFIER_LENGTH, 0) as usize;
    if length == 0 || length > 512 {
        return String::new();
    }
    let capacity = mem::u64_or(gui + GUI_IDENTIFIER_CAPACITY, 0) as usize;
    let buffer = if capacity < 16 {
        gui + GUI_IDENTIFIER
    } else {
        mem::pointer(gui + GUI_IDENTIFIER)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return String::new();
    }
    // SAFETY: just proved readable for `length` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Compares an element's identifier to a NUL-terminated constant without allocating.
pub(crate) fn name_is(gui: usize, name: &[u8]) -> bool {
    let address = gui + GUI_IDENTIFIER;
    if gui == 0 || !mem::readable(address, NAME_SIZE) {
        return false;
    }
    let expected = name.len().saturating_sub(1);
    let length = mem::u64_or(address + 0x10, usize::MAX as u64) as usize;
    if length != expected {
        return false;
    }
    let capacity = mem::u64_or(address + 0x18, 0) as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return false;
    }
    // SAFETY: just proved readable for `length`.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    bytes == &name[..expected]
}

/// Direct children from the Node sentinel list at `+0x100` (bounded walk).
pub(crate) fn children(gui: usize) -> Vec<usize> {
    let mut result = Vec::new();
    if gui == 0 || !mem::readable(gui + NODE_CHILDREN, 0x10) {
        return result;
    }
    let sentinel = mem::pointer(gui + NODE_CHILDREN);
    if sentinel == 0 || !mem::readable(sentinel, 0x18) {
        return result;
    }
    let mut node = mem::pointer(sentinel);
    for _ in 0..512 {
        if node == sentinel {
            break;
        }
        if node == 0 || !mem::readable(node, 0x18) {
            break;
        }
        let child = mem::pointer(node + 0x10);
        if child != 0 {
            result.push(child);
        }
        node = mem::pointer(node);
    }
    result
}

/// Complete walk of `GUI_ELEMENTS` (active and hidden), or `None` when incomplete.
pub(crate) fn all_elements() -> Option<Vec<usize>> {
    let head = mem::pointer(GUI_ELEMENTS);
    if head == 0 || !mem::readable(head, 0x18) {
        return None;
    }
    let count = mem::u64_or(GUI_ELEMENTS_COUNT, 0) as usize;
    let limit = count.saturating_add(SCAN_SLACK).clamp(SCAN_MIN, SCAN_MAX);

    let mut elements = Vec::new();
    let mut node = mem::pointer(head);
    for _ in 0..limit {
        if node == head {
            return Some(elements);
        }
        if !mem::readable(node, 0x18) {
            return None;
        }
        let gui = mem::pointer(node + 0x10);
        if gui == 0 || !mem::readable(gui, 8) {
            return None;
        }
        elements.push(gui);
        node = mem::pointer(node);
    }
    None
}

/// `+0x48`, or `None` when unreadable.
pub(crate) fn state(gui: usize) -> Option<i32> {
    (gui != 0 && mem::readable(gui + NODE_STATE, 4)).then(|| mem::i32_or(gui + NODE_STATE, 0))
}

pub(crate) fn show(gui: usize) {
    if gui != 0 && state(gui) != Some(SHOWN) {
        unsafe { mem::write::<i32>(gui + NODE_STATE, SHOWN) };
    }
}

pub(crate) fn hide(gui: usize) {
    if gui != 0 && state(gui) != Some(0) {
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
    }
}

pub(crate) fn position(gui: usize) -> (f32, f32) {
    (
        mem::f32_or(gui + BODY_POSITION_X, f32::NAN),
        mem::f32_or(gui + BODY_POSITION_Y, f32::NAN),
    )
}

pub(crate) fn size(gui: usize) -> (f32, f32) {
    (
        mem::f32_or(gui + BODY_HITBOX_WIDTH, f32::NAN),
        mem::f32_or(gui + BODY_HITBOX_HEIGHT, f32::NAN),
    )
}

pub(crate) fn opacity(gui: usize) -> f32 {
    mem::f32_or(gui + BODY_OPACITY, f32::NAN)
}

/// Moves a live element through `setXposYpos` (`+0x128/+0x12c`).
pub(crate) fn place(gui: usize, x: f32, y: f32) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let set: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let position = [x, y];
    // SAFETY: the caller passes a live GUI; the vector pointer is local memory.
    unsafe { set(gui as *mut u8, position.as_ptr()) };
}

/// Re-lays an element's rich label from raw markup bytes. The wrapper adds the trailing NUL
/// required by the engine's C-string input assignment if the caller did not include one.
///
/// # Safety
///
/// `element` must be a live `Gui` on the game thread.
pub(crate) unsafe fn layout_markup(element: usize, markup: &[u8]) {
    let mut buffer = MARKUP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let name = buffer.0.as_mut_ptr() as usize;
    let owned = (markup.last() != Some(&0)).then(|| {
        let mut terminated = Vec::with_capacity(markup.len() + 1);
        terminated.extend_from_slice(markup);
        terminated.push(0);
        terminated
    });
    let bytes = owned.as_deref().unwrap_or(markup);
    // SAFETY: the temporary is the engine's EscadraName layout input and is NUL-terminated.
    unsafe { assign(name, bytes) };
    let layout: LayoutTextFn = unsafe { std::mem::transmute(LAYOUT_TEXT) };
    // SAFETY: `name` points at a live EscadraName; the layout owns and tidies it.
    unsafe { layout(element as *mut u8, name as *mut u8) };
}

/// Resolves an animation by name through `Media_res`.
pub(crate) fn animation(name: &str) -> usize {
    if name.is_empty() || name.len() > 128 {
        return 0;
    }
    let media = mem::pointer(MEDIA_RES);
    if media == 0 {
        return 0;
    }
    let mut terminated = Vec::with_capacity(name.len() + 1);
    terminated.extend_from_slice(name.as_bytes());
    terminated.push(0);
    let load: unsafe extern "C" fn(usize, *const u8) -> usize =
        unsafe { std::mem::transmute(LOAD_MEDIA) };
    // SAFETY: `media` is the game's resource manager, the name is NUL-terminated.
    unsafe { load(media, terminated.as_ptr()) }
}

/// Intrinsic size of a loaded animation, or `None` when it is missing or has no extent.
pub(crate) fn animation_extent(anim: usize) -> Option<(f32, f32)> {
    if anim == 0 {
        return None;
    }
    let x = mem::f32_or(anim + ANIM_EXTENT_X, 0.0);
    let y = mem::f32_or(anim + ANIM_EXTENT_Y, 0.0);
    (x > 0.0 && y > 0.0).then_some((x, y))
}

/// Replaces the element's first sprite animation with `name`, loads it, and sets its scale.
/// Returns `false` when there is no first sprite or the name cannot be represented.
pub(crate) fn set_background_animation(gui: usize, name: &str, scale: f32) -> bool {
    if gui == 0 || name.is_empty() || name.len() > 128 {
        return false;
    }
    let Ok(name) = std::ffi::CString::new(name) else {
        return false;
    };
    let set: unsafe extern "C" fn(*mut u8, *const i8, i32, u8, f32) -> usize =
        unsafe { std::mem::transmute(GUI_SET_SPRITE_ANIMATION) };
    // SAFETY: the element is a live Gui and the name is NUL-terminated.
    let sprite = unsafe { set(gui as *mut u8, name.as_ptr(), 0, 0, 0.0) };
    if sprite == 0 {
        return false;
    }
    unsafe {
        mem::write::<f32>(sprite + SPRITE_SCALE_X, scale);
        mem::write::<f32>(sprite + SPRITE_SCALE_Y, scale);
    }
    true
}

/// Clears the legacy GUI state names and the resolved `TextGrid` handle (`resetGuiStrings`).
pub(crate) fn reset_gui_strings(gui: usize) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let reset: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(RESET_GUI_STRINGS) };
    // SAFETY: `gui` is a live element on the game thread.
    unsafe { reset(gui as *mut u8) };
}

/// Releases every background sprite in the element's sprite vector (`ObjectArray_DeleteAll`).
pub(crate) fn clear_sprites(gui: usize) {
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        return;
    }
    let clear: unsafe extern "C" fn(usize) =
        unsafe { std::mem::transmute(OBJECT_ARRAY_DELETE_ALL) };
    // SAFETY: `gui` is a live element on the game thread.
    unsafe { clear(gui) };
}

/// Effective stage after walking the master chain (`Body_GetInheritedStage(gui, 0)`).
pub(crate) fn effective_stage(gui: usize) -> i32 {
    if gui == 0 || !mem::readable(gui, 0x8dc) {
        return 0;
    }
    let inherited: unsafe extern "C" fn(usize, i32) -> i32 =
        unsafe { std::mem::transmute(BODY_GET_INHERITED_STAGE) };
    // SAFETY: `gui` is a live Body on the game thread.
    unsafe { inherited(gui, 0) }
}

/// Adds one background sprite fitted to `(width, height)` and returns it.
///
/// Unlike `set_background_animation`, this appends a fresh `Sprite` (the native `SetBackground_`
/// is `Body_AddSprite`) and resolves the animation first so a missing resource is logged instead
/// of drawing nothing. Clear existing sprites before calling when replacing an element's look.
pub(crate) fn add_background_fit(
    gui: usize,
    animation_name: &str,
    width: f32,
    height: f32,
) -> Option<usize> {
    if gui == 0 || animation_name.is_empty() || animation_name.len() > 128 {
        return None;
    }
    let anim = animation(animation_name);
    if anim == 0 {
        log::warn!("hf_extended_editor: background animation '{animation_name}' is not loaded");
        return None;
    }
    let (extent_x, extent_y) = animation_extent(anim).unwrap_or((0.0, 0.0));
    let Ok(name) = std::ffi::CString::new(animation_name) else {
        return None;
    };
    let add: unsafe extern "C" fn(*mut u8, i32, *const i8, f32, u8, i32) -> usize =
        unsafe { std::mem::transmute(SET_BACKGROUND) };
    // SAFETY: `gui` is a live element; `name` is NUL-terminated.
    let sprite = unsafe { add(gui as *mut u8, 0, name.as_ptr(), -1.0, 0, -1) };
    if sprite == 0 {
        return None;
    }
    let scale_x = if extent_x > 0.0 {
        width / extent_x
    } else {
        1.0
    };
    let scale_y = if extent_y > 0.0 {
        height / extent_y
    } else {
        1.0
    };
    unsafe {
        mem::write::<f32>(sprite + SPRITE_SCALE_X, scale_x);
        mem::write::<f32>(sprite + SPRITE_SCALE_Y, scale_y);
    }
    Some(sprite)
}

/// `Body::b2f` (Box2D fixture) and `Body::b2b` (Box2D body) pointers.
const BODY_FIXTURE: usize = 0x168;
const BODY_B2BODY: usize = 0x178;
/// `b2Body::DestroyFixture(b2Fixture*)` and `Body::CreateFixture(Body* owner)`.
const B2BODY_DESTROY_FIXTURE: usize = 0x1_4031_9e80;
const BODY_CREATE_FIXTURE: usize = 0x1_4004_b530;

/// Rebuilds a live GUI element's 4-gon shell mesh and hitbox to `(width, height)`.
///
/// Root GUI bodies also carry a Box2D fixture built from the mesh at native build time;
/// `Body_PickAtPoint` requires a point to pass both the `+0x218/+0x21c` rectangle and that
/// fixture, so a resized Panel keeps its old pick/drag box unless the fixture is recreated.
pub(crate) fn resize_gui(gui: usize, width: f32, height: f32) {
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        return;
    }
    let handle: HandleMeshFn = unsafe { std::mem::transmute(HANDLE_BODY_MESH) };
    // SAFETY: `gui` is a live Body with its own mesh; same call `CreateShell`/`build_mesh` use.
    unsafe {
        handle(
            gui as *mut u8,
            MESH_SIDES,
            width * MESH_VERTEX,
            height * MESH_VERTEX,
        );
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, height);
    }
    rebuild_fixture(gui);
}

/// Recreates a root GUI body's Box2D fixture from its rebuilt mesh.
fn rebuild_fixture(gui: usize) {
    let fixture = mem::pointer(gui + BODY_FIXTURE);
    if fixture == 0 {
        // Child GUI elements are not reflected as Box2D bodies and have no fixture.
        return;
    }
    // A root child of Level_m_world owns its own b2Body; a Frame-owned child uses its master's.
    let mut body = mem::pointer(gui + BODY_B2BODY);
    let mut owner = gui;
    if body == 0 {
        let master = mem::pointer(gui + BODY_MASTER_TARGET);
        if master != 0 {
            body = mem::pointer(master + BODY_B2BODY);
            owner = master;
        }
    }
    if body == 0 {
        return;
    }
    // SAFETY: `body` is the live b2Body that owns `fixture`.
    unsafe {
        let destroy: unsafe extern "C" fn(*mut u8, *mut u8) =
            std::mem::transmute(B2BODY_DESTROY_FIXTURE);
        destroy(body as *mut u8, fixture as *mut u8);
        mem::write::<usize>(gui + BODY_FIXTURE, 0);
    }
    // SAFETY: same owner Body_Reflect used; the mesh was rebuilt above.
    let create: unsafe extern "C" fn(*mut u8, *mut u8) -> bool =
        unsafe { std::mem::transmute(BODY_CREATE_FIXTURE) };
    let ok = unsafe { create(gui as *mut u8, owner as *mut u8) };
    log::info!(
        "hf_extended_editor: rebuilt resized GUI Box2D fixture gui={gui:#x} owner={owner:#x} ok={ok}"
    );
}

/// Calls the element's `+0x88` load virtual (reload background sprites and media).
pub(crate) fn gui_load(gui: usize) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let vtable = mem::pointer(gui);
    if vtable == 0 {
        return;
    }
    let load_address = mem::pointer(vtable + GUI_LOAD_SLOT);
    if load_address == 0 {
        return;
    }
    let load: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(load_address) };
    // SAFETY: `gui` is a live element on the game thread.
    unsafe { load(gui as *mut u8) };
}

/// Resolves a localized string key through `Gui_LookupStringByKey`; the returned bytes are the
/// engine's own single-byte glyph bytes (CP1251 for Russian), preserved verbatim.
pub(crate) fn lookup_string_raw(key: &str) -> Option<Vec<u8>> {
    let mut terminated = Vec::with_capacity(key.len() + 1);
    terminated.extend_from_slice(key.as_bytes());
    terminated.push(0);
    #[repr(C, align(8))]
    struct NameBuffer([u8; 0x20]);
    let mut output = NameBuffer([0; 0x20]);
    let lookup: unsafe extern "C" fn(*mut u8, *const u8) =
        unsafe { std::mem::transmute(GUI_LOOKUP_STRING) };
    // SAFETY: output is a writable EscadraName-sized buffer; key is NUL-terminated.
    unsafe { lookup(output.0.as_mut_ptr(), terminated.as_ptr()) };

    // The output is an EscadraName: inline bytes or heap pointer, length at +0x10, capacity +0x18.
    let length = u64::from_le_bytes(output.0[0x10..0x18].try_into().unwrap_or([0; 8])) as usize;
    let capacity = u64::from_le_bytes(output.0[0x18..0x20].try_into().unwrap_or([0; 8])) as usize;
    let bytes = if length > 0 && length <= 1 << 24 {
        let buffer = if capacity < 16 {
            output.0.as_ptr() as usize
        } else {
            usize::from_le_bytes(output.0[0..8].try_into().unwrap_or([0; 8]))
        };
        if buffer != 0 && mem::readable(buffer, length) {
            // SAFETY: just proved readable for `length` bytes.
            Some(unsafe { std::slice::from_raw_parts(buffer as *const u8, length) }.to_vec())
        } else {
            None
        }
    } else {
        None
    };

    let tidy: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(STRING_TIDY) };
    // SAFETY: output is a live initialized EscadraName on this stack frame.
    unsafe { tidy(output.0.as_mut_ptr()) };
    bytes
}

/// Reads an `EscadraString`/`EscadraName` at `address` as raw bytes without UTF-8 conversion.
pub(crate) fn read_escadra_bytes(address: usize) -> Option<Vec<u8>> {
    if address == 0 || !mem::readable(address, 0x20) {
        return None;
    }
    let length = mem::u64_or(address + 0x10, 0) as usize;
    if length > 1 << 24 {
        return None;
    }
    let capacity = mem::u64_or(address + 0x18, 0) as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || (length > 0 && !mem::readable(buffer, length)) {
        return None;
    }
    if length == 0 {
        return Some(Vec::new());
    }
    // SAFETY: just proved readable for `length` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    Some(bytes.to_vec())
}

/// Writes raw single-byte glyph bytes into a fresh/uninitialized `EscadraName` destination,
/// matching `CopyEscadraName`'s SSO layout for short strings and heap allocation for long ones.
pub(crate) fn write_fresh_escadra_bytes(destination: usize, bytes: &[u8]) -> bool {
    if destination == 0 || !mem::readable(destination, 0x20) || bytes.len() > 1 << 20 {
        return false;
    }
    if bytes.len() < 16 {
        unsafe {
            mem::write::<u64>(destination + 0x10, bytes.len() as u64);
            mem::write::<u64>(destination + 0x18, 0xf);
            std::ptr::write_bytes(destination as *mut u8, 0, 16);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), destination as *mut u8, bytes.len());
        }
        return true;
    }
    unsafe {
        mem::write::<u64>(destination + 0x10, 0);
        mem::write::<u64>(destination + 0x18, 0);
    }
    assign_escadra_bytes(destination, bytes)
}

/// Replaces an `EscadraString` at `destination` with raw single-byte glyph bytes.
pub(crate) fn assign_escadra_bytes(destination: usize, bytes: &[u8]) -> bool {
    if destination == 0 || bytes.len() > 1 << 20 {
        return false;
    }
    let mut terminated = Vec::with_capacity(bytes.len() + 1);
    terminated.extend_from_slice(bytes);
    terminated.push(0);
    let assign: unsafe extern "C" fn(usize, *const u8, usize) =
        unsafe { std::mem::transmute(STRING_ASSIGN_LEN) };
    // SAFETY: destination is a live EscadraString on the game thread; the pointer is local.
    unsafe { assign(destination, terminated.as_ptr(), bytes.len()) };
    true
}

/// Describes an animation object's draw-relevant fields.
pub(crate) fn animation_report(anim: usize) -> String {
    if anim == 0 {
        return "null".to_string();
    }
    format!(
        "anim={anim:#x} tex={:#x} blend={:#x} extent={:.0}x{:.0} hotspot={:.0},{:.0} colour={:#x} frames={}",
        mem::pointer(anim + ANIM_TEXTURE),
        mem::u32_or(anim + ANIM_BLEND, 0),
        mem::f32_or(anim + ANIM_EXTENT_X, 0.0),
        mem::f32_or(anim + ANIM_EXTENT_Y, 0.0),
        mem::f32_or(anim + ANIM_ORIGIN_X, 0.0),
        mem::f32_or(anim + ANIM_ORIGIN_Y, 0.0),
        mem::u32_or(anim + ANIM_COLOUR, 0),
        mem::i32_or(anim + ANIM_FRAMES, 0),
    )
}

/// Geometry and flags for a fresh root-level GUI.
pub(crate) struct RootSpec<'a> {
    pub name: &'a [u8],
    pub markup: &'a [u8],
    pub width: f32,
    pub height: f32,
    pub position: (f32, f32),
    pub stage: i32,
    pub font: &'a [u8],
    pub scale: f32,
    pub background: Option<&'a [u8]>,
    pub sprite_scale: f32,
    pub focusable: bool,
    pub clickable: bool,
}

/// Builds one fresh native `Gui` attached to the world root.
///
/// # Safety
///
/// Called on the game thread while the world root is alive.
pub(crate) unsafe fn build_root(spec: &RootSpec<'_>) -> Option<usize> {
    let root = world_root();
    if root == 0 {
        log::error!(
            "hf_extended_editor manual: world root is null; cannot build {}",
            String::from_utf8_lossy(spec.name)
        );
        return None;
    }

    let new: NewFn = unsafe { std::mem::transmute(GUI_NEW) };
    let constructor: ConstructorFn = unsafe { std::mem::transmute(GUI_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_SIZE) };
    if raw.is_null() {
        return None;
    }
    let gui = unsafe { constructor(raw, 0) } as usize;
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        return None;
    }

    unsafe { assign(gui + GUI_IDENTIFIER, spec.name) };
    unsafe {
        write_shell_flags(gui, spec);
        build_mesh(gui, spec.width, spec.height);
    }

    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let requested = [spec.position.0, spec.position.1];
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    // Register by identifier; registration recomputes the box from the mesh.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    unsafe {
        mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0);
        register(gui as *mut u8);
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, spec.width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, spec.height);
    }

    // Attach to the world root (same parent as NOTE_MINI_PNL).
    let vtable = unsafe { mem::read::<usize>(gui) };
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(vtable + NODE_ADD_SLOT)) };
    unsafe { add(root as *mut u8, gui as *mut u8, 0, 0) };
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    unsafe {
        mem::write::<i32>(gui + BODY_STAGE, spec.stage);
        mem::write::<i32>(gui + BODY_LAYER, 0);
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, u8::from(spec.clickable));
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<u8>(gui + BODY_FOCUSABLE, u8::from(spec.focusable));

        assign(gui + GUI_FONT, spec.font);
        mem::write::<f32>(gui + GUI_FONT_SCALE, 1.0);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);

        if let Some(background) = spec.background {
            let set: SetBgFn = std::mem::transmute(SET_BACKGROUND);
            set(gui as *mut u8, 0, background.as_ptr(), -1.0, 0, -1);
            let sprites_begin = mem::pointer(gui + BODY_SPRITES);
            if sprites_begin != 0 {
                let sprite = mem::pointer(sprites_begin);
                if sprite != 0 {
                    mem::write::<f32>(sprite + SPRITE_SCALE_X, spec.sprite_scale);
                    mem::write::<f32>(sprite + SPRITE_SCALE_Y, spec.sprite_scale);
                }
            }
        }

        // Set the ready byte and register the body's sprite/text markers.
        let markers: MarkersFn = std::mem::transmute(BODY_UPDATE_HUD_MARKERS);
        markers(gui as *mut u8, 1);
    }

    if find(spec.name) != gui {
        log::error!(
            "hf_extended_editor manual: fresh element '{}' was built but not registered; hiding it",
            String::from_utf8_lossy(&spec.name[..spec.name.len().saturating_sub(1)])
        );
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }

    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };
    unsafe { layout_markup(gui, spec.markup) };

    if mem::f32_or(gui + BODY_SCALE_X, 0.0) == 0.0 {
        // `Text_DrawRichLabel` multiplies a non-scalable label by scale.x; New is malloc.
        unsafe {
            mem::write::<f32>(gui + BODY_SCALE_X, spec.scale);
            mem::write::<f32>(gui + BODY_SCALE_Y, spec.scale);
        }
    }
    Some(gui)
}

/// Builds one fresh native `Gui` attached to `parent` instead of the world root; `spec.position`
/// is local to the parent.
///
/// # Safety
///
/// Called on the game thread while `parent` is a live GUI node.
pub(crate) unsafe fn build_child(parent: usize, spec: &RootSpec<'_>) -> Option<usize> {
    if parent == 0 || !mem::readable(parent, 0x18) {
        log::error!(
            "hf_extended_editor child: parent is not a live GUI for {}",
            String::from_utf8_lossy(spec.name)
        );
        return None;
    }

    let new: NewFn = unsafe { std::mem::transmute(GUI_NEW) };
    let constructor: ConstructorFn = unsafe { std::mem::transmute(GUI_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_SIZE) };
    if raw.is_null() {
        return None;
    }
    let gui = unsafe { constructor(raw, 0) } as usize;
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        return None;
    }

    unsafe { assign(gui + GUI_IDENTIFIER, spec.name) };
    unsafe {
        write_shell_flags(gui, spec);
        build_mesh(gui, spec.width, spec.height);
    }

    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let requested = [spec.position.0, spec.position.1];
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    // Register by identifier; registration recomputes the box from the mesh.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    unsafe {
        mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0);
        register(gui as *mut u8);
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, spec.width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, spec.height);
    }

    // Attach to the live parent node; the position remains local to that parent.
    let parent_vtable = unsafe { mem::read::<usize>(parent) };
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(parent_vtable + NODE_ADD_SLOT)) };
    unsafe { add(parent as *mut u8, gui as *mut u8, 0, 0) };
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    unsafe {
        mem::write::<i32>(gui + BODY_STAGE, spec.stage);
        mem::write::<i32>(gui + BODY_LAYER, 0);
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, u8::from(spec.clickable));
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<u8>(gui + BODY_FOCUSABLE, u8::from(spec.focusable));

        assign(gui + GUI_FONT, spec.font);
        mem::write::<f32>(gui + GUI_FONT_SCALE, 1.0);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);

        if let Some(background) = spec.background {
            let set: SetBgFn = std::mem::transmute(SET_BACKGROUND);
            set(gui as *mut u8, 0, background.as_ptr(), -1.0, 0, -1);
            let sprites_begin = mem::pointer(gui + BODY_SPRITES);
            if sprites_begin != 0 {
                let sprite = mem::pointer(sprites_begin);
                if sprite != 0 {
                    mem::write::<f32>(sprite + SPRITE_SCALE_X, spec.sprite_scale);
                    mem::write::<f32>(sprite + SPRITE_SCALE_Y, spec.sprite_scale);
                }
            }
        }

        let markers: MarkersFn = std::mem::transmute(BODY_UPDATE_HUD_MARKERS);
        markers(gui as *mut u8, 1);
    }

    if find(spec.name) != gui {
        log::error!(
            "hf_extended_editor child: fresh element '{}' was built but not registered; hiding it",
            String::from_utf8_lossy(&spec.name[..spec.name.len().saturating_sub(1)])
        );
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }

    let vtable = unsafe { mem::read::<usize>(gui) };
    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };
    unsafe { layout_markup(gui, spec.markup) };

    if mem::f32_or(gui + BODY_SCALE_X, 0.0) == 0.0 {
        unsafe {
            mem::write::<f32>(gui + BODY_SCALE_X, spec.scale);
            mem::write::<f32>(gui + BODY_SCALE_Y, spec.scale);
        }
    }
    Some(gui)
}

unsafe fn write_shell_flags(gui: usize, spec: &RootSpec<'_>) {
    unsafe {
        mem::write::<u64>(gui + BODY_META, GUI_META);
        mem::write::<u8>(gui + BODY_GUI, 1);
        mem::write::<u8>(gui + BODY_SCALABLE, 0);
        mem::write::<u8>(gui + BODY_SHAKE_ENABLED, 0);
        mem::write::<u8>(gui + BODY_RENDERLINES, 0);
        mem::write::<f32>(gui + BODY_SHADOW, 0.0);
        mem::write::<f32>(gui + BODY_AMBIENT, 1.0);
        mem::write::<f32>(gui + BODY_OPACITY, 1.0);
        mem::write::<f32>(gui + BODY_COMPUTED_OPACITY, 1.0);
        mem::write::<i32>(gui + BODY_HELP_INDEX, 1);
        mem::write::<u8>(gui + BODY_DRAGABLE, 0);
        mem::write::<u8>(gui + BODY_SELECTABLE, 0);
        mem::write::<f32>(gui + BODY_SCALE_X, spec.scale);
        mem::write::<f32>(gui + BODY_SCALE_Y, spec.scale);
        mem::write::<u32>(gui + GUI_FONT_BLEND, 2);
        mem::write::<u32>(gui + GUI_LABEL_COLOUR, 0);
        mem::write::<f32>(gui + BODY_INTERACTIVE_OPACITY, 0.0);
        // Native `Body_ConfigureGuiShell` builds its shell with density 0.0 (`CreateShell`), which
        // makes `Body_IsStatic` true; otherwise `Body_Reflect` creates a dynamic Box2D body for a
        // root child and gravity drags the GUI down whenever the map is unpaused.
        mem::write::<f32>(gui + BODY_DENSITY, 0.0);
    }
}

unsafe fn build_mesh(gui: usize, width: f32, height: f32) {
    let new: NewFn = unsafe { std::mem::transmute(GUI_NEW) };
    let constructor: MeshConstructorFn = unsafe { std::mem::transmute(MESH_CONSTRUCTOR) };
    let raw = unsafe { new(MESH_SIZE) };
    if raw.is_null() {
        return;
    }
    let mesh = unsafe { constructor(raw) };
    if mesh.is_null() {
        return;
    }
    unsafe { mem::write::<usize>(gui + BODY_MESH, mesh as usize) };

    let handle: HandleMeshFn = unsafe { std::mem::transmute(HANDLE_BODY_MESH) };
    // Position 3 -> XMM2 (xDir), position 4 -> XMM3 (yDir).
    unsafe {
        handle(
            gui as *mut u8,
            MESH_SIDES,
            width * MESH_VERTEX,
            height * MESH_VERTEX,
        )
    };
}

unsafe fn assign(destination: usize, text: &[u8]) {
    let assign: AssignFn = unsafe { std::mem::transmute(STRING_ASSIGN) };
    unsafe { assign(destination as *mut u8, text.as_ptr()) };
}

/// A compact snapshot of a GUI for probe logs.
pub(crate) fn describe(gui: usize) -> String {
    let (x, y) = position(gui);
    let (w, h) = size(gui);
    format!(
        "{} state={} pos=({x:.1},{y:.1}) size={w:.0}x{h:.0} stage={} layer={} opacity={:.2} master={:#x} reg={:#x}",
        name_of(gui),
        state(gui).unwrap_or(-1),
        mem::i32_or(gui + BODY_STAGE, 0),
        mem::i32_or(gui + BODY_LAYER, 0),
        opacity(gui),
        mem::pointer(gui + BODY_MASTER_TARGET),
        mem::pointer(gui + GUI_REGISTRY_CELL),
    )
}

/// Number of sprites and the first sprite's animation handle.
pub(crate) fn sprite_summary(gui: usize) -> String {
    let begin = mem::pointer(gui + BODY_SPRITES);
    let end = mem::pointer(gui + BODY_SPRITES + 8);
    let count = if begin != 0 && end > begin {
        (end - begin) / 8
    } else {
        0
    };
    if count == 0 {
        return "sprites=0".to_string();
    }
    let sprite = mem::pointer(begin);
    if sprite == 0 {
        return format!("sprites={count} first=null");
    }
    format!(
        "sprites={count} first={sprite:#x} anim={:#x} stageOffset={} scale=({:.2},{:.2})",
        mem::pointer(sprite + SPRITE_ANIM),
        mem::i32_or(sprite + SPRITE_STAGE_OFFSET, 0),
        mem::f32_or(sprite + SPRITE_SCALE_X, 0.0),
        mem::f32_or(sprite + SPRITE_SCALE_Y, 0.0),
    )
}

/// Measured rich-label text width of a live element after `layout_markup`.
pub(crate) fn text_width(gui: usize) -> f32 {
    mem::i32_or(gui + GUI_TEXT_WIDTH, 0) as f32
}

/// Measured rich-label text height of a live element after `layout_markup`.
pub(crate) fn text_height(gui: usize) -> f32 {
    mem::i32_or(gui + GUI_TEXT_HEIGHT, 0) as f32
}

/// Calls `Body_UpdateHudMarkers(gui, initialise)` directly. Pass `1` after creating or re-staging
/// a GUI element outside the normal builder flow so the per-frame marker/focus rebuild includes
/// it (in particular `GL_GLOSSARY` children created by `Gui_LayoutText`).
pub(crate) fn update_hud_markers(gui: usize, initialise: u8) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let markers: MarkersFn = unsafe { std::mem::transmute(BODY_UPDATE_HUD_MARKERS) };
    // SAFETY: gui is a live Body on the game thread.
    unsafe { markers(gui as *mut u8, initialise) };
}

pub(crate) const GLOSSARY_NAME: &[u8] = b"GL_GLOSSARY\0";

/// Kills every live `GL_GLOSSARY` child of `gui` before its rich label is laid out again.
pub(crate) fn clear_glossary_children(gui: usize) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    for child in children(gui) {
        if !name_is(child, GLOSSARY_NAME) || state(child).unwrap_or(0) == 0 {
            continue;
        }
        let vtable = mem::pointer(child);
        let kill_address = if vtable == 0 {
            0
        } else {
            mem::pointer(vtable + 0x48)
        };
        if kill_address == 0 {
            continue;
        }
        let kill: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(kill_address) };
        // SAFETY: child is a live attached GUI node on the game thread; vtable+0x48 is Body_Kill.
        unsafe { kill(child as *mut u8) };
    }
}

/// Raises every live `GL_GLOSSARY` child of a rich label just above the label's effective stage,
/// makes it opaque and focusable/clickable, and runs the HUD marker pass for hover and click.
pub(crate) fn raise_glossary_children(gui: usize) -> usize {
    if gui == 0 || !mem::readable(gui, 8) {
        return 0;
    }
    let parent_effective = effective_stage(gui);
    let target = (parent_effective + 1).min(0x45);
    let mut raised = 0;
    for child in children(gui) {
        if !name_is(child, GLOSSARY_NAME) || state(child).unwrap_or(0) == 0 {
            continue;
        }
        let raw_stage = mem::i32_or(child + BODY_STAGE, 0);
        let child_effective = effective_stage(child);
        let inherited = child_effective - raw_stage;
        let new_raw_stage = target - inherited;
        // SAFETY: child is a live GUI node attached to the rich label on the game thread.
        unsafe {
            mem::write::<i32>(child + BODY_STAGE, new_raw_stage);
            mem::write::<f32>(child + BODY_OPACITY, 1.0);
            mem::write::<f32>(child + BODY_COMPUTED_OPACITY, 1.0);
            let meta = mem::u64_or(child + BODY_META, 0);
            mem::write::<u64>(child + BODY_META, meta | 0x5);
            mem::write::<u8>(child + BODY_FOCUSABLE, 1);
            mem::write::<u8>(child + GUI_CLICKABLE, 1);
        }
        show(child);
        update_hud_markers(child, 1);
        raised += 1;
    }
    raised
}

/// Re-lays a rich label after killing its previous `GL_GLOSSARY` children, then raises the new
/// links. Use for every rich label that can be re-laid out while the editor is running.
///
/// # Safety
///
/// `element` must be a live `Gui` on the game thread.
pub(crate) unsafe fn relayout_markup_with_glossary(element: usize, markup: &[u8]) {
    clear_glossary_children(element);
    // SAFETY: the caller passes a live element.
    unsafe { layout_markup(element, markup) };
    raise_glossary_children(element);
}

/// Shows or hides a label together with its direct `GL_GLOSSARY` children so collapsed panels
/// do not leave a stale link or tooltip behind.
pub(crate) fn set_visible_with_glossary(gui: usize, visible: bool) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    if visible {
        show(gui);
    } else {
        hide(gui);
    }
    for child in children(gui) {
        if !name_is(child, GLOSSARY_NAME) {
            continue;
        }
        if visible {
            show(child);
        } else {
            hide(child);
        }
    }
}

/// Sums the local positions of every Body ancestor above `parent` (its master chain). The
/// `~0e` rich-label directive subtracts only the label's own local position from the unprojected
/// text cursor, so a `GL_GLOSSARY` child of a label nested under a moved panel lands offset by
/// the ancestors' positions.
pub(crate) fn ancestor_offset(parent: usize) -> (f32, f32) {
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    if parent == 0 || !mem::readable(parent + BODY_MASTER_TARGET, 8) {
        return (x, y);
    }
    let mut node = mem::pointer(parent + BODY_MASTER_TARGET);
    for _ in 0..16 {
        if node == 0 || !mem::readable(node, 0x130) {
            break;
        }
        // SAFETY: just proved readable for the fixed Body prefix.
        let code = unsafe { mem::read::<u8>(node + BODY_CODE) };
        if code & 0xf != 0xf {
            break;
        }
        x += mem::f32_or(node + BODY_POSITION_X, 0.0);
        y += mem::f32_or(node + BODY_POSITION_Y, 0.0);
        node = mem::pointer(node + BODY_MASTER_TARGET);
    }
    (x, y)
}

static GLOSSARY_FIX_LOG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Rewrites the `~0e` equation result in place for a `GL_GLOSSARY` child: removes the ancestor
/// offset that `Text_ProcessTildeDirectives` leaves in the child's local position.
pub(crate) unsafe fn correct_glossary_position(
    child: usize,
    parent: usize,
    x: *mut f32,
    y: *mut f32,
) {
    if child == 0 || parent == 0 || x.is_null() || y.is_null() {
        return;
    }
    if !mem::readable(child, 0xe08)
        || mem::u8_or(child + GUI_GLOSSARY_LINK, 0) == 0
        || !name_is(child, b"GL_GLOSSARY\0")
    {
        return;
    }
    let (ax, ay) = ancestor_offset(parent);
    if ax == 0.0 && ay == 0.0 {
        return;
    }
    // SAFETY: x and y point at the two floats staged by the call-site prelude on the game thread.
    unsafe {
        *x -= ax;
        *y -= ay;
    }
    let seen = GLOSSARY_FIX_LOG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if seen < 8 {
        log::info!(
            "hf_extended_editor: GL_GLOSSARY child {child:#x} position corrected by ({ax:.1},{ay:.1})"
        );
    }
}

/// Rich-label report: byte length, measured size, glyph count and animation-vector handles.
pub(crate) fn label_summary(gui: usize) -> String {
    let length = mem::u64_or(gui + GUI_RICH_LABEL_LENGTH, 0);
    let vector = mem::pointer(gui + GUI_LABEL_VECTOR);
    let vector_end = mem::pointer(gui + GUI_LABEL_VECTOR_END);
    let mut handles = Vec::new();
    if vector != 0 && vector_end > vector {
        let count = ((vector_end - vector) / 8).min(16);
        for index in 0..count {
            handles.push(mem::pointer(vector + index * 8));
        }
    }
    let handle_text = handles
        .iter()
        .map(|handle| format!("{handle:#x}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "label chars={length} size={}x{} glyphs={} anims=[{handle_text}]",
        mem::i32_or(gui + GUI_TEXT_WIDTH, 0),
        mem::i32_or(gui + GUI_TEXT_HEIGHT, 0),
        mem::i32_or(gui + GUI_GLYPH_COUNT, 0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_constants_are_the_1163_ones() {
        assert_eq!(GUI_IDENTIFIER, 0xa40);
        assert_eq!(GUI_RICH_LABEL_LENGTH, 0xd18);
        assert_eq!(GUI_LABEL_VECTOR, 0xd28);
        assert_eq!(BODY_STAGE, 0x8d8);
        assert_eq!(BODY_STATE_OFFSET, 0x48);
        assert_eq!(SPRITE_SCALE_X, 0x68);
    }

    #[test]
    fn ancestor_offset_sums_body_masters_above_the_parent() {
        let mut parent = vec![0u8; 0x140];
        let mut panel = vec![0u8; 0x140];
        let mut root = vec![0u8; 0x140];
        let parent_base = parent.as_mut_ptr() as usize;
        let panel_base = panel.as_mut_ptr() as usize;
        let root_base = root.as_mut_ptr() as usize;
        unsafe {
            mem::write::<u8>(panel_base + BODY_CODE, 0xf);
            mem::write::<f32>(panel_base + BODY_POSITION_X, -690.0);
            mem::write::<f32>(panel_base + BODY_POSITION_Y, 97.5);
            mem::write::<usize>(panel_base + BODY_MASTER_TARGET, root_base);
            mem::write::<u8>(root_base + BODY_CODE, 0xf);
            mem::write::<f32>(root_base + BODY_POSITION_X, 3.0);
            mem::write::<f32>(root_base + BODY_POSITION_Y, -4.0);
            mem::write::<usize>(parent_base + BODY_MASTER_TARGET, panel_base);
        }
        let offset = ancestor_offset(parent_base);
        assert_eq!(offset, (-687.0, 93.5));
    }

    const BODY_STATE_OFFSET: usize = NODE_STATE;
}
