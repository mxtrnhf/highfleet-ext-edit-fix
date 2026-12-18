//! Localization of the extended editor's hardcoded captions.
//!
//! All editor strings are looked up first as `#KEY<TAB>value` locale lines from the mod's plain
//! text files (`Modloader/ext_ed/`, `Modloader/hf_extended_editor/`, flat `Modloader/manual/`) and
//! then through the vanilla language pack (`Gui_LookupStringByKey`). Keys are derived from the
//! English caption (`MAIN TOOLS` -> `MAIN_TOOLS`, `SAVE/LOAD` -> `SAVE_LOAD`), with the older
//! `EXED_<identifier>` keys kept as fallbacks. Values are raw single-byte glyph bytes (CP1251 for
//! Russian) and are never UTF-8 round-tripped. Missing keys keep the original English caption and
//! are logged once.

use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

use crate::captions;
use crate::engine;
use crate::mem;
use crate::pages;

static CACHE: OnceLock<Mutex<HashMap<String, Option<&'static [u8]>>>> = OnceLock::new();
static CSTR_CACHE: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static MISSING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Turns an English caption into its locale key: uppercase ASCII alphanumerics, other runs become
/// one underscore, no leading/trailing underscore. `MAIN TOOLS` -> `MAIN_TOOLS`.
pub(crate) fn caption_key(text: &str) -> Option<String> {
    let mut key = String::new();
    let mut separator = false;
    for character in text.trim().chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !key.is_empty() {
                key.push('_');
            }
            key.push(character.to_ascii_uppercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    (!key.is_empty()).then_some(key)
}

/// Raw lookup through the locale text files, then the vanilla language pack.
fn lookup_key_raw(key: &str) -> Option<&'static [u8]> {
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(key)
        .copied()
    {
        return hit;
    }
    let bytes = pages::locale_lookup(key)
        .filter(|bytes| !bytes.is_empty())
        .or_else(|| engine::lookup_string_raw(key).filter(|bytes| !bytes.is_empty()))
        .map(|bytes| Box::leak(bytes.into_boxed_slice()) as &'static [u8]);
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key.to_string(), bytes);
    bytes
}

fn resolve_keys(semantic: Option<&str>, legacy: Option<&str>) -> Option<&'static [u8]> {
    if let Some(key) = semantic {
        if let Some(bytes) = lookup_key_raw(key) {
            return Some(bytes);
        }
    }
    if let Some(key) = legacy {
        if let Some(bytes) = lookup_key_raw(key) {
            return Some(bytes);
        }
    }
    None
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

/// Resolves an English caption via its derived key, then an explicit legacy key.
fn resolve_caption(english: &str, legacy_key: Option<&str>) -> Option<&'static [u8]> {
    let semantic = caption_key(english);
    let resolved = resolve_keys(semantic.as_deref(), legacy_key);
    if resolved.is_none() {
        log_missing(
            semantic
                .as_deref()
                .unwrap_or_else(|| legacy_key.unwrap_or("?")),
        );
    }
    resolved
}

/// Localized bytes for a caption, or the original English bytes when no key resolves.
/// The returned bytes may contain rich-label markup for elements laid out as rich labels.
pub(crate) fn localized_caption(english: &str, legacy_key: Option<&str>) -> Vec<u8> {
    let semantic = caption_key(english);
    if let Some(bytes) = resolve_keys(semantic.as_deref(), legacy_key) {
        return bytes.to_vec();
    }
    log_missing(
        semantic
            .as_deref()
            .unwrap_or_else(|| legacy_key.unwrap_or("?")),
    );
    english.as_bytes().to_vec()
}

/// Like [`localized_caption`] but tries an explicit semantic key before the caption-derived key
/// and the legacy `EXED_*` key. Used where the visible caption is a symbol or abbreviation (`X`,
/// `PREV`) but the translation should live under a descriptive key.
pub(crate) fn localized_caption_keyed(
    english: &str,
    semantic_key: &str,
    legacy_key: Option<&str>,
) -> Vec<u8> {
    let derived = caption_key(english);
    let mut candidates: Vec<&str> = vec![semantic_key];
    if let Some(derived) = derived.as_deref() {
        if !derived.eq_ignore_ascii_case(semantic_key) {
            candidates.push(derived);
        }
    }
    for key in &candidates {
        if let Some(bytes) = lookup_key_raw(key) {
            return bytes.to_vec();
        }
    }
    if let Some(key) = legacy_key {
        if let Some(bytes) = lookup_key_raw(key) {
            return bytes.to_vec();
        }
    }
    log_missing(candidates.first().copied().or(legacy_key).unwrap_or("?"));
    english.as_bytes().to_vec()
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

/// Unit suffix notes: original note bytes, semantic key, legacy key.
const UNIT_KEYS: &[(&[u8], &str, &str)] = &[
    (b" blocks", "UNIT_BLOCKS", "EXED_UNIT_BLOCKS"),
    (b" px", "UNIT_PX", "EXED_UNIT_PX"),
    (b" points", "UNIT_POINTS", "EXED_UNIT_POINTS"),
    (b" kg/m3", "UNIT_KG_M3", "EXED_UNIT_KG_M3"),
];

/// Inventory + static caption translation, run once after the editor GUI builder returns.
pub(crate) fn on_editor_entry() {
    // The selected locale file can change with the game language between editor sessions.
    if let Some(cache) = CACHE.get() {
        cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
    if let Some(cache) = CSTR_CACHE.get() {
        cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
    captions::clear_sync();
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
            "hf_extended_editor: ED element id='{identifier}' text='{}' value='{}' note='{}' textable={} clickable={} focusable={} pos=({:.1},{:.1}) size={:.0}x{:.0} stage={} layer={} state={}",
            printable(&text),
            printable(&value_str),
            printable(&note),
            mem::u8_or(gui + engine::GUI_TEXTABLE, 0),
            mem::u8_or(gui + engine::GUI_CLICKABLE, 0),
            mem::u8_or(gui + engine::BODY_FOCUSABLE, 0),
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
            if let Ok(english) = std::str::from_utf8(&text) {
                let suffix = identifier.trim_start_matches("ED_");
                let legacy = format!("EXED_{suffix}");
                match resolve_caption(english, Some(&legacy)) {
                    Some(bytes) => {
                        if bytes != text.as_slice() {
                            engine::assign_escadra_bytes(gui + engine::GUI_TEXT, bytes);
                            translated += 1;
                        }
                    }
                    None => missing += 1,
                }
            }
        }
        if !note.is_empty() {
            if let Some((_, semantic, legacy)) = UNIT_KEYS
                .iter()
                .find(|(unit, _, _)| *unit == note.as_slice())
            {
                match resolve_keys(Some(semantic), Some(legacy)) {
                    Some(bytes) => {
                        if bytes != note.as_slice() {
                            engine::assign_escadra_bytes(gui + engine::GUI_NOTE, bytes);
                        }
                    }
                    None => {
                        log_missing(semantic);
                        missing += 1;
                    }
                }
            }
        }
    }
    captions::convert_all();
    log::info!(
        "hf_extended_editor: editor captions localized={translated}, missing keys={missing}"
    );
}

/// The three legacy buttons whose caption is rewritten every frame by the engine.
pub(crate) fn refresh_dynamic_captions() {
    const ED_IMAGE_MASK: &[u8] = b"ED_IMAGE_MASK\0";
    const ED_IMAGE_MASK_MESH: &[u8] = b"ED_IMAGE_MASK_MESH\0";
    const ED_IMAGE_RENDERMESH: &[u8] = b"ED_IMAGE_RENDERMESH\0";

    refresh_element(
        ED_IMAGE_MASK,
        &[(b"SET MASK", "SET_MASK", "EXED_IMAGE_MASK")],
    );
    refresh_element(
        ED_IMAGE_MASK_MESH,
        &[
            (b"MESH MASK", "MESH_MASK", "EXED_IMAGE_MASK_MESH"),
            (b"MESH MASK ON", "MESH_MASK_ON", "EXED_IMAGE_MASK_MESH_ON"),
            (
                b"MESH MASK OFF",
                "MESH_MASK_OFF",
                "EXED_IMAGE_MASK_MESH_OFF",
            ),
        ],
    );
    refresh_element(
        ED_IMAGE_RENDERMESH,
        &[
            (b"MESH", "MESH", "EXED_IMAGE_RENDERMESH"),
            (b"UNSET", "UNSET", "EXED_IMAGE_RENDERMESH_UNSET"),
            (b"MESH ON", "MESH_ON", "EXED_IMAGE_RENDERMESH_ON"),
            (b"MESH OFF", "MESH_OFF", "EXED_IMAGE_RENDERMESH_OFF"),
        ],
    );
    captions::tick();
}

fn refresh_element(identifier: &[u8], states: &[(&[u8], &str, &str)]) {
    let gui = engine::find(identifier);
    if gui == 0 {
        return;
    }
    let Some(text) = engine::read_escadra_bytes(gui + engine::GUI_TEXT) else {
        return;
    };
    let Some((_, semantic, legacy)) = states
        .iter()
        .find(|(state, _, _)| *state == text.as_slice())
    else {
        return;
    };
    if let Some(bytes) = resolve_keys(Some(semantic), Some(legacy)) {
        captions::apply_dynamic(gui, bytes);
    }
}

/// Hardcoded English strings drawn by the editor label pass / ship stats card.
const DRAWN_STRINGS: &[(&[u8], &str, &str)] = &[
    (b"COMBAT VALUE", "COMBAT_VALUE", "EXED_COMBAT_VALUE"),
    (b"DOCK A", "DOCK_A", "EXED_DOCK_A"),
    (b"DOCK B", "DOCK_B", "EXED_DOCK_B"),
    (b"DOCK C", "DOCK_C", "EXED_DOCK_C"),
];

fn cstr_pointer(key: &str, bytes: &'static [u8]) -> usize {
    let cache = CSTR_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&pointer) = cache.get(key) {
        return pointer;
    }
    let mut terminated = bytes.to_vec();
    terminated.push(0);
    let pointer = Box::leak(terminated.into_boxed_slice()).as_ptr() as usize;
    cache.insert(key.to_string(), pointer);
    pointer
}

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
        // The top-centre Ammo[0] banner is the undefined-ammo sentinel (the index global at
        // 0x1403ef394 is never written); hide it by drawing an empty string.
        if text == b"ITEM_UNDEF" {
            // SAFETY: slot is the live stack argument slot; the empty literal is NUL-terminated.
            unsafe { *slot = b"\0".as_ptr() };
            return;
        }
        let Some((_, semantic, legacy)) = DRAWN_STRINGS
            .iter()
            .find(|(literal, _, _)| *literal == text)
        else {
            return;
        };
        if let Some(bytes) = resolve_keys(Some(semantic), Some(legacy)) {
            let pointer = cstr_pointer(semantic, bytes);
            if pointer != original as usize {
                // SAFETY: slot is the live stack argument slot.
                unsafe { *slot = pointer as *const u8 };
            }
        }
    }));
}
