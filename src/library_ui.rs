//! Tabbed browser for the extended editor's CREATE library panel.
//!
//! Keeps the native `ED_LIBRARY_PANEL`, `ED_LIBRARY_INV` ObjectList and its click path, keeps the
//! ObjectList bound to the live `EDITOR_LIBRARY` root, and filters the native layout scratch array
//! so every tab shows live library bodies. Tab 0 shows the 14 part-menu categories using the
//! vanilla oids plus the extra oids configured for the regular editor in
//! `Modloader/config/Shipworks.json`, tab 1 lists non-vanilla ship-placeable parts
//! (`m_slot_type != 0`), tab 2 lists every remaining library body, and tab 3 restores the native
//! flat library unchanged. Search compacts the same scratch array without swapping the ObjectList
//! source.

use std::collections::HashMap;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_LIBRARY_PANEL\0";
const LIST_NAME: &[u8] = b"ED_LIBRARY_INV\0";

// Native ObjectList and library-object addresses (Steam 1.163).
const EDITOR_LIBRARY_PTR: usize = 0x1_403e_f4f8;
const BODY_CODE: usize = 0x28;
const BODY_OID: usize = 0x190;
const BODY_SLOT_TYPE: usize = 0x368;
const BODY_COUNT: usize = 0x7a8;
/// Blueprint/repair flag byte next to `m_count`; normal library prototypes keep it zero.
const BODY_BLUEPRINT_FLAG: usize = 0x7ad;
const NODE_NAME: usize = 0xc8;
const NODE_CHILDREN_COUNT: usize = 0x108;
/// `mov r8d, [r14+0x7a8]` in `GUI_ClickFunc`: the ctrl+LMB full-stack count branch for
/// `ED_LIBRARY_INV` in the extended editor. detoured (7 bytes) to `full_stack_count`.
/// PART MENUS (tab 0) clamps to a single click; NEW/OTHER PARTS clone the whole stack while
/// keeping the prototype; ALL PARTS (tab 3, and filtered search) uses the vanilla take behavior,
/// detaching the prototype from the live library.
pub(crate) const LIBRARY_BUY_COUNT_SITE: usize = 0x1_4012_ffc6;
pub(crate) const LIBRARY_BUY_COUNT_STOLEN: [u8; 7] = [0x45, 0x8b, 0x86, 0xa8, 0x07, 0x00, 0x00];
pub(crate) const LIBRARY_BUY_COUNT_CONTINUATION: usize = 0x1_4012_ffd6;
/// 0 = PART MENUS (single click); 1 = NEW/OTHER PARTS (full-stack clone copy);
/// 2 = ALL PARTS (vanilla full-stack take, prototype detached from the live library).
static FULL_STACK_MODE: AtomicUsize = AtomicUsize::new(0);
const FULL_STACK_SINGLE: usize = 0;
const FULL_STACK_COPY: usize = 1;
const FULL_STACK_TAKE: usize = 2;
/// `GUI::fontcolor` (`0xRRGGBB`; the alpha byte comes from computed opacity in `Gui_Draw`).
const GUI_FONT_COLOR: usize = 0xa8c;
/// `ObjectList_SetupGridLayout` scratch array of owner children and its dword count.
const LAYOUT_SCRATCH: usize = 0x1_439e_6060;
const LAYOUT_SCRATCH_COUNT: usize = 0x1_439e_7f98;
const GUI_SET_TEXT_AND_VALUE_SLOT: usize = 0x2e8;
/// The edit-session backup string (`Gui_HandleTextInputCommit` restores it on Esc).
const GUI_EDIT_BACKUP: usize = 0xcc8;
const FONT_COLOR_WHITE: u32 = 0x00ff_ffff;

const OBJECT_LIST_OWNER_SLOT: usize = 0x360;
const OBJECT_LIST_LINKED_SLOT: usize = 0x368;
const OBJECT_LIST_LAYOUT_SLOT: usize = 0x348;
const OBJECT_LIST_SLIDER_NODE: usize = 0xea8;
const GUI_SET_VALUE_SLOT: usize = 0x2f0;

// Layout in panel-centre coordinates (the panel is resized to 640x1000 at screen (20,60)).
const PANEL_WIDTH: f32 = 640.0;
const PANEL_HEIGHT: f32 = 1000.0;
const PANEL_CENTER: (f32, f32) = (-620.0, 20.0);
const TAB_WIDTH: f32 = 140.0;
const TAB_HEIGHT: f32 = 26.0;
const TAB_CENTERS_X: [f32; 4] = [-222.0, -74.0, 74.0, 222.0];
const TAB_CENTER_Y: f32 = -449.0;
const CAT_WIDTH: f32 = 132.0;
const CAT_HEIGHT: f32 = 23.0;
const CAT_CENTER_X: f32 = -242.0;
const CAT_FIRST_CENTER_Y: f32 = -362.5;
const CAT_STEP_Y: f32 = 26.0;
const LIST_CENTER_X_CATEGORIES: f32 = 58.0;
const LIST_CENTER_X_OTHER: f32 = 0.0;
const LIST_CENTER_Y: f32 = 31.0;
const SEARCH_CENTER_Y: f32 = -405.0;
const SEARCH_HEIGHT: f32 = 26.0;
const SEARCH_LABEL_X: f32 = CAT_CENTER_X;
const SEARCH_LABEL_WIDTH: f32 = CAT_WIDTH;
const SEARCH_FIELD_X: f32 = LIST_CENTER_X_CATEGORIES;
const SEARCH_FIELD_WIDTH: f32 = 460.0;
const SEARCH_CLEAR_X: f32 = 304.0;
const SEARCH_CLEAR_WIDTH: f32 = 24.0;
const SEARCH_TEXT_SHIFT_X: f32 = 4.0;
const BUTTON_STAGE: i32 = 5;
const TAB_COUNT: usize = 4;
const CATEGORY_COUNT: usize = 14;

const FONT_14: &[u8] = b"dinpro_14_reg\0";
const FONT_14_NAME: &str = "dinpro_14_reg";
const COLOR_ACTIVE: u32 = 0xffff_d54f;
const COLOR_INACTIVE: u32 = 0xffff_ffff;
/// `ShipworksExtended` palette config; its arrays and LoadVanilla flags define what the regular
/// editor's ITEM_* flyouts show, including custom parts such as aircraft added under `Crafts`.
const SHIPWORKS_CONFIG_PATH: &str = "Modloader/config/Shipworks.json";

struct Category {
    caption: &'static str,
    key: &'static str,
    oids: &'static [&'static str],
    config_key: &'static str,
    vanilla_flag: &'static str,
}

struct CategoryMembers {
    oids: Vec<Vec<u8>>,
    configured: usize,
}

static CATEGORY_MEMBERS: Mutex<Option<Vec<CategoryMembers>>> = Mutex::new(None);

const CATEGORIES: [Category; CATEGORY_COUNT] = [
    Category {
        caption: "HULL",
        key: "EXED_LIB_CAT_HULL",
        oids: &[
            "MDL_DECK_01",
            "MDL_HARD2X2_04",
            "MDL_HARD2X2_03",
            "MDL_HARD2X2_02",
            "MDL_HARD2X2_01",
            "MDL_HARD2X1_01",
            "MDL_HARD1X1_04",
            "MDL_HARD1X1_01",
            "MDL_FERMA2X2_04",
            "MDL_FERMA2X2_03",
            "MDL_FERMA2X2_02",
            "MDL_FERMA2X2_01",
            "MDL_FERMA2X1_01",
            "MDL_FERMA1X1_04",
            "MDL_FERMA1X1_01",
            "MDL_FERMA4X4_01",
        ],
        config_key: "Hulls",
        vanilla_flag: "LoadVanillaHulls",
    },
    Category {
        caption: "ARMOR",
        key: "EXED_LIB_CAT_ARMOR",
        oids: &[
            "MDL_ARMOR2X1_01",
            "MDL_ARMOR1X1_04",
            "MDL_ARMOR1X1_03",
            "MDL_ARMOR1X1_02",
            "MDL_ARMOR1X1_01",
        ],
        config_key: "Armors",
        vanilla_flag: "LoadVanillaArmors",
    },
    Category {
        caption: "FUEL",
        key: "EXED_LIB_CAT_FUEL",
        oids: &["MDL_FUEL_02", "MDL_FUEL_01"],
        config_key: "Fuels",
        vanilla_flag: "LoadVanillaFuels",
    },
    Category {
        caption: "AMMO",
        key: "EXED_LIB_CAT_AMMO",
        oids: &["MDL_AMMO_02", "MDL_AMMO"],
        config_key: "Ammos",
        vanilla_flag: "LoadVanillaAmmos",
    },
    Category {
        caption: "LEG",
        key: "EXED_LIB_CAT_LEG",
        oids: &["MDL_LEG_04", "MDL_LEG_03", "MDL_LEG_02", "MDL_LEG_01"],
        config_key: "Legs",
        vanilla_flag: "LoadVanillaLegs",
    },
    Category {
        caption: "ENGINES",
        key: "EXED_LIB_CAT_ENGINES",
        oids: &[
            "MDL_ENGINE_03",
            "MDL_ENGINE_04",
            "MDL_ENGINE_05",
            "MDL_ENGINE_01",
            "MDL_ENGINE_02",
        ],
        config_key: "Engines",
        vanilla_flag: "LoadVanillaEngines",
    },
    Category {
        caption: "GUNS",
        key: "EXED_LIB_CAT_GUNS",
        oids: &[
            "MDL_CANNON_30_6",
            "MDL_CANNON_57_2",
            "MDL_CANNON_100_2",
            "MDL_CANNON_130",
            "MDL_CANNON_180",
            "MDL_CANNON_180_2",
            "MDL_CANNON_305_2",
            "MDL_RSZO_220",
        ],
        config_key: "Guns",
        vanilla_flag: "LoadVanillaGuns",
    },
    Category {
        caption: "SENSORS",
        key: "EXED_LIB_CAT_SENSORS",
        oids: &[
            "MDL_RADAR_01",
            "MDL_RADAR_02",
            "MDL_SPO_01",
            "MDL_SPO_02",
            "MDL_FCR_01",
            "MDL_FCR_02",
            "MDL_IRST_01",
            "MDL_JAMMER_01",
            "MDL_ANTENNA_01",
        ],
        config_key: "Sensors",
        vanilla_flag: "LoadVanillaSensors",
    },
    Category {
        caption: "EXPENDABLES",
        key: "EXED_LIB_CAT_EXPENDABLES",
        oids: &[
            "MDL_MISSILE_01",
            "MDL_MISSILE_03",
            "MDL_BOMB_01",
            "MDL_NUKE_01_CONV",
            "MDL_NUKE_02_CONV",
            "MDL_NUKE_03_CONV",
            "MDL_NUKE_04_CONV",
            "MDL_NUKE_01",
            "MDL_NUKE_02",
            "MDL_NUKE_03",
            "MDL_NUKE_04",
        ],
        config_key: "Expendables",
        vanilla_flag: "LoadVanillaExpendables",
    },
    Category {
        caption: "CRAFTS",
        key: "EXED_LIB_CAT_CRAFTS",
        oids: &["CRAFT_LA29", "CRAFT_T7"],
        config_key: "Crafts",
        vanilla_flag: "LoadVanillaCrafts",
    },
    Category {
        caption: "DEFENCE",
        key: "EXED_LIB_CAT_DEFENCE",
        oids: &["MDL_FLARES", "MDL_KAZ"],
        config_key: "Defences",
        vanilla_flag: "LoadVanillaDefences",
    },
    Category {
        caption: "GENERATORS",
        key: "EXED_LIB_CAT_GENERATORS",
        oids: &["MDL_GENERATOR_01", "MDL_GENERATOR_02"],
        config_key: "Generators",
        vanilla_flag: "LoadVanillaGenerators",
    },
    Category {
        caption: "QUARTERS",
        key: "EXED_LIB_CAT_QUARTERS",
        oids: &["MDL_QUARTERS_01", "MDL_QUARTERS_02"],
        config_key: "Quarters",
        vanilla_flag: "LoadVanillaQuarters",
    },
    Category {
        caption: "EMERGENCY",
        key: "EXED_LIB_CAT_EMERGENCY",
        oids: &["MDL_FSS_02", "MDL_EVAC"],
        config_key: "Emergency",
        vanilla_flag: "LoadVanillaEmergency",
    },
];

const TAB_CAPTIONS: [(&str, &str); TAB_COUNT] = [
    ("PART MENUS", "EXED_LIB_TAB_MENUS"),
    ("NEW PARTS", "EXED_LIB_TAB_NEW"),
    ("OTHER PARTS", "EXED_LIB_TAB_OTHER"),
    ("ALL PARTS", "EXED_LIB_TAB_ALL"),
];

struct State {
    panel: usize,
    list: usize,
    tabs: [usize; TAB_COUNT],
    categories: [usize; CATEGORY_COUNT],
    tab_captions: Vec<Vec<u8>>,
    category_captions: Vec<Vec<u8>>,
    search_field: usize,
    search_clear: usize,
    search_text: Vec<u8>,
    active_tab: usize,
    active_category: usize,
    original_root: usize,
    was_shown: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Our `ED_LIBRARY_INV` list pointer (avoids taking `STATE` inside the native layout seam).
static FILTER_LIST: AtomicUsize = AtomicUsize::new(0);
static FILTER_PANIC_LOGGED: AtomicBool = AtomicBool::new(false);
/// Sorted live library body pointers matching the current tab/category/search selection, or `None`
/// for the unfiltered flat view. Recomputed only when the filter changes (not per frame).
static FILTER_MATCH: Mutex<Option<Vec<usize>>> = Mutex::new(None);
/// Folded search tokens (each token must match `m_oid`, `m_name` or a localized name).
static FILTER_TOKENS: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
/// Cached native localization lookups keyed by the raw `m_oid`/`m_name` bytes.
static FILTER_LOCALE: Mutex<Option<HashMap<Vec<u8>, Vec<u8>>>> = Mutex::new(None);

/// Restyles and wires the CREATE panel after the native editor builder ran.
pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() {
        log::error!("hf_extended_editor: library tabs setup panicked");
    }
}

/// Releases the filter after the editor level was torn down.
pub(crate) fn cleanup() {
    FILTER_PANIC_LOGGED.store(false, Relaxed);
    FULL_STACK_MODE.store(FULL_STACK_SINGLE, Relaxed);
    FILTER_LIST.store(0, Relaxed);
    if let Ok(mut snapshot) = FILTER_MATCH.lock() {
        *snapshot = None;
    }
    if let Ok(mut tokens) = FILTER_TOKENS.lock() {
        tokens.clear();
    }
    if let Ok(mut locale) = FILTER_LOCALE.lock() {
        *locale = None;
    }
    if let Ok(mut members) = CATEGORY_MEMBERS.lock() {
        *members = None;
    }
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.take().is_some() {
        log::info!("hf_extended_editor: library tabs cleaned up");
    }
}

/// Keeps the list source in sync when the native panel is opened by another path, and mirrors
/// the search field's live text into the layout filter.
pub(crate) fn tick() {
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_mut() else {
        return;
    };
    if state.panel == 0 {
        return;
    }
    let shown = engine::state(state.panel) == Some(2);
    if shown != state.was_shown {
        state.was_shown = shown;
        log::info!(
            "hf_extended_editor: library panel visibility {}",
            if shown { "shown" } else { "hidden" }
        );
        if shown {
            let ok = switch_source(state);
            log::info!(
                "hf_extended_editor: library source -> legacy flat root {:#x} ok={ok}",
                state.original_root
            );
        }
    }
    if !shown || state.search_field == 0 {
        return;
    }
    let current =
        engine::read_escadra_bytes(state.search_field + engine::GUI_VALUE_STR).unwrap_or_default();
    if current != state.search_text {
        state.search_text = current;
        apply_search(state);
    }
}

/// Compacts matching bodies to the front of the layout scratch list while keeping every body in
/// the live `EDITOR_LIBRARY` node. Called from the `ObjectList_SetupGridLayout` seam every time the
/// native list lays out its grid.
pub(crate) extern "C" fn filter_layout_scratch(list: usize) {
    if list == 0 || list != FILTER_LIST.load(Relaxed) {
        return;
    }
    if catch_unwind(AssertUnwindSafe(|| filter_layout_inner())).is_err()
        && !FILTER_PANIC_LOGGED.swap(true, Relaxed)
    {
        log::error!(
            "hf_extended_editor: library layout filter panicked; showing the unfiltered grid"
        );
    }
}

fn filter_layout_inner() {
    let Ok(snapshot) = FILTER_MATCH.try_lock() else {
        return;
    };
    let Some(matched) = snapshot.as_ref() else {
        return;
    };
    // SAFETY: this seam runs on the game thread inside ObjectList_SetupGridLayout, right after the
    // native loop filled the static scratch array and its count from the list's owner children.
    unsafe {
        let raw_count = mem::i32_or(LAYOUT_SCRATCH_COUNT, 0);
        if raw_count <= 0 {
            return;
        }
        let count = (raw_count as usize).min(4096);
        if !mem::readable(LAYOUT_SCRATCH, count * std::mem::size_of::<usize>()) {
            return;
        }
        let scratch = LAYOUT_SCRATCH as *mut usize;
        let mut kept = 0usize;
        for index in 0..count {
            let body = *scratch.add(index);
            if body != 0 && matched.binary_search(&body).is_ok() {
                if kept != index {
                    *scratch.add(kept) = body;
                }
                kept += 1;
            }
        }
        mem::write::<i32>(LAYOUT_SCRATCH_COUNT, kept.min(count) as i32);
    }
}

/// Reloads the PART MENUS category membership from `Shipworks.json` on every editor entry.
///
/// The regular editor fills its `EDITOR_LIBRARY_*` flyouts from the same file (vanilla lists
/// gated by `LoadVanilla` / `LoadVanilla<Category>` plus the category's extra oid array), so the
/// extended PART MENUS follow the same configured contents instead of only the hardcoded vanilla
/// oids. A missing or invalid file falls back to the vanilla lists.
fn reload_category_members() {
    let config = match fs::read(SHIPWORKS_CONFIG_PATH) {
        Ok(bytes) => match parse_shipworks_config(&bytes) {
            Ok(config) => Some(config),
            Err(error) => {
                log::warn!(
                    "hf_extended_editor: {SHIPWORKS_CONFIG_PATH} invalid ({error}); PART MENUS use vanilla lists"
                );
                None
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            log::info!(
                "hf_extended_editor: {SHIPWORKS_CONFIG_PATH} not found; PART MENUS use vanilla lists"
            );
            None
        }
        Err(error) => {
            log::warn!(
                "hf_extended_editor: {SHIPWORKS_CONFIG_PATH} unreadable ({error}); PART MENUS use vanilla lists"
            );
            None
        }
    };
    let members = resolve_category_members(config.as_ref());
    let craft_index = CATEGORIES
        .iter()
        .position(|category| category.caption == "CRAFTS")
        .unwrap_or(9);
    if let Some(config) = &config {
        log::info!(
            "hf_extended_editor: PART MENUS membership from {SHIPWORKS_CONFIG_PATH} (arrays={}, LoadVanilla={}, CRAFTS={} oid(s)/{} configured)",
            config.array_count,
            config.load_vanilla,
            members.get(craft_index).map(|craft| craft.oids.len()).unwrap_or(0),
            members.get(craft_index).map(|craft| craft.configured).unwrap_or(0),
        );
    }
    *CATEGORY_MEMBERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(members);
}

fn resolve_category_members(config: Option<&ShipworksConfig>) -> Vec<CategoryMembers> {
    CATEGORIES
        .iter()
        .enumerate()
        .map(|(index, category)| {
            let mut oids = Vec::new();
            let mut configured = 0usize;
            match config {
                Some(config) => {
                    if config.load_vanilla || config.vanilla_flags[index] {
                        for oid in category.oids {
                            push_unique_oid(&mut oids, oid.as_bytes());
                        }
                    }
                    for oid in &config.lists[index] {
                        push_unique_oid(&mut oids, oid);
                    }
                    configured = config.lists[index].len();
                }
                None => {
                    for oid in category.oids {
                        push_unique_oid(&mut oids, oid.as_bytes());
                    }
                }
            }
            CategoryMembers { oids, configured }
        })
        .collect()
}

fn push_unique_oid(oids: &mut Vec<Vec<u8>>, oid: &[u8]) {
    if !oid.is_empty() && !oids.iter().any(|known| known.as_slice() == oid) {
        oids.push(oid.to_vec());
    }
}

fn effective_category_oids(category_index: usize) -> (Vec<Vec<u8>>, usize) {
    let guard = CATEGORY_MEMBERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(member) = guard
        .as_ref()
        .and_then(|members| members.get(category_index))
    {
        return (member.oids.clone(), member.configured);
    }
    let mut oids = Vec::new();
    if let Some(category) = CATEGORIES.get(category_index) {
        for oid in category.oids {
            push_unique_oid(&mut oids, oid.as_bytes());
        }
    }
    (oids, 0)
}

fn body_matches_category(body: usize, category_index: usize) -> bool {
    with_escadra_bytes(body + BODY_OID, |oid| {
        if oid.is_empty() {
            return false;
        }
        let guard = CATEGORY_MEMBERS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match guard.as_ref() {
            Some(members) => members
                .get(category_index)
                .map(|member| member.oids.iter().any(|known| known.as_slice() == oid))
                .unwrap_or(false),
            None => CATEGORIES
                .get(category_index)
                .map(|category| category.oids.iter().any(|known| oid == known.as_bytes()))
                .unwrap_or(false),
        }
    })
    .unwrap_or(false)
}

struct ShipworksConfig {
    load_vanilla: bool,
    vanilla_flags: [bool; CATEGORY_COUNT],
    lists: [Vec<Vec<u8>>; CATEGORY_COUNT],
    array_count: usize,
}

fn parse_shipworks_config(input: &[u8]) -> Result<ShipworksConfig, String> {
    let JsonValue::Object(entries) = JsonParser::parse(input)? else {
        return Err("top-level value is not an object".to_string());
    };
    let mut config = ShipworksConfig {
        load_vanilla: false,
        vanilla_flags: std::array::from_fn(|_| false),
        lists: std::array::from_fn(|_| Vec::new()),
        array_count: 0,
    };
    for (key, value) in &entries {
        if key.as_slice() == b"LoadVanilla" {
            match value {
                JsonValue::Bool(flag) => config.load_vanilla = *flag,
                _ => log::warn!(
                    "hf_extended_editor: Shipworks.json \"LoadVanilla\" must be true or false; ignored"
                ),
            }
        }
        for (index, category) in CATEGORIES.iter().enumerate() {
            if key.as_slice() == category.config_key.as_bytes() {
                match value {
                    JsonValue::Array(items) => {
                        config.array_count += 1;
                        for item in items {
                            match item {
                                JsonValue::String(oid) => {
                                    if !oid.is_empty() && !config.lists[index].contains(oid) {
                                        config.lists[index].push(oid.clone());
                                    }
                                }
                                _ => log::warn!(
                                    "hf_extended_editor: Shipworks.json \"{}\" contains a value that is not a part id; skipped",
                                    category.config_key
                                ),
                            }
                        }
                    }
                    _ => log::warn!(
                        "hf_extended_editor: Shipworks.json \"{}\" must be an array of part ids; ignored",
                        category.config_key
                    ),
                }
            }
            if key.as_slice() == category.vanilla_flag.as_bytes() {
                match value {
                    JsonValue::Bool(flag) => config.vanilla_flags[index] = *flag,
                    _ => log::warn!(
                        "hf_extended_editor: Shipworks.json \"{}\" must be true or false; ignored",
                        category.vanilla_flag
                    ),
                }
            }
        }
    }
    Ok(config)
}

#[derive(Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number,
    String(Vec<u8>),
    Array(Vec<JsonValue>),
    Object(Vec<(Vec<u8>, JsonValue)>),
}

struct JsonParser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a [u8]) -> Result<JsonValue, String> {
        let start = if input.starts_with(&[0xef, 0xbb, 0xbf]) {
            3
        } else {
            0
        };
        let mut parser = JsonParser { input, pos: start };
        let value = parser.value(0)?;
        parser.whitespace();
        if parser.pos != input.len() {
            return Err(format!("trailing data at byte {}", parser.pos));
        }
        Ok(value)
    }

    fn whitespace(&mut self) {
        while let Some(&byte) = self.input.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn expect(&mut self, expected: u8) -> Result<(), String> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!(
                "expected '{}' at byte {}",
                expected as char, self.pos
            ))
        }
    }

    fn literal(&mut self, literal: &[u8]) -> Result<(), String> {
        if self.input.get(self.pos..self.pos + literal.len()) == Some(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(format!("bad literal at byte {}", self.pos))
        }
    }

    fn value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > 64 {
            return Err("JSON is nested too deeply".to_string());
        }
        self.whitespace();
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                let mut entries = Vec::new();
                self.whitespace();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                loop {
                    self.whitespace();
                    let key = self.string()?;
                    self.whitespace();
                    self.expect(b':')?;
                    let value = self.value(depth + 1)?;
                    entries.push((key, value));
                    self.whitespace();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            break;
                        }
                        _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
                    }
                }
                Ok(JsonValue::Object(entries))
            }
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.whitespace();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.whitespace();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            break;
                        }
                        _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
                    }
                }
                Ok(JsonValue::Array(items))
            }
            Some(b'"') => Ok(JsonValue::String(self.string()?)),
            Some(b't') => {
                self.literal(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            Some(b'f') => {
                self.literal(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            Some(b'n') => {
                self.literal(b"null")?;
                Ok(JsonValue::Null)
            }
            Some(byte) if byte == b'-' || byte.is_ascii_digit() => {
                self.number()?;
                Ok(JsonValue::Number)
            }
            Some(byte) => Err(format!(
                "unexpected '{}' at byte {}",
                byte as char, self.pos
            )),
            None => Err("unexpected end of input".to_string()),
        }
    }

    fn string(&mut self) -> Result<Vec<u8>, String> {
        self.expect(b'"')?;
        let mut output = Vec::new();
        loop {
            let byte = self
                .input
                .get(self.pos)
                .copied()
                .ok_or_else(|| "unterminated string".to_string())?;
            self.pos += 1;
            match byte {
                b'"' => return Ok(output),
                b'\\' => {
                    let escape = self
                        .input
                        .get(self.pos)
                        .copied()
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.pos += 1;
                    match escape {
                        b'"' => output.push(b'"'),
                        b'\\' => output.push(b'\\'),
                        b'/' => output.push(b'/'),
                        b'b' => output.push(8),
                        b'f' => output.push(12),
                        b'n' => output.push(b'\n'),
                        b'r' => output.push(b'\r'),
                        b't' => output.push(b'\t'),
                        b'u' => {
                            let mut code = self.hex4()?;
                            if (0xd800..=0xdbff).contains(&code) {
                                if self.input.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err(format!("unpaired surrogate at byte {}", self.pos));
                                }
                                self.pos += 2;
                                let low = self.hex4()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err(format!("bad surrogate pair at byte {}", self.pos));
                                }
                                code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                            }
                            let character = char::from_u32(code).ok_or_else(|| {
                                format!("bad unicode escape at byte {}", self.pos)
                            })?;
                            let mut buffer = [0u8; 4];
                            output.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                        }
                        _ => return Err(format!("bad escape at byte {}", self.pos)),
                    }
                }
                0..=0x1f => return Err(format!("control byte in string at byte {}", self.pos)),
                _ => output.push(byte),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self
            .input
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "short unicode escape".to_string())?;
        let mut value = 0u32;
        for &digit in digits {
            let nibble = match digit {
                b'0'..=b'9' => digit - b'0',
                b'a'..=b'f' => digit - b'a' + 10,
                b'A'..=b'F' => digit - b'A' + 10,
                _ => return Err(format!("bad unicode digit at byte {}", self.pos)),
            };
            value = (value << 4) | u32::from(nibble);
        }
        self.pos += 4;
        Ok(value)
    }

    fn number(&mut self) -> Result<(), String> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(format!("bad number at byte {}", self.pos));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let fraction_start = self.pos;
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
            if self.pos == fraction_start {
                return Err(format!("bad fraction at byte {}", self.pos));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exponent_start = self.pos;
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
            if self.pos == exponent_start {
                return Err(format!("bad exponent at byte {}", self.pos));
            }
        }
        Ok(())
    }
}

/// True when a live library body passes the non-search tab filter.
fn body_matches_mode(body: usize, mode: usize, category_index: usize) -> bool {
    if body == 0 || !mem::readable(body, 0x20) {
        return false;
    }
    if (mem::u32_or(body + BODY_CODE, 0) & 0xf) != 0xf {
        return false;
    }
    match mode {
        1 => body_matches_category(body, category_index),
        2 => body_oid_valid(body) && !body_is_vanilla(body) && body_slot_type(body) != 0,
        3 => body_oid_valid(body) && !body_is_vanilla(body) && body_slot_type(body) == 0,
        _ => true,
    }
}

/// Handles clicks on the custom tab/category buttons; the native CREATE path keeps toggling the panel.
pub(crate) fn handle_click(element: usize, button: u32) -> bool {
    match catch_unwind(AssertUnwindSafe(|| handle_click_inner(element, button))) {
        Ok(handled) => handled,
        Err(_) => {
            log::error!("hf_extended_editor: library tab click panicked; keeping the panel usable");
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

    if let Some(index) = state.tabs.iter().position(|&gui| gui == element) {
        if button == 1 {
            let searching = search_is_active(state);
            if state.active_tab != index || searching {
                clear_search(state);
                if state.active_tab != index {
                    state.active_tab = index;
                    log::info!("hf_extended_editor: library tab -> {index}");
                }
                sync_category_visibility(state);
                refresh_button_labels(state);
                switch_source(state);
            }
        }
        return true;
    }

    if let Some(index) = state.categories.iter().position(|&gui| gui == element) {
        if button == 1 {
            let searching = search_is_active(state);
            if state.active_tab != 0 || state.active_category != index || searching {
                clear_search(state);
                state.active_tab = 0;
                state.active_category = index;
                log::info!("hf_extended_editor: library category -> {index}");
                sync_category_visibility(state);
                refresh_button_labels(state);
                switch_source(state);
            }
        }
        return true;
    }

    if state.search_clear != 0 && element == state.search_clear {
        if button == 1 {
            clear_search(state);
            update_filter_snapshot(state);
            reset_scroll(state.list);
            refresh_layout(state.list);
            log_filter_status(state);
            log::info!("hf_extended_editor: library search clear button");
        }
        return true;
    }

    false
}

fn restyle() {
    let panel = engine::find(PANEL_NAME);
    let list = engine::find(LIST_NAME);
    if panel == 0 || list == 0 {
        log::warn!(
            "hf_extended_editor: library elements missing (panel={panel:#x} list={list:#x}); skipping tabs"
        );
        return;
    }
    let original_root = mem::live_pointer(EDITOR_LIBRARY_PTR);
    if original_root == 0 || !mem::readable(original_root, 0x20) {
        log::warn!(
            "hf_extended_editor: editor library is null or unreadable; skipping library tabs"
        );
        return;
    }
    log::info!(
        "hf_extended_editor: library tabs before: panel {} list {} children={} root={original_root:#x}",
        engine::describe(panel),
        engine::describe(list),
        mem::i32_or(original_root + NODE_CHILDREN_COUNT, -1),
    );

    engine::resize_gui(panel, PANEL_WIDTH, PANEL_HEIGHT);
    engine::place(panel, PANEL_CENTER.0, PANEL_CENTER.1);

    let tab_captions = TAB_CAPTIONS
        .iter()
        .map(|(english, key)| locale::localized_caption(english, Some(key)))
        .collect();
    let category_captions = CATEGORIES
        .iter()
        .map(|category| locale::localized_caption(category.caption, Some(category.key)))
        .collect();
    reload_category_members();

    let mut tabs = [0usize; TAB_COUNT];
    for (index, x) in TAB_CENTERS_X.iter().enumerate() {
        let name = format!("EXED_LIB_TAB_{index}\0");
        tabs[index] = make_button(
            panel,
            name.as_bytes(),
            TAB_WIDTH,
            TAB_HEIGHT,
            (*x, TAB_CENTER_Y),
            5.0,
        )
        .unwrap_or(0);
    }

    let mut categories = [0usize; CATEGORY_COUNT];
    for index in 0..CATEGORY_COUNT {
        let name = format!("EXED_LIB_CAT_{index}\0");
        let y = CAT_FIRST_CENTER_Y + index as f32 * CAT_STEP_Y;
        categories[index] = make_button(
            panel,
            name.as_bytes(),
            CAT_WIDTH,
            CAT_HEIGHT,
            (CAT_CENTER_X, y),
            4.0,
        )
        .unwrap_or(0);
    }

    let search_label_caption = locale::localized_caption("SEARCH", Some("EXED_LIB_SEARCH_LABEL"));
    let search_label = make_label(
        panel,
        b"EXED_LIB_SEARCH_LABEL\0",
        SEARCH_LABEL_WIDTH,
        SEARCH_HEIGHT,
        (SEARCH_LABEL_X, SEARCH_CENTER_Y),
    )
    .unwrap_or(0);
    if search_label != 0 {
        apply_caption(
            search_label,
            SEARCH_LABEL_WIDTH,
            &search_label_caption,
            true,
        );
    }
    let search_field = make_text_field(
        panel,
        b"EXED_LIB_SEARCH\0",
        SEARCH_FIELD_WIDTH,
        SEARCH_HEIGHT,
        (SEARCH_FIELD_X, SEARCH_CENTER_Y),
    )
    .unwrap_or(0);
    let search_clear_caption =
        locale::localized_caption_keyed("X", "SEARCH_CLEAR", Some("EXED_LIB_SEARCH_CLEAR"));
    let search_clear = make_button(
        panel,
        b"EXED_LIB_SEARCH_CLEAR\0",
        SEARCH_CLEAR_WIDTH,
        SEARCH_HEIGHT,
        (SEARCH_CLEAR_X, SEARCH_CENTER_Y),
        4.0,
    )
    .unwrap_or(0);
    if search_clear != 0 {
        apply_caption(
            search_clear,
            SEARCH_CLEAR_WIDTH,
            &search_clear_caption,
            false,
        );
    }
    FILTER_LIST.store(list, Relaxed);
    if let Ok(mut snapshot) = FILTER_MATCH.lock() {
        *snapshot = None;
    }
    if let Ok(mut tokens) = FILTER_TOKENS.lock() {
        tokens.clear();
    }
    if let Ok(mut locale) = FILTER_LOCALE.lock() {
        *locale = None;
    }

    let state = State {
        panel,
        list,
        tabs,
        categories,
        tab_captions,
        category_captions,
        search_field,
        search_clear,
        search_text: Vec::new(),
        active_tab: 0,
        active_category: 0,
        original_root,
        was_shown: false,
    };

    sync_category_visibility(&state);
    refresh_button_labels(&state);
    engine::place(list, LIST_CENTER_X_CATEGORIES, LIST_CENTER_Y);
    if search_field != 0 {
        log::info!(
            "hf_extended_editor: library search field {} code={:#x} textable={} clickable={} focusable={} fontcolor={:#x}",
            engine::describe(search_field),
            mem::u32_or(search_field + 0x28, 0),
            mem::u8_or(search_field + engine::GUI_TEXTABLE, 0),
            mem::u8_or(search_field + engine::GUI_CLICKABLE, 0),
            mem::u8_or(search_field + engine::BODY_FOCUSABLE, 0),
            mem::u32_or(search_field + GUI_FONT_COLOR, 0),
        );
    }
    update_filter_snapshot(&state);
    let ok = set_list_source(list, original_root);
    log::info!("hf_extended_editor: library source -> legacy flat root {original_root:#x} ok={ok}");
    log_filter_status(&state);
    log::info!(
        "hf_extended_editor: library tabs built {} tab(s), {} category button(s), search label={search_label:#x} field={search_field:#x} clear={search_clear:#x}",
        state.tabs.iter().filter(|&&gui| gui != 0).count(),
        state.categories.iter().filter(|&&gui| gui != 0).count(),
    );
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(state);
}

fn make_button(
    parent: usize,
    name: &[u8],
    width: f32,
    height: f32,
    position: (f32, f32),
    text_shift_y: f32,
) -> Option<usize> {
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
    }?;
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
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, text_shift_y);
    }
    engine::gui_load(gui);
    Some(gui)
}

fn make_label(
    parent: usize,
    name: &[u8],
    width: f32,
    height: f32,
    position: (f32, f32),
) -> Option<usize> {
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
                focusable: false,
                clickable: false,
            },
        )
    }?;
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, FONT_14);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 0.0);
    }
    engine::gui_load(gui);
    Some(gui)
}

/// Builds a native text-entry field styled like the legacy `ED_PROP_*` fields.
fn make_text_field(
    parent: usize,
    name: &[u8],
    width: f32,
    height: f32,
    position: (f32, f32),
) -> Option<usize> {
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
    }?;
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
        mem::write::<u32>(gui + GUI_FONT_COLOR, FONT_COLOR_WHITE);
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<i32>(gui + engine::GUI_ALIGN, 0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, SEARCH_TEXT_SHIFT_X);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 0.0);
    }
    engine::gui_load(gui);
    set_field_text(gui, b"");
    Some(gui)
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
    // SAFETY: `field` is the live search GUI and the temporary is NUL-terminated.
    unsafe {
        let set: unsafe extern "C" fn(*mut u8, *const u8) = std::mem::transmute(set_fn);
        set(field as *mut u8, terminated.as_ptr());
    }
}

fn search_is_active(state: &State) -> bool {
    !state.search_text.is_empty()
        || FILTER_TOKENS
            .lock()
            .map(|tokens| !tokens.is_empty())
            .unwrap_or(false)
}

fn clear_search(state: &mut State) {
    if !search_is_active(state) {
        return;
    }
    state.search_text.clear();
    set_field_text(state.search_field, b"");
    if state.search_field != 0 && mem::readable(state.search_field + GUI_EDIT_BACKUP, 0x20) {
        // Keep a later Esc from restoring the old query from the edit-session backup.
        engine::assign_escadra_bytes(state.search_field + GUI_EDIT_BACKUP, b"");
    }
    if let Ok(mut tokens) = FILTER_TOKENS.lock() {
        tokens.clear();
    }
    log::info!("hf_extended_editor: library search cleared");
}

fn apply_search(state: &mut State) {
    let tokens = build_tokens(&state.search_text);
    if tokens.is_empty() {
        if let Ok(mut guard) = FILTER_TOKENS.lock() {
            guard.clear();
        }
        update_filter_snapshot(state);
        reset_scroll(state.list);
        refresh_layout(state.list);
        log::info!("hf_extended_editor: library search cleared (blank query)");
        return;
    }
    if let Ok(mut guard) = FILTER_TOKENS.lock() {
        *guard = tokens.clone();
    }
    let switched = state.active_tab != 3;
    if switched {
        state.active_tab = 3;
        log::info!("hf_extended_editor: library search switched to ALL PARTS");
        sync_category_visibility(state);
        refresh_button_labels(state);
    }
    let matched = update_filter_snapshot(state).unwrap_or_default();
    reset_scroll(state.list);
    refresh_layout(state.list);
    let bodies = library_bodies(state.original_root);
    let sample = matched
        .iter()
        .take(8)
        .map(|&body| {
            let oid = body_oid(body);
            let localized = engine::lookup_string_raw(&oid)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default();
            if localized.is_empty() || localized == oid {
                format!("{}({})", oid, body_name(body))
            } else {
                format!("{}({},{localized})", oid, body_name(body))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    log::info!(
        "hf_extended_editor: library search '{}' matches {}/{} {sample}",
        String::from_utf8_lossy(&state.search_text).trim(),
        matched.len(),
        bodies.len()
    );
}

fn refresh_button_labels(state: &State) {
    for (index, &gui) in state.tabs.iter().enumerate() {
        if gui == 0 {
            continue;
        }
        apply_caption(
            gui,
            TAB_WIDTH,
            &state.tab_captions[index],
            index == state.active_tab,
        );
    }
    for (index, &gui) in state.categories.iter().enumerate() {
        if gui == 0 {
            continue;
        }
        apply_caption(
            gui,
            CAT_WIDTH,
            &state.category_captions[index],
            state.active_tab == 0 && index == state.active_category,
        );
    }
}

fn apply_caption(gui: usize, width: f32, caption: &[u8], active: bool) {
    let color = if active { COLOR_ACTIVE } else { COLOR_INACTIVE };
    let mut markup = format!(
        "{{font={FONT_14_NAME}}}{{align=2}}{{max={}}}{{color={color}}}",
        width - 8.0
    )
    .into_bytes();
    markup.extend_from_slice(caption);
    // SAFETY: gui is one of our live panel children on the game thread.
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
}

fn sync_category_visibility(state: &State) {
    let show = state.active_tab == 0;
    for &gui in &state.categories {
        if gui == 0 {
            continue;
        }
        if show {
            engine::set_visible_with_glossary(gui, true);
        } else {
            engine::set_visible_with_glossary(gui, false);
        }
    }
    let list_x = if show {
        LIST_CENTER_X_CATEGORIES
    } else {
        LIST_CENTER_X_OTHER
    };
    engine::place(state.list, list_x, LIST_CENTER_Y);
}

fn switch_source(state: &mut State) -> bool {
    let list = state.list;
    if list == 0 {
        return false;
    }
    update_filter_snapshot(state);
    reset_scroll(list);
    let ok = refresh_layout(list);
    log::info!(
        "hf_extended_editor: library filter tab={} category={} root={:#x} ok={ok}",
        state.active_tab,
        state.active_category,
        state.original_root,
    );
    log_filter_status(state);
    ok
}

/// Recomputes the matching live library body list for the current tab/category/search state.
/// Returns the snapshot (`None` = unfiltered flat view) and stores it for the layout hook.
fn update_filter_snapshot(state: &State) -> Option<Vec<usize>> {
    let tokens = FILTER_TOKENS
        .lock()
        .map(|tokens| tokens.clone())
        .unwrap_or_default();
    let bodies = library_bodies(state.original_root);
    let snapshot = if !tokens.is_empty() {
        let mut locale = FILTER_LOCALE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Some(
            bodies
                .iter()
                .copied()
                .filter(|&body| body_matches(body, &tokens, &mut locale))
                .collect::<Vec<_>>(),
        )
    } else {
        match state.active_tab {
            0 => Some(
                bodies
                    .iter()
                    .copied()
                    .filter(|&body| body_matches_mode(body, 1, state.active_category))
                    .collect::<Vec<_>>(),
            ),
            1 => Some(
                bodies
                    .iter()
                    .copied()
                    .filter(|&body| body_matches_mode(body, 2, 0))
                    .collect::<Vec<_>>(),
            ),
            2 => Some(
                bodies
                    .iter()
                    .copied()
                    .filter(|&body| body_matches_mode(body, 3, 0))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        }
    };
    let stored = snapshot.as_ref().map(|matched| {
        let mut sorted = matched.clone();
        sorted.sort_unstable();
        sorted
    });
    let result = snapshot;
    if let Ok(mut guard) = FILTER_MATCH.lock() {
        *guard = stored;
    }
    let mode = match state.active_tab {
        0 => FULL_STACK_SINGLE,
        3 => FULL_STACK_TAKE,
        _ => FULL_STACK_COPY,
    };
    FULL_STACK_MODE.store(mode, Relaxed);
    result
}

/// Computes the `R8D` count for the native ctrl+LMB branch in `GUI_ClickFunc`.
///
/// PART MENUS (tab 0) clamps ctrl+LMB to a single pick. NEW/OTHER PARTS (tabs 1/2) keep the safe
/// clone behavior: the prototype's count is temporarily doubled before native `Shop_BuyPart`
/// runs, so its copy branch clones the whole stack and its own `count` subtraction restores the
/// prototype's original count. ALL PARTS (tab 3, and search results, which switch to ALL PARTS)
/// returns the vanilla full-stack count so `Shop_BuyPart` detaches the prototype from the library
/// (vanilla take-whole-stack).
pub(crate) extern "C" fn full_stack_count(body: usize) -> u32 {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mode = FULL_STACK_MODE.load(Relaxed);
        let original = mem::i32_or(body + BODY_COUNT, 1);
        if mode == FULL_STACK_SINGLE {
            return 1;
        }
        if mode == FULL_STACK_TAKE {
            // Vanilla behavior: Shop_BuyPart detaches the prototype when count <= requested.
            return original.max(0) as u32;
        }
        if original <= 0 {
            return 0;
        }
        // Only the normal (non-blueprint) prototype branch clones and subtracts `count` back.
        if body != 0
            && mem::readable(body + BODY_COUNT, 4)
            && mem::u8_or(body + BODY_BLUEPRINT_FLAG, 0) == 0
        {
            if let Some(doubled) = original.checked_mul(2) {
                // SAFETY: the Body fields were just proved readable; the live prototype stays in
                // the library and Shop_BuyPart's copy branch will subtract `original` afterwards.
                unsafe { mem::write::<i32>(body + BODY_COUNT, doubled) };
            }
        }
        original as u32
    }));
    result.unwrap_or(1)
}

/// Invokes the ObjectList's own layout virtual so a filter change is visible in the same frame.
fn refresh_layout(list: usize) -> bool {
    if list == 0 || !mem::readable(list, 8) {
        return false;
    }
    let vtable = mem::pointer(list);
    if vtable == 0 {
        return false;
    }
    let layout_fn = mem::pointer(vtable + OBJECT_LIST_LAYOUT_SLOT);
    if layout_fn == 0 {
        return false;
    }
    let layout: unsafe extern "C" fn(*mut u8) -> bool = unsafe { std::mem::transmute(layout_fn) };
    let result =
        catch_unwind(AssertUnwindSafe(|| unsafe { layout(list as *mut u8) })).unwrap_or(false);
    if !result {
        log::warn!("hf_extended_editor: ObjectList layout returned false");
    }
    result
}

/// Logs missing category oids separately from an empty category so the panel stays diagnosable.
fn log_filter_status(state: &State) {
    if search_is_active(state) {
        return;
    }
    let bodies = library_bodies(state.original_root);
    match state.active_tab {
        0 => {
            let Some(category) = CATEGORIES.get(state.active_category) else {
                return;
            };
            let (oids, configured) = effective_category_oids(state.active_category);
            let mut matched = 0usize;
            for oid in &oids {
                let present = bodies.iter().any(|&body| {
                    with_escadra_bytes(body + BODY_OID, |bytes| bytes == oid.as_slice())
                        .unwrap_or(false)
                });
                if present {
                    matched += 1;
                } else {
                    log::warn!(
                        "hf_extended_editor: category {} oid '{}' missing from library",
                        category.caption,
                        String::from_utf8_lossy(oid)
                    );
                }
            }
            if matched == 0 {
                log::warn!(
                    "hf_extended_editor: category {} has no library bodies (0/{} present, configured={configured}, library_bodies={})",
                    category.caption,
                    oids.len(),
                    bodies.len()
                );
            } else {
                log::info!(
                    "hf_extended_editor: category {} matched {matched}/{} oid(s) (configured={configured}), library_bodies={}",
                    category.caption,
                    oids.len(),
                    bodies.len()
                );
            }
        }
        1 | 2 => {
            let mode = if state.active_tab == 1 { 2 } else { 3 };
            let matched = bodies
                .iter()
                .filter(|&&body| body_matches_mode(body, mode, 0))
                .count();
            log::info!(
                "hf_extended_editor: library tab={} matched {matched}/{} body(ies)",
                state.active_tab,
                bodies.len()
            );
        }
        _ => {}
    }
}

fn set_list_source(list: usize, node: usize) -> bool {
    catch_unwind(AssertUnwindSafe(|| set_list_source_inner(list, node))).unwrap_or_else(|_| {
        log::error!("hf_extended_editor: set list source panicked; keeping the live library root");
        false
    })
}

fn set_list_source_inner(list: usize, node: usize) -> bool {
    if list == 0 || node == 0 || !mem::readable(list, 8) {
        return false;
    }
    let vtable = mem::pointer(list);
    if vtable == 0 {
        return false;
    }
    let owner_fn = mem::pointer(vtable + OBJECT_LIST_OWNER_SLOT);
    let linked_fn = mem::pointer(vtable + OBJECT_LIST_LINKED_SLOT);
    let layout_fn = mem::pointer(vtable + OBJECT_LIST_LAYOUT_SLOT);
    if owner_fn == 0 || layout_fn == 0 {
        log::error!(
            "hf_extended_editor: ObjectList vtable slots missing owner={owner_fn:#x} layout={layout_fn:#x}"
        );
        return false;
    }
    let old_owner = mem::live_pointer(list + 0xe70 + 8);
    let slider = mem::live_pointer(list + OBJECT_LIST_SLIDER_NODE);
    log::info!(
        "hf_extended_editor: set list source {node:#x} (old owner {old_owner:#x}, slider {slider:#x})"
    );

    // SAFETY: list is the live ED_LIBRARY_INV ObjectList on the game thread.
    unsafe {
        let set_owner: unsafe extern "C" fn(*mut u8, usize) = std::mem::transmute(owner_fn);
        set_owner(list as *mut u8, node);
        if linked_fn != 0 {
            let set_linked: unsafe extern "C" fn(*mut u8, usize) = std::mem::transmute(linked_fn);
            set_linked(list as *mut u8, node);
        }
    }
    reset_scroll(list);
    let layout: unsafe extern "C" fn(*mut u8) -> bool = unsafe { std::mem::transmute(layout_fn) };
    // SAFETY: same layout virtual the engine calls for an active ObjectList.
    let result = unsafe { layout(list as *mut u8) };
    if !result {
        log::warn!("hf_extended_editor: ObjectList layout returned false");
    }
    result
}

fn reset_scroll(list: usize) {
    let slider = mem::live_pointer(list + OBJECT_LIST_SLIDER_NODE);
    if slider == 0 || !mem::readable(slider, 8) {
        return;
    }
    let vtable = mem::pointer(slider);
    if vtable == 0 {
        return;
    }
    let set_fn = mem::pointer(vtable + GUI_SET_VALUE_SLOT);
    if set_fn == 0 {
        return;
    }
    // SAFETY: slider is the live INV_SLIDER child of ED_LIBRARY_INV; setting its value to 0 resets
    // the ObjectList page offset to the first page.
    unsafe {
        let set: unsafe extern "C" fn(*mut u8, f32) = std::mem::transmute(set_fn);
        set(slider as *mut u8, 0.0);
    }
}

fn library_bodies(root: usize) -> Vec<usize> {
    if root == 0 || !mem::readable(root, 0x20) {
        return Vec::new();
    }
    engine::children(root)
        .into_iter()
        .take(4096)
        .filter(|&body| {
            body != 0
                && mem::readable(body, 0x20)
                && (mem::u32_or(body + BODY_CODE, 0) & 0xf) == 0xf
        })
        .collect()
}

fn body_oid(body: usize) -> String {
    let bytes = engine::read_escadra_bytes(body + BODY_OID).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn body_name(body: usize) -> String {
    let bytes = engine::read_escadra_bytes(body + NODE_NAME).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn body_slot_type(body: usize) -> i32 {
    mem::i32_or(body + BODY_SLOT_TYPE, 0)
}

fn body_oid_valid(body: usize) -> bool {
    with_escadra_bytes(body + BODY_OID, |bytes| !bytes.is_empty()).unwrap_or(false)
}

fn body_is_vanilla(body: usize) -> bool {
    with_escadra_bytes(body + BODY_OID, |oid| {
        !oid.is_empty()
            && CATEGORIES
                .iter()
                .any(|category| category.oids.iter().any(|known| oid == known.as_bytes()))
    })
    .unwrap_or(false)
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

fn fold_byte(byte: u8) -> u8 {
    match byte {
        b'A'..=b'Z' => byte + 0x20,
        0xC0..=0xDF => byte + 0x20, // CP1251 Cyrillic uppercase А-Я
        0xA8 => 0xB8,               // CP1251 Ё -> ё
        _ => byte,
    }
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

fn with_escadra_bytes<R>(address: usize, callback: impl FnOnce(&[u8]) -> R) -> Option<R> {
    if address == 0 || !mem::readable(address, 0x20) {
        return None;
    }
    let length = mem::u64_or(address + 0x10, 0) as usize;
    if length > 1 << 24 {
        return None;
    }
    if length == 0 {
        return Some(callback(&[]));
    }
    let capacity = mem::u64_or(address + 0x18, 0) as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return None;
    }
    // SAFETY: just proved readable for `length` bytes; the callback cannot outlive the borrow.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    Some(callback(bytes))
}

fn localized_lookup<'a>(cache: &'a mut Option<HashMap<Vec<u8>, Vec<u8>>>, key: &[u8]) -> &'a [u8] {
    if key.is_empty() {
        return &[];
    }
    let map = cache.get_or_insert_with(HashMap::new);
    if !map.contains_key(key) {
        let localized = std::str::from_utf8(key)
            .ok()
            .and_then(engine::lookup_string_raw)
            .unwrap_or_default();
        map.insert(key.to_vec(), localized);
    }
    map.get(key).map(Vec::as_slice).unwrap_or(&[])
}

fn field_contains(
    address: usize,
    token: &[u8],
    locale: &mut Option<HashMap<Vec<u8>, Vec<u8>>>,
) -> bool {
    with_escadra_bytes(address, |bytes| {
        if contains_folded(bytes, token) {
            return true;
        }
        let localized = localized_lookup(locale, bytes);
        !localized.is_empty() && contains_folded(localized, token)
    })
    .unwrap_or(false)
}

fn body_matches(
    body: usize,
    tokens: &[Vec<u8>],
    locale: &mut Option<HashMap<Vec<u8>, Vec<u8>>>,
) -> bool {
    if body == 0 || !mem::readable(body, 0x20) {
        return false;
    }
    if (mem::u32_or(body + BODY_CODE, 0) & 0xf) != 0xf {
        return false;
    }
    tokens.iter().all(|token| {
        field_contains(body + BODY_OID, token, locale)
            || field_contains(body + NODE_NAME, token, locale)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_fold_ascii_and_cp1251_case() {
        assert_eq!(
            build_tokens(b"  Ferma 2X2 "),
            vec![b"ferma".to_vec(), b"2x2".to_vec()]
        );
        assert_eq!(fold_byte(0xC0), 0xE0); // А -> а
        assert_eq!(fold_byte(0xA8), 0xB8); // Ё -> ё
        assert!(contains_folded(b"MDL_FERMA2X2_01", b"ferma2x2"));
        assert!(!contains_folded(b"MDL_FERMA2X2_01", b"armor"));
    }

    #[test]
    fn empty_query_tokens_do_not_filter() {
        assert!(build_tokens(b"   ").is_empty());
    }

    fn craft_index() -> usize {
        CATEGORIES
            .iter()
            .position(|category| category.caption == "CRAFTS")
            .unwrap()
    }

    #[test]
    fn shipworks_config_reads_flags_and_lists() {
        let config = parse_shipworks_config(
            br#"{
                "LoadVanilla": false,
                "LoadVanillaCrafts": true,
                "Crafts": ["CRAFT_MB110", "CRAFT_MB111", 42],
                "Hulls": "not an array",
                "CustomMenus": [{"Button": "ITEM_PAPERS", "Parts": ["MDL_QUARTERS_01"]}]
            }"#,
        )
        .unwrap();
        let crafts = craft_index();
        assert!(!config.load_vanilla);
        assert!(config.vanilla_flags[crafts]);
        assert_eq!(
            config.lists[crafts],
            vec![b"CRAFT_MB110".to_vec(), b"CRAFT_MB111".to_vec()]
        );
        assert_eq!(config.array_count, 1);
    }

    #[test]
    fn shipworks_config_rejects_invalid_json() {
        assert!(parse_shipworks_config(b"{\"Crafts\": [\"A\",]").is_err());
        assert!(parse_shipworks_config(b"[]").is_err());
    }

    #[test]
    fn category_members_follow_config_or_vanilla_fallback() {
        let crafts = craft_index();
        let vanilla = resolve_category_members(None);
        assert_eq!(
            vanilla[crafts].oids,
            vec![b"CRAFT_LA29".to_vec(), b"CRAFT_T7".to_vec()]
        );
        assert_eq!(vanilla[crafts].configured, 0);

        let config = parse_shipworks_config(
            br#"{
                "LoadVanilla": true,
                "Crafts": ["CRAFT_MB110", "MDL_FERMA2X2_WALKER"]
            }"#,
        )
        .unwrap();
        let members = resolve_category_members(Some(&config));
        assert_eq!(
            members[crafts].oids,
            vec![
                b"CRAFT_LA29".to_vec(),
                b"CRAFT_T7".to_vec(),
                b"CRAFT_MB110".to_vec(),
                b"MDL_FERMA2X2_WALKER".to_vec(),
            ]
        );
        assert_eq!(members[crafts].configured, 2);

        let no_vanilla = parse_shipworks_config(br#"{"Crafts": ["CRAFT_MB110"]}"#).unwrap();
        let members = resolve_category_members(Some(&no_vanilla));
        assert_eq!(members[crafts].oids, vec![b"CRAFT_MB110".to_vec()]);
    }
}
