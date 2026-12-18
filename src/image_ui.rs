//! Searchable animation menu for the extended editor's IMAGE tab.
//!
//! Keeps the native `ED_IMAGE_*` property fields (their per-frame sync and commit live in the
//! engine), moves them into a compact grid, and replaces the two legacy lists and action buttons
//! with explicit sprite rows, a mask-edit target toggle, and a paged searchable animation picker.
//! The native hidden anchors (`ED_IMAGE_SPRITES`, `ED_IMAGE_MASK`) stay active off-panel so the
//! native commit and pin routines keep reading the selected index and mask-edit flag.

use std::ffi::{c_char, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_IMAGE_PANEL\0";
const NATIVE_SPRITES: &[u8] = b"ED_IMAGE_SPRITES\0";
const NATIVE_IMAGES: &[u8] = b"ED_IMAGE_IMAGES\0";
const NATIVE_MASK: &[u8] = b"ED_IMAGE_MASK\0";
const NATIVE_HIDE: [&[u8]; 7] = [
    b"ED_IMAGE_MASK_MESH\0",
    b"ED_IMAGE_MASK_CLEAR\0",
    b"ED_IMAGE_BACKGROUND\0",
    b"ED_IMAGE_MIDGROUND\0",
    b"ED_IMAGE_TILE\0",
    b"ED_IMAGE_ADJUST\0",
    b"ED_IMAGE_RENDERMESH\0",
];

// Native editor addresses (Steam 1.163, base 0x140000000).
const GET_TOP_ELEMENT: usize = 0x1_400d_b0b0;
const GUI_SET_SPRITE_ANIMATION: usize = 0x1_4005_2a10;
const SPRITE_SET_ANIMATION_NAME: usize = 0x1_402e_2030;
const SPRITE_LOAD: usize = 0x1_402d_fef0;
const BODY_SET_CREATURE_SPRITE: usize = 0x1_4005_1f90;
const BODY_ADD_SPRITE: usize = 0x1_4001_be50;
const VECTOR_POINTER_ERASE_AT: usize = 0x1_4004_be50;
const EDITOR_UPDATE_IMAGE_PIN: usize = 0x1_400d_b8e0;
const MEDIA_NAMES_BEGIN: usize = 0x1_403e_f3b8;
const MEDIA_NAMES_END: usize = 0x1_403e_f3c0;

// Body / Sprite / GUI fields.
const BODY_SPRITES: usize = 0x8c0;
const BODY_SPRITES_END: usize = 0x8c8;
const BODY_MASK: usize = 0x8b8;
const BODY_MESH_RENDER: usize = 0x8ec;
const BODY_MESH_COLOR: usize = 0x8f0;
const BODY_MASK_MESH: usize = 0x8f4;
const SPRITE_TYPE: usize = 0x50;
const SPRITE_ANIMATION: usize = 0x78;
const SPRITE_ANIMATION_NAME: usize = 0x90;
const SPRITE_TILE: usize = 0x70;
const SPRITE_ADJUST: usize = 0x71;
const GUI_CHECKED: usize = 0xc7d;
const GUI_VALUE_STR: usize = engine::GUI_VALUE_STR;
const GUI_SET_TEXT_AND_VALUE_SLOT: usize = 0x2e8;
const GUI_EDIT_BACKUP: usize = 0xcc8;

const FONT_14: &[u8] = b"dinpro_14_reg\0";
const FONT_14_NAME: &str = "dinpro_14_reg";
const COLOR_WHITE: u32 = 0xffff_ffff;
const COLOR_MUTED: u32 = 0xff90a4ae;
const COLOR_ACTIVE: u32 = 0xffff_d54f;
const COLOR_CAPTION: u32 = 0xffb0bec5;

const OVERLAY_STAGE: i32 = 4;
const HIT_STAGE: i32 = 3;
const BUTTON_STAGE: i32 = 5;

// Fixed panel layout (local centre coordinates of the 500x845 ED_IMAGE_PANEL).
const SPRITE_ROWS: usize = 5;
const SPRITE_ROW_W: f32 = 436.0;
const SPRITE_ROW_H: f32 = 23.0;
const SPRITE_ROW_YS: [f32; SPRITE_ROWS] = [-348.0, -322.0, -296.0, -270.0, -244.0];
const SPRITE_HEADER_Y: f32 = -374.0;
const SPRITE_HEADER_X: f32 = -150.0;
const SPRITE_HEADER_W: f32 = 170.0;
const SPRITE_PREV_X: f32 = -43.0;
const SPRITE_NEXT_X: f32 = -13.0;
const SPRITE_PAGE_BTN_W: f32 = 24.0;
const SPRITE_PAGE_BTN_H: f32 = 22.0;
const ADD_BTN_X: f32 = 122.0;
const DEL_BTN_X: f32 = 202.0;
const ADD_DEL_W: f32 = 72.0;
const ADD_DEL_H: f32 = 22.0;
const TARGET_LABEL_Y: f32 = -214.0;
const TARGET_LABEL_W: f32 = 460.0;
const TARGET_LABEL_H: f32 = 20.0;
/// Collapsible ADVANCED tools header below the TARGET line.
const ADVANCED_HIT_NAME: &[u8] = b"EXED_IMAGE_ADV_HIT\0";
const ADVANCED_HDR_NAME: &[u8] = b"EXED_IMAGE_ADV_HDR\0";
const ADVANCED_HEADER_Y: f32 = -187.0;
const ADVANCED_HEADER_W: f32 = 460.0;
const ADVANCED_HEADER_H: f32 = 22.0;
const ADVANCED_HEADER_LEFT_X: f32 = -226.0;
const BUTTON_ROW_W: f32 = 108.0;
const BUTTON_ROW_H: f32 = 24.0;
const BUTTON_ROW1_Y: f32 = -160.0;
const BUTTON_ROW2_Y: f32 = -132.0;
const BUTTON_COLS: [f32; 4] = [-171.0, -57.0, 57.0, 171.0];
const BUTTON_COLS3: [f32; 3] = [-114.0, 0.0, 114.0];
/// First field row top when ADVANCED is collapsed / expanded; lower sections shift with it.
const FIELDS_TOP_COLLAPSED: f32 = -168.0;
const FIELDS_TOP_EXPANDED: f32 = -114.0;
const FIELD_W: f32 = 96.0;
const FIELD_H: f32 = 24.0;
const FIELD_CAPTION_W: f32 = 92.0;
const FIELD_ROW_TOP: f32 = 12.0;
const FIELD_ROW_STEP: f32 = 28.0;
const FIELD_COL_X: [f32; 2] = [-54.0, 152.0];
const CAPTION_COL_X: [f32; 2] = [-154.0, 52.0];
/// Offsets below `fields_top` for the animation header, search row and footer.
const ANIM_HEADER_OFFSET: f32 = 154.0;
const ANIM_HEADER_X: f32 = -145.0;
const ANIM_HEADER_W: f32 = 170.0;
const MATCH_LABEL_X: f32 = 125.0;
const MATCH_LABEL_W: f32 = 200.0;
const SEARCH_OFFSET: f32 = 180.0;
const SEARCH_LABEL_X: f32 = -195.0;
const SEARCH_LABEL_W: f32 = 70.0;
const SEARCH_W: f32 = 352.0;
const SEARCH_H: f32 = 26.0;
const SEARCH_FIELD_X: f32 = 20.0;
const SEARCH_CLEAR_X: f32 = 214.0;
const SEARCH_CLEAR_W: f32 = 24.0;
const ANIM_ROWS: usize = 13;
const ANIM_ROW_W: f32 = 460.0;
const ANIM_ROW_H: f32 = 22.0;
const ANIM_FIRST_CENTER_OFFSET: f32 = 206.0;
const ANIM_ROW_STEP: f32 = 23.0;
const ANIM_FOOTER_OFFSET: f32 = 508.0;
const ANIM_FOOTER_X: f32 = 150.0;
const ANIM_PAGE_BTN_W: f32 = 96.0;
const ANIM_PAGE_BTN_H: f32 = 24.0;
const ANIM_PAGE_LABEL_W: f32 = 180.0;

struct FieldSpec {
    id: &'static [u8],
    english: &'static str,
    legacy: &'static str,
    col: usize,
    row: usize,
}

const FIELDS: [FieldSpec; 10] = [
    FieldSpec {
        id: b"ED_IMAGE_STAGE\0",
        english: "STAGE",
        legacy: "EXED_IMAGE_STAGE",
        col: 0,
        row: 0,
    },
    FieldSpec {
        id: b"ED_IMAGE_SHIFTX\0",
        english: "SHIFT X",
        legacy: "EXED_IMAGE_SHIFTX",
        col: 1,
        row: 0,
    },
    FieldSpec {
        id: b"ED_IMAGE_SHIFTY\0",
        english: "SHIFT Y",
        legacy: "EXED_IMAGE_SHIFTY",
        col: 0,
        row: 1,
    },
    FieldSpec {
        id: b"ED_IMAGE_ANGLE\0",
        english: "ANGLE",
        legacy: "EXED_IMAGE_ANGLE",
        col: 1,
        row: 1,
    },
    FieldSpec {
        id: b"ED_IMAGE_SCALEX\0",
        english: "SCALE X",
        legacy: "EXED_IMAGE_SCALEX",
        col: 0,
        row: 2,
    },
    FieldSpec {
        id: b"ED_IMAGE_SCALEY\0",
        english: "SCALE Y",
        legacy: "EXED_IMAGE_SCALEY",
        col: 1,
        row: 2,
    },
    FieldSpec {
        id: b"ED_IMAGE_OPACITY\0",
        english: "OPACITY",
        legacy: "EXED_IMAGE_OPACITY",
        col: 0,
        row: 3,
    },
    FieldSpec {
        id: b"ED_IMAGE_AMBI\0",
        english: "AMBI",
        legacy: "EXED_IMAGE_AMBI",
        col: 1,
        row: 3,
    },
    FieldSpec {
        id: b"ED_IMAGE_ANISPEED\0",
        english: "ANISPEED",
        legacy: "EXED_IMAGE_ANISPEED",
        col: 0,
        row: 4,
    },
    FieldSpec {
        id: b"ED_IMAGE_Z\0",
        english: "Z",
        legacy: "EXED_IMAGE_Z",
        col: 1,
        row: 4,
    },
];

struct Row {
    hitbox: usize,
    label: usize,
}

struct State {
    panel: usize,
    native_sprites: usize,
    native_mask: usize,
    sprite_rows: Vec<Row>,
    anim_rows: Vec<Row>,
    field_handles: Vec<usize>,
    field_captions: Vec<usize>,
    advanced_header_hit: usize,
    advanced_header_label: usize,
    advanced_open: bool,
    anim_header: usize,
    search_label: usize,
    add_button: usize,
    delete_button: usize,
    sprite_prev: usize,
    sprite_next: usize,
    edit_mask_button: usize,
    clear_mask_button: usize,
    mask_mesh_button: usize,
    background_button: usize,
    autotile_button: usize,
    adjust_button: usize,
    show_mesh_button: usize,
    search_field: usize,
    search_clear: usize,
    anim_prev: usize,
    anim_next: usize,
    target_label: usize,
    matches_label: usize,
    page_label: usize,
    search_text: Vec<u8>,
    anim_names: Vec<Vec<u8>>,
    anim_filtered: Vec<usize>,
    anim_page: usize,
    sprite_page: usize,
    selected: usize,
    last_body: usize,
    sprite_rows_key: Vec<u8>,
    anim_rows_key: Vec<u8>,
    target_key: Vec<u8>,
    matches_key: Vec<u8>,
    page_key: Vec<u8>,
    toggle_snapshot: u64,
    toggle_snapshot_valid: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn cap(english: &str, key: &str) -> Vec<u8> {
    locale::localized_caption_keyed(english, key, None)
}

fn cap_existing(english: &str, semantic: &str, legacy: &str) -> Vec<u8> {
    locale::localized_caption_keyed(english, semantic, Some(legacy))
}

/// Allows the native `ED_IMAGE_IMAGES` click branch to replace an existing sprite's animation.
///
/// SAFETY: called from `GUI_ClickFunc` with `dst = &sprite->animationName` and `src` the clicked
/// list item string; both are live on the game thread.
pub(crate) unsafe extern "C" fn native_assign_animation(dst: usize, src: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if dst == 0 || src == 0 {
            return;
        }
        let Some(bytes) = engine::read_escadra_bytes(src) else {
            return;
        };
        let Ok(name) = CString::new(bytes) else {
            return;
        };
        let sprite = dst.wrapping_sub(SPRITE_ANIMATION_NAME);
        if sprite == 0 || !mem::readable(sprite, SPRITE_ANIMATION + 8) {
            return;
        }
        // SAFETY: sprite and name are live for this call.
        unsafe { sprite_set_animation_name(sprite, &name) };
    }));
}

unsafe fn sprite_set_animation_name(sprite: usize, name: &CString) {
    let set: unsafe extern "C" fn(usize, *const c_char, u8) =
        unsafe { std::mem::transmute(SPRITE_SET_ANIMATION_NAME) };
    // SAFETY: sprite is live and name is NUL-terminated.
    unsafe { set(sprite, name.as_ptr(), 0) };
}

unsafe fn sprite_load(sprite: usize) {
    let load: unsafe extern "C" fn(usize) -> bool = unsafe { std::mem::transmute(SPRITE_LOAD) };
    // SAFETY: sprite is a live Sprite on the game thread.
    unsafe { load(sprite) };
}

fn top_body() -> usize {
    let get: unsafe extern "C" fn() -> usize = unsafe { std::mem::transmute(GET_TOP_ELEMENT) };
    // SAFETY: game thread; returns the editor's current top body or null.
    unsafe { get() }
}

fn sprite_count(body: usize) -> usize {
    if body == 0 || !mem::readable(body, BODY_SPRITES_END) {
        return 0;
    }
    let begin = mem::pointer(body + BODY_SPRITES);
    let end = mem::pointer(body + BODY_SPRITES_END);
    if begin == 0 || end <= begin {
        0
    } else {
        (end - begin) / 8
    }
}

fn sprite_ptr(body: usize, index: usize) -> usize {
    let count = sprite_count(body);
    if index >= count {
        return 0;
    }
    let begin = mem::pointer(body + BODY_SPRITES);
    if begin == 0 {
        return 0;
    }
    mem::live_pointer(begin + index * 8)
}

fn sprite_name(sprite: usize) -> Vec<u8> {
    if sprite == 0 {
        return Vec::new();
    }
    engine::read_escadra_bytes(sprite + SPRITE_ANIMATION_NAME).unwrap_or_default()
}

fn update_image_pin(body: usize) {
    if body == 0 {
        return;
    }
    let update: unsafe extern "C" fn(usize) -> u64 =
        unsafe { std::mem::transmute(EDITOR_UPDATE_IMAGE_PIN) };
    // SAFETY: body is the live editor body on the game thread.
    unsafe {
        update(body);
    }
}

/// Assigns `name` to the selected normal sprite, or to the body's mask sprite in mask mode.
fn assign_animation(body: usize, mask_mode: bool, selected: usize, name: &[u8]) -> bool {
    if body == 0 || name.is_empty() {
        return false;
    }
    let Ok(cname) = CString::new(name.to_vec()) else {
        return false;
    };
    if mask_mode {
        let mask = mem::live_pointer(body + BODY_MASK);
        if mask != 0 {
            // SAFETY: mask is a live Sprite; name is NUL-terminated.
            unsafe {
                sprite_set_animation_name(mask, &cname);
                sprite_load(mask);
            }
            return true;
        }
        let create: unsafe extern "C" fn(usize, *const c_char, f32) -> usize =
            unsafe { std::mem::transmute(BODY_SET_CREATURE_SPRITE) };
        // SAFETY: body is live; name is NUL-terminated.
        let created = unsafe { create(body, cname.as_ptr(), 0.0) };
        if created == 0 {
            return false;
        }
        // SAFETY: created is the fresh mask Sprite.
        unsafe { sprite_load(created) };
        true
    } else {
        let set: unsafe extern "C" fn(usize, *const c_char, i32, u8, f32) -> usize =
            unsafe { std::mem::transmute(GUI_SET_SPRITE_ANIMATION) };
        // SAFETY: body is live and index is bounds-checked by the native routine.
        unsafe { set(body, cname.as_ptr(), selected as i32, 0, 0.0) != 0 }
    }
}

fn clear_mask(body: usize) -> bool {
    if body == 0 || mem::live_pointer(body + BODY_MASK) == 0 {
        return false;
    }
    let create: unsafe extern "C" fn(usize, *const c_char, f32) -> usize =
        unsafe { std::mem::transmute(BODY_SET_CREATURE_SPRITE) };
    // SAFETY: body is live; null name clears the mask slot.
    unsafe {
        create(body, std::ptr::null(), 0.0);
    }
    true
}

fn add_sprite(body: usize) -> bool {
    if body == 0 {
        return false;
    }
    let add: unsafe extern "C" fn(usize, i32, *const c_char, f32, u8, i32) -> usize =
        unsafe { std::mem::transmute(BODY_ADD_SPRITE) };
    // SAFETY: body is live; "empty" is a static NUL-terminated name.
    unsafe { add(body, 0, b"empty\0".as_ptr().cast(), -1.0, 0, -1) != 0 }
}

fn delete_sprite(body: usize, index: usize) -> bool {
    if body == 0 {
        return false;
    }
    let erase: unsafe extern "C" fn(usize, i32) -> bool =
        unsafe { std::mem::transmute(VECTOR_POINTER_ERASE_AT) };
    // SAFETY: native routine bounds-checks the index and destroys the removed Sprite.
    unsafe { erase(body, index as i32) }
}

fn load_animation_names() -> Vec<Vec<u8>> {
    let begin = mem::pointer(MEDIA_NAMES_BEGIN);
    let end = mem::pointer(MEDIA_NAMES_END);
    if begin == 0 || end <= begin {
        log::warn!(
            "hf_extended_editor: IMAGE animations list missing (begin={begin:#x} end={end:#x})"
        );
        return Vec::new();
    }
    let count = ((end - begin) / 0x20).min(20000);
    let mut names = Vec::with_capacity(count);
    for index in 0..count {
        if let Some(bytes) = engine::read_escadra_bytes(begin + index * 0x20) {
            if !bytes.is_empty() {
                names.push(bytes);
            }
        }
    }
    log::info!(
        "hf_extended_editor: IMAGE animation list loaded {} name(s)",
        names.len()
    );
    names
}

fn fold_byte(byte: u8) -> u8 {
    match byte {
        b'A'..=b'Z' => byte + 0x20,
        0xC0..=0xDF => byte + 0x20,
        0xA8 => 0xB8,
        _ => byte,
    }
}

fn build_tokens(query: &[u8]) -> Vec<Vec<u8>> {
    let mut tokens = Vec::new();
    for part in query.split(|byte| byte.is_ascii_whitespace()) {
        if part.is_empty() {
            continue;
        }
        tokens.push(part.iter().map(|&byte| fold_byte(byte)).collect());
    }
    tokens
}

fn contains_folded(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window.iter().zip(needle).all(|(&h, &n)| fold_byte(h) == n))
}

fn filter_names(names: &[Vec<u8>], query: &[u8]) -> Vec<usize> {
    let tokens = build_tokens(query);
    if tokens.is_empty() {
        return (0..names.len()).collect();
    }
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| tokens.iter().all(|token| contains_folded(name, token)))
        .map(|(index, _)| index)
        .collect()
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
    // SAFETY: field is the live search element and the temporary is NUL-terminated.
    unsafe {
        let set: unsafe extern "C" fn(*mut u8, *const u8) = std::mem::transmute(set_fn);
        set(field as *mut u8, terminated.as_ptr());
    }
}

pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() {
        log::error!("hf_extended_editor: IMAGE menu restyle panicked");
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
            log::error!("hf_extended_editor: IMAGE menu click panicked");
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
    if element == state.advanced_header_hit {
        if button == 1 {
            state.advanced_open = !state.advanced_open;
            apply_layout(state);
            log::info!(
                "hf_extended_editor: IMAGE ADVANCED -> {}",
                if state.advanced_open {
                    "expanded"
                } else {
                    "collapsed"
                }
            );
        }
        return true;
    }
    if !state.advanced_open
        && [
            state.background_button,
            state.autotile_button,
            state.adjust_button,
            state.show_mesh_button,
            state.edit_mask_button,
            state.clear_mask_button,
            state.mask_mesh_button,
        ]
        .contains(&element)
    {
        return false;
    }
    let body = top_body();
    let mask_mode = state.native_mask != 0
        && mem::readable(state.native_mask + GUI_CHECKED, 1)
        && mem::u8_or(state.native_mask + GUI_CHECKED, 0) != 0;

    if let Some(index) = state
        .sprite_rows
        .iter()
        .position(|row| row.hitbox == element)
    {
        if button == 1 && body != 0 {
            let count = sprite_count(body);
            let actual = state.sprite_page * SPRITE_ROWS + index;
            if actual < count {
                state.selected = actual;
                if state.native_sprites != 0 {
                    unsafe { mem::write::<i32>(state.native_sprites + 0xee8, actual as i32) };
                }
                update_image_pin(body);
                log::info!(
                    "hf_extended_editor: IMAGE select sprite {} '{}' mask_mode={}",
                    actual + 1,
                    String::from_utf8_lossy(&sprite_name(sprite_ptr(body, actual))),
                    mask_mode
                );
            }
        }
        return true;
    }

    if let Some(index) = state.anim_rows.iter().position(|row| row.hitbox == element) {
        if button == 1 && body != 0 {
            let actual = state.anim_page * ANIM_ROWS + index;
            if let Some(&name_index) = state.anim_filtered.get(actual) {
                let name = state
                    .anim_names
                    .get(name_index)
                    .cloned()
                    .unwrap_or_default();
                if assign_animation(body, mask_mode, state.selected, &name) {
                    log::info!(
                        "hf_extended_editor: IMAGE animation -> {} '{}'",
                        if mask_mode { "mask" } else { "sprite" },
                        String::from_utf8_lossy(&name)
                    );
                } else {
                    log::warn!(
                        "hf_extended_editor: IMAGE could not assign animation '{}'",
                        String::from_utf8_lossy(&name)
                    );
                }
            }
        }
        return true;
    }

    if element == state.add_button {
        if button == 1 && body != 0 {
            if add_sprite(body) {
                let count = sprite_count(body);
                state.selected = count.saturating_sub(1);
                state.sprite_page = state.selected / SPRITE_ROWS;
                if state.native_sprites != 0 {
                    unsafe {
                        mem::write::<i32>(state.native_sprites + 0xee8, state.selected as i32)
                    };
                }
                update_image_pin(body);
                log::info!(
                    "hf_extended_editor: IMAGE added sprite {} (count={})",
                    state.selected + 1,
                    count
                );
            } else {
                log::warn!("hf_extended_editor: IMAGE add sprite failed");
            }
        }
        return true;
    }

    if element == state.delete_button {
        if button == 1 && body != 0 {
            let count = sprite_count(body);
            if count > 0 {
                let index = state.selected.min(count - 1);
                if delete_sprite(body, index) {
                    let remaining = count - 1;
                    state.selected = if remaining == 0 {
                        0
                    } else {
                        index.min(remaining - 1)
                    };
                    let max_page = remaining.saturating_sub(1) / SPRITE_ROWS;
                    state.sprite_page = state.sprite_page.min(max_page);
                    if state.native_sprites != 0 {
                        unsafe {
                            mem::write::<i32>(state.native_sprites + 0xee8, state.selected as i32)
                        };
                    }
                    if remaining > 0 {
                        update_image_pin(body);
                    }
                    log::info!(
                        "hf_extended_editor: IMAGE deleted sprite {} (remaining={remaining})",
                        index + 1
                    );
                }
            }
        }
        return true;
    }

    if element == state.sprite_prev || element == state.sprite_next {
        if button == 1 || button == 2 {
            // Right-click jumps ten pages at a time.
            let step = if button == 2 { 10 } else { 1 };
            if body != 0 {
                let count = sprite_count(body);
                let pages = count.div_ceil(SPRITE_ROWS).max(1);
                if element == state.sprite_prev {
                    state.sprite_page = state.sprite_page.saturating_sub(step);
                } else {
                    state.sprite_page = (state.sprite_page + step).min(pages - 1);
                }
            }
        }
        return true;
    }

    if element == state.anim_prev || element == state.anim_next {
        if button == 1 || button == 2 {
            // Right-click jumps ten pages at a time.
            let step = if button == 2 { 10 } else { 1 };
            let pages = state.anim_filtered.len().div_ceil(ANIM_ROWS).max(1);
            if element == state.anim_prev {
                state.anim_page = state.anim_page.saturating_sub(step);
            } else {
                state.anim_page = (state.anim_page + step).min(pages - 1);
            }
        }
        return true;
    }

    if element == state.search_clear {
        if button == 1 {
            set_field_text(state.search_field, b"");
            if state.search_field != 0 {
                engine::assign_escadra_bytes(state.search_field + GUI_EDIT_BACKUP, b"");
            }
            set_search_query(state, Vec::new());
            log::info!("hf_extended_editor: IMAGE animation search cleared");
        }
        return true;
    }

    if element == state.edit_mask_button {
        if button == 1
            && state.native_mask != 0
            && mem::readable(state.native_mask + GUI_CHECKED, 1)
        {
            let old = mem::u8_or(state.native_mask + GUI_CHECKED, 0) != 0;
            unsafe { mem::write::<u8>(state.native_mask + GUI_CHECKED, u8::from(!old)) };
            update_image_pin(body);
            log::info!("hf_extended_editor: IMAGE mask edit mode -> {}", !old);
        }
        return true;
    }

    if element == state.clear_mask_button {
        if button == 1 && body != 0 {
            let cleared = clear_mask(body);
            log::info!("hf_extended_editor: IMAGE clear mask -> {cleared}");
        }
        return true;
    }

    if element == state.mask_mesh_button {
        if button == 1 && body != 0 && mem::readable(body + BODY_MASK_MESH, 1) {
            let on = mem::u8_or(body + BODY_MASK_MESH, 0) == 0;
            unsafe {
                mem::write::<u8>(body + BODY_MASK_MESH, u8::from(on));
                mem::write::<u32>(body + BODY_MESH_COLOR, 0xff00_ffff);
            }
            log::info!("hf_extended_editor: IMAGE mask mesh -> {on}");
        }
        return true;
    }

    if element == state.show_mesh_button {
        if button == 1 && body != 0 && mem::readable(body + BODY_MESH_RENDER, 1) {
            let on = mem::u8_or(body + BODY_MESH_RENDER, 0) == 0;
            unsafe { mem::write::<u8>(body + BODY_MESH_RENDER, u8::from(on)) };
            log::info!("hf_extended_editor: IMAGE render mesh -> {on}");
        }
        return true;
    }

    if element == state.background_button {
        if button == 1 && body != 0 {
            let sprite = sprite_ptr(body, state.selected);
            if sprite != 0 && mem::readable(sprite + SPRITE_TYPE, 8) {
                let value = mem::u64_or(sprite + SPRITE_TYPE, 0) ^ 1;
                unsafe { mem::write::<u64>(sprite + SPRITE_TYPE, value) };
                log::info!(
                    "hf_extended_editor: IMAGE sprite {} background -> {}",
                    state.selected + 1,
                    value & 1 != 0
                );
            }
        }
        return true;
    }

    if element == state.autotile_button {
        if button == 1 && body != 0 {
            let sprite = sprite_ptr(body, state.selected);
            if sprite != 0 && mem::readable(sprite + SPRITE_TILE, 1) {
                let on = mem::u8_or(sprite + SPRITE_TILE, 0) == 0;
                unsafe { mem::write::<u8>(sprite + SPRITE_TILE, u8::from(on)) };
                log::info!(
                    "hf_extended_editor: IMAGE sprite {} autotile -> {on}",
                    state.selected + 1
                );
            }
        }
        return true;
    }

    if element == state.adjust_button {
        if button == 1 && body != 0 {
            let sprite = sprite_ptr(body, state.selected);
            if sprite != 0 && mem::readable(sprite + SPRITE_ADJUST, 1) {
                let on = mem::u8_or(sprite + SPRITE_ADJUST, 0) == 0;
                unsafe { mem::write::<u8>(sprite + SPRITE_ADJUST, u8::from(on)) };
                log::info!(
                    "hf_extended_editor: IMAGE sprite {} adjust -> {on}",
                    state.selected + 1
                );
            }
        }
        return true;
    }

    false
}

/// Changes the search query, recomputes the filtered animation list, and rewinds to page 0.
fn set_search_query(state: &mut State, query: Vec<u8>) {
    state.search_text = query;
    state.anim_filtered = filter_names(&state.anim_names, &state.search_text);
    state.anim_page = 0;
    state.anim_rows_key.clear();
    state.matches_key.clear();
    state.page_key.clear();
}

/// Per-frame refresh of dynamic labels and toggle captions while the IMAGE tab is visible.
pub(crate) fn tick() {
    if catch_unwind(AssertUnwindSafe(tick_inner)).is_err() {
        log::error!("hf_extended_editor: IMAGE menu tick panicked");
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
        state.selected = 0;
        state.sprite_page = 0;
        state.sprite_rows_key.clear();
        state.target_key.clear();
        state.toggle_snapshot_valid = false;
    }
    let count = sprite_count(body);
    if state.selected >= count {
        state.selected = count.saturating_sub(1);
    }
    if state.native_sprites != 0 && mem::readable(state.native_sprites + 0xee8, 4) {
        if mem::i32_or(state.native_sprites + 0xee8, -1) != state.selected as i32 {
            unsafe { mem::write::<i32>(state.native_sprites + 0xee8, state.selected as i32) };
        }
    }
    let max_page = count.saturating_sub(1) / SPRITE_ROWS;
    state.sprite_page = state.sprite_page.min(max_page);

    // Live search field text.
    if state.search_field != 0 {
        let current =
            engine::read_escadra_bytes(state.search_field + GUI_VALUE_STR).unwrap_or_default();
        if current != state.search_text {
            set_search_query(state, current);
        }
    }

    let mask_mode = state.native_mask != 0
        && mem::readable(state.native_mask + GUI_CHECKED, 1)
        && mem::u8_or(state.native_mask + GUI_CHECKED, 0) != 0;
    let mask_ptr = mem::live_pointer(body + BODY_MASK);
    let mask_name = sprite_name(mask_ptr);

    // Target status label.
    let target_text = if mask_mode {
        let word = cap("MASK", "EXED_IMAGE_TARGET_MASK");
        let mut text = word;
        text.extend_from_slice(b": ");
        if mask_ptr == 0 {
            text.extend_from_slice(&cap("NONE", "EXED_IMAGE_TARGET_NONE"));
        } else {
            text.extend_from_slice(&mask_name);
        }
        text
    } else if count == 0 {
        cap("NO SPRITES", "EXED_IMAGE_NO_SPRITES")
    } else {
        let sprite = sprite_ptr(body, state.selected);
        let name = sprite_name(sprite);
        let mut text = cap("SPRITE", "EXED_IMAGE_TARGET_SPRITE");
        text.extend_from_slice(format!(" {}: ", state.selected + 1).as_bytes());
        if name.is_empty() {
            text.extend_from_slice(&cap("NONE", "EXED_IMAGE_TARGET_NONE"));
        } else {
            text.extend_from_slice(&name);
        }
        text
    };
    if target_text != state.target_key && state.target_label != 0 {
        state.target_key = target_text.clone();
        write_label(
            state.target_label,
            0,
            COLOR_ACTIVE,
            TARGET_LABEL_W - 8.0,
            FONT_14_NAME,
            &target_text,
        );
    }

    // Sprite rows.
    let mut rows_key = Vec::new();
    rows_key.extend_from_slice(&body.to_le_bytes());
    rows_key.extend_from_slice(&state.sprite_page.to_le_bytes());
    rows_key.extend_from_slice(&state.selected.to_le_bytes());
    for row in 0..SPRITE_ROWS {
        let index = state.sprite_page * SPRITE_ROWS + row;
        if index < count {
            let sprite = sprite_ptr(body, index);
            let name = sprite_name(sprite);
            rows_key.push(1);
            rows_key.extend_from_slice(&(index as u64).to_le_bytes());
            rows_key.extend_from_slice(&name);
            rows_key.push(mem::u8_or(sprite + SPRITE_TILE, 0));
            rows_key.push(mem::u8_or(sprite + SPRITE_ADJUST, 0));
            rows_key.extend_from_slice(&mem::u64_or(sprite + SPRITE_TYPE, 0).to_le_bytes());
        } else {
            rows_key.push(0);
        }
    }
    if rows_key != state.sprite_rows_key {
        state.sprite_rows_key = rows_key;
        for (row, slot) in state.sprite_rows.iter().enumerate() {
            let index = state.sprite_page * SPRITE_ROWS + row;
            if index >= count {
                write_label(
                    slot.label,
                    0,
                    COLOR_MUTED,
                    SPRITE_ROW_W - 10.0,
                    FONT_14_NAME,
                    b"",
                );
                continue;
            }
            let sprite = sprite_ptr(body, index);
            let name = sprite_name(sprite);
            let mut text = format!("{} ", index + 1).into_bytes();
            if name.is_empty() {
                text.extend_from_slice(b"(none)");
            } else {
                text.extend_from_slice(&name);
            }
            if mem::u64_or(sprite + SPRITE_TYPE, 0) & 1 != 0 {
                text.extend_from_slice(b" [BG]");
            }
            if mem::u8_or(sprite + SPRITE_TILE, 0) != 0 {
                text.extend_from_slice(b" [TILE]");
            }
            if mem::u8_or(sprite + SPRITE_ADJUST, 0) != 0 {
                text.extend_from_slice(b" [ADJ]");
            }
            let color = if index == state.selected {
                COLOR_ACTIVE
            } else {
                COLOR_WHITE
            };
            write_label(
                slot.label,
                0,
                color,
                SPRITE_ROW_W - 10.0,
                FONT_14_NAME,
                &text,
            );
        }
    }

    // Toggle captions / active colours.
    let selected_sprite = sprite_ptr(body, state.selected);
    let type_flags = if selected_sprite != 0 {
        mem::u64_or(selected_sprite + SPRITE_TYPE, 0)
    } else {
        0
    };
    let snapshot = (body as u64)
        ^ ((selected_sprite as u64) << 1)
        ^ ((type_flags & 1) << 2)
        ^ ((mem::u8_or(selected_sprite + SPRITE_TILE, 0) as u64) << 3)
        ^ ((mem::u8_or(selected_sprite + SPRITE_ADJUST, 0) as u64) << 4)
        ^ ((mem::u8_or(body + BODY_MESH_RENDER, 0) as u64) << 5)
        ^ ((mem::u8_or(body + BODY_MASK_MESH, 0) as u64) << 6)
        ^ ((mask_mode as u64) << 7)
        ^ (((mask_ptr != 0) as u64) << 8);
    if !state.toggle_snapshot_valid || snapshot != state.toggle_snapshot {
        state.toggle_snapshot = snapshot;
        state.toggle_snapshot_valid = true;
        let bg = selected_sprite != 0 && type_flags & 1 != 0;
        let tile = selected_sprite != 0 && mem::u8_or(selected_sprite + SPRITE_TILE, 0) != 0;
        let adjust = selected_sprite != 0 && mem::u8_or(selected_sprite + SPRITE_ADJUST, 0) != 0;
        let show_mesh = mem::u8_or(body + BODY_MESH_RENDER, 0) != 0;
        let mask_mesh = mem::u8_or(body + BODY_MASK_MESH, 0) != 0;
        apply_button_caption(
            state.background_button,
            BUTTON_ROW_W,
            &cap("BACKGROUND", "EXED_IMAGE_BUTTON_BACKGROUND"),
            bg,
        );
        apply_button_caption(
            state.autotile_button,
            BUTTON_ROW_W,
            &cap("AUTOTILE", "EXED_IMAGE_BUTTON_AUTOTILE"),
            tile,
        );
        apply_button_caption(
            state.adjust_button,
            BUTTON_ROW_W,
            &cap_existing("ADJUST", "ADJUST", "EXED_IMAGE_ADJUST"),
            adjust,
        );
        apply_button_caption(
            state.show_mesh_button,
            BUTTON_ROW_W,
            &cap("SHOW MESH", "EXED_IMAGE_BUTTON_SHOW_MESH"),
            show_mesh,
        );
        apply_button_caption(
            state.edit_mask_button,
            BUTTON_ROW_W,
            &cap("EDIT MASK", "EXED_IMAGE_BUTTON_EDIT_MASK"),
            mask_mode,
        );
        apply_button_caption(
            state.clear_mask_button,
            BUTTON_ROW_W,
            &cap_existing("CLEAR MASK", "CLEAR_MASK", "EXED_IMAGE_MASK_CLEAR"),
            false,
        );
        apply_button_caption(
            state.mask_mesh_button,
            BUTTON_ROW_W,
            &cap("MASK MESH", "EXED_IMAGE_BUTTON_MASK_MESH"),
            mask_mesh,
        );
    }

    // Matches label and page label.
    let total = state.anim_names.len();
    let matches_text = if state.anim_filtered.is_empty() {
        cap("NO MATCHES", "EXED_IMAGE_NO_MATCHES")
    } else if state.search_text.is_empty() {
        format!(
            "{total} {}",
            String::from_utf8_lossy(&cap("MATCHES", "EXED_IMAGE_MATCHES"))
        )
        .into_bytes()
    } else {
        format!(
            "{}/{} {}",
            state.anim_filtered.len(),
            total,
            String::from_utf8_lossy(&cap("MATCHES", "EXED_IMAGE_MATCHES"))
        )
        .into_bytes()
    };
    if matches_text != state.matches_key && state.matches_label != 0 {
        state.matches_key = matches_text.clone();
        write_label(
            state.matches_label,
            2,
            COLOR_MUTED,
            MATCH_LABEL_W,
            FONT_14_NAME,
            &matches_text,
        );
    }
    let pages = state.anim_filtered.len().div_ceil(ANIM_ROWS).max(1);
    state.anim_page = state.anim_page.min(pages - 1);
    let page_text = format!("{} / {}", state.anim_page + 1, pages).into_bytes();
    if page_text != state.page_key && state.page_label != 0 {
        state.page_key = page_text.clone();
        write_label(
            state.page_label,
            2,
            COLOR_MUTED,
            ANIM_PAGE_LABEL_W,
            FONT_14_NAME,
            &page_text,
        );
    }

    // Animation rows.
    let target_animation = if mask_mode {
        mask_name.clone()
    } else {
        sprite_name(selected_sprite)
    };
    let mut anim_key = Vec::new();
    anim_key.extend_from_slice(&state.anim_page.to_le_bytes());
    anim_key.extend_from_slice(&state.anim_filtered.len().to_le_bytes());
    anim_key.extend_from_slice(&target_animation);
    for row in 0..ANIM_ROWS {
        let actual = state.anim_page * ANIM_ROWS + row;
        if let Some(&name_index) = state.anim_filtered.get(actual) {
            anim_key.push(1);
            anim_key.extend_from_slice(
                state
                    .anim_names
                    .get(name_index)
                    .map(Vec::as_slice)
                    .unwrap_or(b""),
            );
        } else {
            anim_key.push(0);
        }
    }
    if anim_key != state.anim_rows_key {
        state.anim_rows_key = anim_key;
        for (row, slot) in state.anim_rows.iter().enumerate() {
            let actual = state.anim_page * ANIM_ROWS + row;
            let Some(&name_index) = state.anim_filtered.get(actual) else {
                write_label(
                    slot.label,
                    0,
                    COLOR_MUTED,
                    ANIM_ROW_W - 10.0,
                    FONT_14_NAME,
                    b"",
                );
                continue;
            };
            let Some(name) = state.anim_names.get(name_index) else {
                continue;
            };
            let color = if name.as_slice() == target_animation.as_slice() {
                COLOR_ACTIVE
            } else {
                COLOR_WHITE
            };
            write_label(slot.label, 0, color, ANIM_ROW_W - 10.0, FONT_14_NAME, name);
        }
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

fn apply_button_caption(gui: usize, width: f32, caption: &[u8], active: bool) {
    if gui == 0 {
        return;
    }
    let color = if active { COLOR_ACTIVE } else { COLOR_WHITE };
    let mut markup = format!(
        "{{font={FONT_14_NAME}}}{{align=2}}{{max={}}}{{color={color}}}",
        width - 8.0
    )
    .into_bytes();
    markup.extend_from_slice(caption);
    // SAFETY: gui is one of our live panel children on the game thread.
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
}

fn build_hitbox(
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
                stage: HIT_STAGE,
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
        log::warn!("hf_extended_editor: could not build IMAGE hitbox");
        return 0;
    };
    clear_background(gui);
    gui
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
        log::warn!("hf_extended_editor: could not build IMAGE label");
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
        log::warn!("hf_extended_editor: could not build IMAGE button");
        return 0;
    };
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, b"gui_std");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, b"gui_std_focus");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, b"gui_std_click");
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, FONT_14);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 4.0);
    }
    engine::gui_load(gui);
    gui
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
        apply_button_caption(gui, width, caption, false);
    }
    gui
}

fn fields_anchor(state: &State) -> f32 {
    if state.advanced_open {
        FIELDS_TOP_EXPANDED
    } else {
        FIELDS_TOP_COLLAPSED
    }
}

fn field_row_center(fields_top: f32, row: usize) -> f32 {
    fields_top + FIELD_ROW_TOP + row as f32 * FIELD_ROW_STEP
}

fn update_advanced_header(state: &mut State) {
    let label = state.advanced_header_label;
    if label == 0 {
        return;
    }
    let marker: &[u8] = if state.advanced_open {
        b"[-] "
    } else {
        b"[+] "
    };
    let caption = cap("ADVANCED", "EXED_IMAGE_ADVANCED");
    let mut text = marker.to_vec();
    text.extend_from_slice(&caption);
    write_label(
        label,
        0,
        COLOR_ACTIVE,
        ADVANCED_HEADER_W - 8.0,
        FONT_14_NAME,
        &text,
    );
    let width = engine::text_width(label).max(1.0);
    engine::place(
        label,
        ADVANCED_HEADER_LEFT_X + width * 0.5,
        ADVANCED_HEADER_Y,
    );
}

/// Applies the collapsed/expanded ADVANCED state to the IMAGE tab and shifts the lower sections
/// so the two tool rows never overlap the fields or animation picker while expanded.
fn apply_layout(state: &mut State) {
    let fields_top = fields_anchor(state);
    if state.advanced_header_hit != 0 {
        engine::set_visible_with_glossary(state.advanced_header_hit, true);
        engine::place(state.advanced_header_hit, 0.0, ADVANCED_HEADER_Y);
    }
    update_advanced_header(state);

    let buttons = [
        (state.background_button, BUTTON_COLS[0], BUTTON_ROW1_Y),
        (state.autotile_button, BUTTON_COLS[1], BUTTON_ROW1_Y),
        (state.adjust_button, BUTTON_COLS[2], BUTTON_ROW1_Y),
        (state.show_mesh_button, BUTTON_COLS[3], BUTTON_ROW1_Y),
        (state.edit_mask_button, BUTTON_COLS3[0], BUTTON_ROW2_Y),
        (state.clear_mask_button, BUTTON_COLS3[1], BUTTON_ROW2_Y),
        (state.mask_mesh_button, BUTTON_COLS3[2], BUTTON_ROW2_Y),
    ];
    for (gui, x, y) in buttons {
        if gui != 0 {
            engine::set_visible_with_glossary(gui, state.advanced_open);
            engine::place(gui, x, y);
        }
    }

    for (index, spec) in FIELDS.iter().enumerate() {
        let y = field_row_center(fields_top, spec.row);
        let gui = state.field_handles.get(index).copied().unwrap_or(0);
        if gui != 0 {
            engine::place(gui, FIELD_COL_X[spec.col], y);
        }
        let caption = state.field_captions.get(index).copied().unwrap_or(0);
        if caption != 0 {
            engine::place(caption, CAPTION_COL_X[spec.col], y);
        }
    }

    let anim_header_y = fields_top + ANIM_HEADER_OFFSET;
    if state.anim_header != 0 {
        engine::place(state.anim_header, ANIM_HEADER_X, anim_header_y);
    }
    if state.matches_label != 0 {
        engine::place(state.matches_label, MATCH_LABEL_X, anim_header_y);
    }
    let search_y = fields_top + SEARCH_OFFSET;
    if state.search_label != 0 {
        engine::place(state.search_label, SEARCH_LABEL_X, search_y);
    }
    if state.search_field != 0 {
        engine::place(state.search_field, SEARCH_FIELD_X, search_y);
    }
    if state.search_clear != 0 {
        engine::place(state.search_clear, SEARCH_CLEAR_X, search_y);
    }

    let first_center = fields_top + ANIM_FIRST_CENTER_OFFSET;
    for (index, row) in state.anim_rows.iter().enumerate() {
        let y = first_center + index as f32 * ANIM_ROW_STEP;
        if row.hitbox != 0 {
            engine::place(row.hitbox, 0.0, y);
        }
        if row.label != 0 {
            engine::place(row.label, 0.0, y);
        }
    }

    let footer_y = fields_top + ANIM_FOOTER_OFFSET;
    if state.anim_prev != 0 {
        engine::place(state.anim_prev, -ANIM_FOOTER_X, footer_y);
    }
    if state.page_label != 0 {
        engine::place(state.page_label, 0.0, footer_y);
    }
    if state.anim_next != 0 {
        engine::place(state.anim_next, ANIM_FOOTER_X, footer_y);
    }
    log::info!(
        "hf_extended_editor: IMAGE layout fields_top={fields_top:.0} advanced_open={} footer_y={footer_y:.0}",
        state.advanced_open
    );
}

fn restyle() {
    let panel = engine::find(PANEL_NAME);
    if panel == 0 {
        log::warn!("hf_extended_editor: ED_IMAGE_PANEL missing; skipping IMAGE menu");
        return;
    }
    log::info!(
        "hf_extended_editor: IMAGE menu restyle before: {} children={}",
        engine::describe(panel),
        engine::children(panel).len()
    );

    for name in NATIVE_HIDE {
        let gui = engine::find(name);
        if gui != 0 {
            engine::hide(gui);
        }
    }
    let native_images = engine::find(NATIVE_IMAGES);
    if native_images != 0 {
        // Park the list instead of hiding it so any row children move with it.
        engine::place(native_images, 5000.0, 5400.0);
        unsafe { mem::write::<f32>(native_images + engine::BODY_OPACITY, 0.0) };
    }
    let native_sprites = engine::find(NATIVE_SPRITES);
    if native_sprites != 0 {
        engine::place(native_sprites, 5000.0, 5000.0);
        unsafe {
            mem::write::<f32>(native_sprites + engine::BODY_OPACITY, 0.0);
            mem::write::<i32>(native_sprites + 0xee8, 0);
        }
    }
    let native_mask = engine::find(NATIVE_MASK);
    if native_mask != 0 {
        engine::place(native_mask, 5200.0, 5000.0);
        unsafe {
            mem::write::<f32>(native_mask + engine::BODY_OPACITY, 0.0);
            mem::write::<u8>(native_mask + GUI_CHECKED, 0);
        }
    }

    // Keep the native numeric fields (their per-frame sync and commit remain native) and move
    // them into the compact two-column property grid with rich-label captions.
    let fields_top = FIELDS_TOP_COLLAPSED;
    let mut field_handles = Vec::with_capacity(FIELDS.len());
    let mut field_captions = Vec::with_capacity(FIELDS.len());
    for (index, spec) in FIELDS.iter().enumerate() {
        let gui = engine::find(spec.id);
        if gui == 0 {
            log::warn!(
                "hf_extended_editor: IMAGE field {} missing",
                String::from_utf8_lossy(spec.id)
            );
            field_handles.push(0);
            field_captions.push(0);
            continue;
        }
        let y = field_row_center(fields_top, spec.row);
        engine::resize_gui(gui, FIELD_W, FIELD_H);
        engine::place(gui, FIELD_COL_X[spec.col], y);
        engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
        engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
        let caption_name = format!("EXED_IMAGE_CAP_{index}\0");
        let caption = build_label(
            panel,
            caption_name.as_bytes(),
            FIELD_CAPTION_W,
            FIELD_H,
            (CAPTION_COL_X[spec.col], y),
        );
        if caption != 0 {
            let text = locale::localized_caption(spec.english, Some(spec.legacy));
            write_label(
                caption,
                2,
                COLOR_CAPTION,
                FIELD_CAPTION_W,
                FONT_14_NAME,
                &text,
            );
        }
        field_handles.push(gui);
        field_captions.push(caption);
    }

    let sprite_header_caption = cap("SPRITES", "EXED_IMAGE_SECTION_SPRITES");
    let sprite_header = build_label(
        panel,
        b"EXED_IMAGE_SPRITES_HDR\0",
        SPRITE_HEADER_W,
        18.0,
        (SPRITE_HEADER_X, SPRITE_HEADER_Y),
    );
    write_label(
        sprite_header,
        0,
        COLOR_ACTIVE,
        SPRITE_HEADER_W,
        FONT_14_NAME,
        &sprite_header_caption,
    );

    let prev_caption = cap_existing("PREV", "MANUAL_PREV", "EXED_MANUAL_PREV");
    let next_caption = cap_existing("NEXT", "MANUAL_NEXT", "EXED_MANUAL_NEXT");
    let sprite_prev = make_button(
        panel,
        b"EXED_IMAGE_SPREV\0",
        SPRITE_PAGE_BTN_W,
        SPRITE_PAGE_BTN_H,
        (SPRITE_PREV_X, SPRITE_HEADER_Y),
        b"<",
    );
    let sprite_next = make_button(
        panel,
        b"EXED_IMAGE_SNEXT\0",
        SPRITE_PAGE_BTN_W,
        SPRITE_PAGE_BTN_H,
        (SPRITE_NEXT_X, SPRITE_HEADER_Y),
        b">",
    );
    let add_button = make_button(
        panel,
        b"EXED_IMAGE_ADD\0",
        ADD_DEL_W,
        ADD_DEL_H,
        (ADD_BTN_X, SPRITE_HEADER_Y),
        &cap("ADD", "EXED_IMAGE_ADD_SPRITE"),
    );
    let delete_button = make_button(
        panel,
        b"EXED_IMAGE_DEL\0",
        ADD_DEL_W,
        ADD_DEL_H,
        (DEL_BTN_X, SPRITE_HEADER_Y),
        &cap("DEL", "EXED_IMAGE_DELETE_SPRITE"),
    );
    let mut sprite_rows = Vec::with_capacity(SPRITE_ROWS);
    for index in 0..SPRITE_ROWS {
        let hit_name = format!("EXED_IMAGE_SROW_{index}\0");
        let label_name = format!("EXED_IMAGE_SROW_L_{index}\0");
        let y = SPRITE_ROW_YS[index];
        sprite_rows.push(Row {
            hitbox: build_hitbox(
                panel,
                hit_name.as_bytes(),
                SPRITE_ROW_W,
                SPRITE_ROW_H,
                (0.0, y),
            ),
            label: build_label(
                panel,
                label_name.as_bytes(),
                SPRITE_ROW_W,
                SPRITE_ROW_H,
                (0.0, y),
            ),
        });
    }

    let target_label = build_label(
        panel,
        b"EXED_IMAGE_TARGET\0",
        TARGET_LABEL_W,
        TARGET_LABEL_H,
        (0.0, TARGET_LABEL_Y),
    );

    let advanced_header_hit = build_hitbox(
        panel,
        ADVANCED_HIT_NAME,
        ADVANCED_HEADER_W,
        ADVANCED_HEADER_H,
        (0.0, ADVANCED_HEADER_Y),
    );
    let advanced_header_label = build_label(
        panel,
        ADVANCED_HDR_NAME,
        ADVANCED_HEADER_W,
        ADVANCED_HEADER_H,
        (0.0, ADVANCED_HEADER_Y),
    );

    let background_button = make_button(
        panel,
        b"EXED_IMAGE_BG_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS[0], BUTTON_ROW1_Y),
        &cap("BACKGROUND", "EXED_IMAGE_BUTTON_BACKGROUND"),
    );
    let autotile_button = make_button(
        panel,
        b"EXED_IMAGE_TILE_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS[1], BUTTON_ROW1_Y),
        &cap("AUTOTILE", "EXED_IMAGE_BUTTON_AUTOTILE"),
    );
    let adjust_button = make_button(
        panel,
        b"EXED_IMAGE_ADJ_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS[2], BUTTON_ROW1_Y),
        &cap_existing("ADJUST", "ADJUST", "EXED_IMAGE_ADJUST"),
    );
    let show_mesh_button = make_button(
        panel,
        b"EXED_IMAGE_MESH_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS[3], BUTTON_ROW1_Y),
        &cap("SHOW MESH", "EXED_IMAGE_BUTTON_SHOW_MESH"),
    );
    let edit_mask_button = make_button(
        panel,
        b"EXED_IMAGE_EMASK_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS3[0], BUTTON_ROW2_Y),
        &cap("EDIT MASK", "EXED_IMAGE_BUTTON_EDIT_MASK"),
    );
    let clear_mask_button = make_button(
        panel,
        b"EXED_IMAGE_CMASK_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS3[1], BUTTON_ROW2_Y),
        &cap_existing("CLEAR MASK", "CLEAR_MASK", "EXED_IMAGE_MASK_CLEAR"),
    );
    let mask_mesh_button = make_button(
        panel,
        b"EXED_IMAGE_MMESH_BTN\0",
        BUTTON_ROW_W,
        BUTTON_ROW_H,
        (BUTTON_COLS3[2], BUTTON_ROW2_Y),
        &cap("MASK MESH", "EXED_IMAGE_BUTTON_MASK_MESH"),
    );

    let anim_header_caption = cap("ANIMATIONS", "EXED_IMAGE_SECTION_ANIMATIONS");
    let anim_header_y = fields_top + ANIM_HEADER_OFFSET;
    let anim_header = build_label(
        panel,
        b"EXED_IMAGE_ANIM_HDR\0",
        ANIM_HEADER_W,
        18.0,
        (ANIM_HEADER_X, anim_header_y),
    );
    write_label(
        anim_header,
        0,
        COLOR_ACTIVE,
        ANIM_HEADER_W,
        FONT_14_NAME,
        &anim_header_caption,
    );
    let matches_label = build_label(
        panel,
        b"EXED_IMAGE_MATCHES\0",
        MATCH_LABEL_W,
        18.0,
        (MATCH_LABEL_X, anim_header_y),
    );
    let search_y = fields_top + SEARCH_OFFSET;
    let search_label_caption = locale::localized_caption("SEARCH", Some("EXED_LIB_SEARCH_LABEL"));
    let search_label = build_label(
        panel,
        b"EXED_IMAGE_SEARCH_LABEL\0",
        SEARCH_LABEL_W,
        SEARCH_H,
        (SEARCH_LABEL_X, search_y),
    );
    if search_label != 0 {
        write_label(
            search_label,
            0,
            COLOR_MUTED,
            SEARCH_LABEL_W,
            FONT_14_NAME,
            &search_label_caption,
        );
    }
    let search_field = build_search_field(panel, (SEARCH_FIELD_X, search_y), SEARCH_W, SEARCH_H);
    let search_clear = make_button(
        panel,
        b"EXED_IMAGE_SEARCH_CLEAR\0",
        SEARCH_CLEAR_W,
        SEARCH_H,
        (SEARCH_CLEAR_X, search_y),
        &locale::localized_caption_keyed("X", "SEARCH_CLEAR", Some("EXED_LIB_SEARCH_CLEAR")),
    );

    let mut anim_rows = Vec::with_capacity(ANIM_ROWS);
    let first_anim_y = fields_top + ANIM_FIRST_CENTER_OFFSET;
    for index in 0..ANIM_ROWS {
        let hit_name = format!("EXED_IMAGE_AROW_{index}\0");
        let label_name = format!("EXED_IMAGE_AROW_L_{index}\0");
        let y = first_anim_y + index as f32 * ANIM_ROW_STEP;
        anim_rows.push(Row {
            hitbox: build_hitbox(panel, hit_name.as_bytes(), ANIM_ROW_W, ANIM_ROW_H, (0.0, y)),
            label: build_label(
                panel,
                label_name.as_bytes(),
                ANIM_ROW_W,
                ANIM_ROW_H,
                (0.0, y),
            ),
        });
    }

    let footer_y = fields_top + ANIM_FOOTER_OFFSET;
    let anim_prev = make_button(
        panel,
        b"EXED_IMAGE_APREV\0",
        ANIM_PAGE_BTN_W,
        ANIM_PAGE_BTN_H,
        (-ANIM_FOOTER_X, footer_y),
        &prev_caption,
    );
    let page_label = build_label(
        panel,
        b"EXED_IMAGE_PAGE\0",
        ANIM_PAGE_LABEL_W,
        ANIM_PAGE_BTN_H,
        (0.0, footer_y),
    );
    let anim_next = make_button(
        panel,
        b"EXED_IMAGE_ANEXT\0",
        ANIM_PAGE_BTN_W,
        ANIM_PAGE_BTN_H,
        (ANIM_FOOTER_X, footer_y),
        &next_caption,
    );

    let anim_names = load_animation_names();
    let anim_filtered = (0..anim_names.len()).collect();
    let mut state = State {
        panel,
        native_sprites,
        native_mask,
        sprite_rows,
        anim_rows,
        field_handles,
        field_captions,
        advanced_header_hit,
        advanced_header_label,
        advanced_open: false,
        anim_header,
        search_label,
        add_button,
        delete_button,
        sprite_prev,
        sprite_next,
        edit_mask_button,
        clear_mask_button,
        mask_mesh_button,
        background_button,
        autotile_button,
        adjust_button,
        show_mesh_button,
        search_field,
        search_clear,
        anim_prev,
        anim_next,
        target_label,
        matches_label,
        page_label,
        search_text: Vec::new(),
        anim_names,
        anim_filtered,
        anim_page: 0,
        sprite_page: 0,
        selected: 0,
        last_body: usize::MAX,
        sprite_rows_key: Vec::new(),
        anim_rows_key: Vec::new(),
        target_key: Vec::new(),
        matches_key: Vec::new(),
        page_key: Vec::new(),
        toggle_snapshot: 0,
        toggle_snapshot_valid: false,
    };
    apply_layout(&mut state);
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(state);
    log::info!(
        "hf_extended_editor: IMAGE menu built: {} native field(s), {} sprite row(s), {} animation row(s), {} animation name(s)",
        FIELDS.len(),
        SPRITE_ROWS,
        ANIM_ROWS,
        load_animation_count(),
    );
    // Populate labels once if the panel is already active.
    tick();
}

fn load_animation_count() -> usize {
    STATE
        .lock()
        .map(|guard| {
            guard
                .as_ref()
                .map(|state| state.anim_names.len())
                .unwrap_or(0)
        })
        .unwrap_or(0)
}

fn build_search_field(parent: usize, position: (f32, f32), width: f32, height: f32) -> usize {
    let name = b"EXED_IMAGE_SEARCH\0";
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
        log::warn!("hf_extended_editor: could not build IMAGE search field");
        return 0;
    };
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, b"gui_std");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, b"gui_std_focus");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, b"gui_std_text");
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, FONT_14);
    unsafe {
        mem::write::<u8>(gui + engine::GUI_TEXTABLE, 1);
        mem::write::<u8>(gui + engine::GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + engine::BODY_FOCUSABLE, 1);
        mem::write::<u32>(gui + 0xa8c, 0x00ff_ffff);
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<i32>(gui + engine::GUI_ALIGN, 0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 4.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 0.0);
    }
    engine::gui_load(gui);
    set_field_text(gui, b"");
    gui
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_search_tokens_fold_and_match() {
        assert_eq!(
            build_tokens(b"  Ferma 2X2 "),
            vec![b"ferma".to_vec(), b"2x2".to_vec()]
        );
        assert_eq!(fold_byte(0xC0), 0xE0);
        assert!(contains_folded(b"FERMA2X2_01", b"ferma2x2"));
        assert!(!contains_folded(b"FERMA2X2_01", b"rotor"));
    }

    #[test]
    fn image_filter_requires_every_token() {
        let names = vec![
            b"ferma2x2_01_default".to_vec(),
            b"ferma2x1_01_default".to_vec(),
            b"rotor_01".to_vec(),
        ];
        let matched = filter_names(&names, b"ferma 2x2");
        assert_eq!(matched, vec![0]);
        assert_eq!(filter_names(&names, b""), vec![0, 1, 2]);
        assert!(filter_names(&names, b"none").is_empty());
    }

    #[test]
    fn advanced_layout_fits_the_fixed_image_panel() {
        const PANEL_HALF_H: f32 = 422.5;
        let target_bottom = TARGET_LABEL_Y + TARGET_LABEL_H * 0.5;
        let header_top = ADVANCED_HEADER_Y - ADVANCED_HEADER_H * 0.5;
        let header_bottom = ADVANCED_HEADER_Y + ADVANCED_HEADER_H * 0.5;
        let row1_top = BUTTON_ROW1_Y - BUTTON_ROW_H * 0.5;
        let row1_bottom = BUTTON_ROW1_Y + BUTTON_ROW_H * 0.5;
        let row2_top = BUTTON_ROW2_Y - BUTTON_ROW_H * 0.5;
        let row2_bottom = BUTTON_ROW2_Y + BUTTON_ROW_H * 0.5;
        assert!(target_bottom <= header_top);
        assert!(header_bottom <= row1_top);
        assert!(row1_bottom <= row2_top);
        assert!(row2_bottom <= FIELDS_TOP_EXPANDED);

        assert!(FIELDS_TOP_COLLAPSED < FIELDS_TOP_EXPANDED);
        let footer_top = FIELDS_TOP_EXPANDED + ANIM_FOOTER_OFFSET - ANIM_PAGE_BTN_H * 0.5;
        let footer_bottom = FIELDS_TOP_EXPANDED + ANIM_FOOTER_OFFSET + ANIM_PAGE_BTN_H * 0.5;
        let last_row_bottom = FIELDS_TOP_EXPANDED
            + ANIM_FIRST_CENTER_OFFSET
            + 12.0 * ANIM_ROW_STEP
            + ANIM_ROW_H * 0.5;
        assert!(last_row_bottom <= footer_top);
        assert!(footer_bottom <= PANEL_HALF_H);
    }
}
