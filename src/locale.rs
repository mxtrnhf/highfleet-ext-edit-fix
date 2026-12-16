//! Localization of the extended editor's hardcoded captions through the vanilla language pack.
//!
//! Captions are looked up through `Gui_LookupStringByKey` and written back as raw single-byte glyph
//! bytes. Missing keys keep the original English caption and are logged once.

use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

use crate::engine;
use crate::mem;

const STATIC_PREFIX: &str = "EXED_";
static CACHE: OnceLock<Mutex<HashMap<String, Option<&'static [u8]>>>> = OnceLock::new();
static DYNAMIC_CACHE: OnceLock<Mutex<HashMap<&'static str, Option<&'static [u8]>>>> =
    OnceLock::new();
static DYNAMIC_CSTR_CACHE: OnceLock<Mutex<HashMap<&'static str, Option<usize>>>> = OnceLock::new();
static MISSING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Calls the game's localization lookup and caches the raw CP1251/CP1252 glyph bytes.
fn resolve_owned(key: &str) -> Option<&'static [u8]> {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .copied()
    {
        return hit;
    }
    let bytes = engine::lookup_string_raw(key).and_then(|bytes| {
        if bytes.is_empty() {
            None
        } else {
            Some(Box::leak(bytes.into_boxed_slice()) as &'static [u8])
        }
    });
    if bytes.is_none() {
        log_missing(key);
    }
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key.to_string(), bytes);
    bytes
}

fn resolve_static(key: &'static str) -> Option<&'static [u8]> {
    let cache = DYNAMIC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .copied()
    {
        return hit;
    }
    let bytes = resolve_owned(key);
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, bytes);
    bytes
}

fn resolve_cstr_static(key: &'static str, bytes: Option<&'static [u8]>) -> Option<usize> {
    let bytes = bytes?;
    let cache = DYNAMIC_CSTR_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .copied()
    {
        return hit;
    }
    let mut terminated = bytes.to_vec();
    terminated.push(0);
    let pointer = Box::leak(terminated.into_boxed_slice()).as_ptr() as usize;
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, Some(pointer));
    Some(pointer)
}

fn log_missing(key: &str) {
    let missing = MISSING.get_or_init(|| Mutex::new(HashSet::new()));
    let mut missing = missing
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if missing.insert(key.to_string()) {
        log::warn!("hf_extended_editor: missing localization key '{key}' (keeping original text)");
    }
}

fn printable(bytes: &[u8]) -> String {
    let mut text = String::new();
    for &byte in bytes {
        if (0x20..0x7f).contains(&byte) && byte != b'\\' {
            text.push(byte as char);
        } else {
            text.push_str(&format!("\\x{byte:02x}"));
        }
    }
    text
}

fn is_translatable(caption: &[u8]) -> bool {
    if caption.is_empty() {
        return false;
    }
    !caption.iter().all(|byte| byte.is_ascii_digit())
}

const UNIT_KEYS: &[(&[u8], &str)] = &[
    (b" blocks", "EXED_UNIT_BLOCKS"),
    (b" px", "EXED_UNIT_PX"),
    (b" points", "EXED_UNIT_POINTS"),
    (b" kg/m3", "EXED_UNIT_KG_M3"),
];

/// Inventory + static caption translation, run once after the editor GUI builder returns.
pub(crate) fn on_editor_entry() {
    if catch_unwind(AssertUnwindSafe(localize_editor_ui)).is_err() {
        log::error!("hf_extended_editor: localization entry pass panicked");
    }
}

fn localize_editor_ui() {
    let Some(elements) = engine::all_elements() else {
        log::warn!("hf_extended_editor: GUI registry walk failed; editor captions not localized");
        return;
    };
    log::info!(
        "hf_extended_editor: GUI registry has {} element(s)",
        elements.len()
    );

    let mut translated = 0_usize;
    let mut missing = 0_usize;
    for gui in elements {
        let identifier = engine::name_of(gui);
        if !identifier.starts_with("ED") {
            continue;
        }
        let text = engine::read_escadra_bytes(gui + engine::GUI_TEXT).unwrap_or_default();
        let note = engine::read_escadra_bytes(gui + engine::GUI_NOTE).unwrap_or_default();
        let value_str = engine::read_escadra_bytes(gui + engine::GUI_VALUE_STR).unwrap_or_default();
        log::info!(
            "hf_extended_editor: ED element id='{identifier}' text='{}' value='{}' note='{}' textable={} pos=({:.1},{:.1}) size={:.0}x{:.0} stage={} layer={} state={}",
            printable(&text),
            printable(&value_str),
            printable(&note),
            mem::u8_or(gui + engine::GUI_TEXTABLE, 0),
            mem::f32_or(gui + engine::BODY_POSITION_X, f32::NAN),
            mem::f32_or(gui + engine::BODY_POSITION_Y, f32::NAN),
            mem::f32_or(gui + engine::BODY_HITBOX_WIDTH, f32::NAN),
            mem::f32_or(gui + engine::BODY_HITBOX_HEIGHT, f32::NAN),
            mem::i32_or(gui + engine::BODY_STAGE, 0),
            mem::i32_or(gui + engine::BODY_LAYER, 0),
            engine::state(gui).unwrap_or(-1),
        );

        if !identifier.starts_with("ED_") {
            continue;
        }
        if is_translatable(&text) {
            let suffix = identifier.trim_start_matches("ED_");
            let key = format!("{STATIC_PREFIX}{suffix}");
            match resolve_owned(&key) {
                Some(bytes) => {
                    if bytes != text.as_slice() {
                        engine::assign_escadra_bytes(gui + engine::GUI_TEXT, bytes);
                        translated += 1;
                    }
                }
                None => missing += 1,
            }
        }
        if !note.is_empty() {
            if let Some((_, key)) = UNIT_KEYS.iter().find(|(unit, _)| *unit == note.as_slice()) {
                let bytes = resolve_static(key);
                match bytes {
                    Some(bytes) => {
                        engine::assign_escadra_bytes(gui + engine::GUI_NOTE, bytes);
                    }
                    None => missing += 1,
                }
            }
        }
    }
    log::info!(
        "hf_extended_editor: editor captions localized={translated}, missing keys={missing}"
    );
}

/// The three legacy buttons whose caption is rewritten every frame by the engine.
pub(crate) fn refresh_dynamic_captions() {
    const ED_IMAGE_MASK: &[u8] = b"ED_IMAGE_MASK\0";
    const ED_IMAGE_MASK_MESH: &[u8] = b"ED_IMAGE_MASK_MESH\0";
    const ED_IMAGE_RENDERMESH: &[u8] = b"ED_IMAGE_RENDERMESH\0";

    refresh_element(ED_IMAGE_MASK, &[(b"SET MASK", "EXED_IMAGE_MASK")]);
    refresh_element(
        ED_IMAGE_MASK_MESH,
        &[
            (b"MESH MASK", "EXED_IMAGE_MASK_MESH"),
            (b"MESH MASK ON", "EXED_IMAGE_MASK_MESH_ON"),
            (b"MESH MASK OFF", "EXED_IMAGE_MASK_MESH_OFF"),
        ],
    );
    refresh_element(
        ED_IMAGE_RENDERMESH,
        &[
            (b"MESH", "EXED_IMAGE_RENDERMESH"),
            (b"UNSET", "EXED_IMAGE_RENDERMESH_UNSET"),
            (b"MESH ON", "EXED_IMAGE_RENDERMESH_ON"),
            (b"MESH OFF", "EXED_IMAGE_RENDERMESH_OFF"),
        ],
    );
}

fn refresh_element(identifier: &[u8], states: &[(&[u8], &'static str)]) {
    let gui = engine::find(identifier);
    if gui == 0 {
        return;
    }
    let Some(text) = engine::read_escadra_bytes(gui + engine::GUI_TEXT) else {
        return;
    };
    let Some((_, key)) = states.iter().find(|(state, _)| *state == text.as_slice()) else {
        return;
    };
    if let Some(bytes) = resolve_static(key) {
        if bytes != text.as_slice() {
            engine::assign_escadra_bytes(gui + engine::GUI_TEXT, bytes);
        }
    }
}

/// Hardcoded English strings drawn by the editor label pass / ship stats card.
const DRAWN_STRINGS: &[(&[u8], &'static str)] = &[
    (b"ITEM_UNDEF", "EXED_ITEM_UNDEF"),
    (b"COMBAT VALUE", "EXED_COMBAT_VALUE"),
    (b"DOCK A", "EXED_DOCK_A"),
    (b"DOCK B", "EXED_DOCK_B"),
    (b"DOCK C", "EXED_DOCK_C"),
];

/// Before `Text_DrawSingleLineFormat` / `Text_DrawRotatedLabel` draws a hardcoded literal, swap
/// the text pointer in the stack argument slot for the localized string.
///
/// SAFETY: `slot` points to the stack slot holding the text pointer at the hooked call entry.
pub(crate) unsafe extern "C" fn translate_text_slot(slot: *mut *const u8) {
    if !crate::session_active() || slot.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller passes the live stack slot of the hooked function entry.
        let original = unsafe { *slot };
        if original.is_null() {
            return;
        }
        // SAFETY: the game passes a valid NUL-terminated string here.
        let text = unsafe { CStr::from_ptr(original as *const std::ffi::c_char) }.to_bytes();
        let Some((_, key)) = DRAWN_STRINGS.iter().find(|(literal, _)| *literal == text) else {
            return;
        };
        let bytes = resolve_static(key);
        if let Some(pointer) = resolve_cstr_static(key, bytes) {
            if pointer != original as usize {
                // SAFETY: slot is the live stack argument slot.
                unsafe { *slot = pointer as *const u8 };
            }
        }
    }));
}
