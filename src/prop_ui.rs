//! Collapsible vertical re-layout of the extended editor's legacy EDIT PROPERTIES panel.
//!
//! Keeps the native gray `Panel` background and caption on `ED_PROP_PANEL`, every native
//! `ED_PROP_*` control and all native edit/display/click handlers. The panel gets a narrow 480 px
//! vertical two-column layout (like the legacy panel) whose width/height fit the screen, with five
//! clickable section headers that expand/collapse one section at a time (single-open accordion).
//! `parts.seria` (Body) sections use an amber accent, `OL.seria` shared stats a cyan accent.

use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_PROP_PANEL\0";
const PANEL_LEFT: f32 = -940.0;
const PANEL_TOP: f32 = -325.0;
const ACCENT_W: f32 = 4.0;
const ACCENT_H: f32 = 16.0;
const HEADER_HIT_W: f32 = 448.0;
const CAPTION_GAP: f32 = 7.0;
const CAPTION_MAX_WIDTH: f32 = 300.0;
const GUI_FONT_COLOR: usize = 0xa8c;

const FONT_14: &[u8] = b"dinpro_14_reg\0";
const FONT_18: &[u8] = b"dinpro_18_med\0";

const BODY_ACCENT: u32 = 0xffffb74d;
const OL_ACCENT: u32 = 0xff4fc3f7;
const TEXT_WHITE: u32 = 0xffffffff;
const TEXT_OL: u32 = 0xffb3e5fc;
const TEXT_BODY_SUB: u32 = 0xffffe0b2;
const TEXT_MUTED: u32 = 0xff90a4ae;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Body,
    BodySub,
    Ol,
}

impl Role {
    fn accent(self) -> u32 {
        match self {
            Role::Ol => OL_ACCENT,
            Role::Body | Role::BodySub => BODY_ACCENT,
        }
    }

    fn text(self) -> u32 {
        match self {
            Role::Ol => TEXT_OL,
            Role::Body => TEXT_WHITE,
            Role::BodySub => TEXT_BODY_SUB,
        }
    }
}

struct SectionSpec {
    title: &'static str,
    semantic: &'static str,
    legacy: &'static str,
    role: Role,
    height: f32,
}

struct FieldSpec {
    section: usize,
    id: &'static CStr,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    caption: Option<(&'static str, &'static str)>,
}

struct ButtonSpec {
    section: usize,
    id: &'static CStr,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct WidgetSpec {
    section: usize,
    id: &'static CStr,
    x: f32,
    y: f32,
}

struct ExtraLabelSpec {
    section: usize,
    english: &'static str,
    legacy: &'static str,
    left_x: f32,
    y: f32,
    h: f32,
    font: &'static str,
    color: u32,
}

#[derive(Clone, Copy)]
struct HeaderHandles {
    hitbox: usize,
    label: usize,
    bar: usize,
}

struct State {
    panel: usize,
    fields: Vec<usize>,
    captions: Vec<usize>,
    buttons: Vec<usize>,
    widgets: Vec<usize>,
    headers: Vec<HeaderHandles>,
    extra_labels: Vec<usize>,
    open: Option<usize>,
    height: f32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

// vertical 480-wide accordion layout; coordinates are local panel-center coordinates and
// section-relative center offsets.
const PANEL_W: f32 = 480.0;
const CONTENT_TOP: f32 = 38.0;
const HEADER_H: f32 = 24.0;
const HEADER_STEP: f32 = 28.0;
const SECTION_GAP: f32 = 6.0;
const BOTTOM_MARGIN: f32 = 14.0;
const LEFT_MARGIN: f32 = 16.0;
const CONTENT_W: f32 = 448.0;
const ACCENT_X: f32 = 19.0 - 240.0; // center x local for 4px bar at x=17..21
const HEADER_TEXT_LEFT: f32 = 30.0 - 240.0; // local x of left-aligned header text
const SECTION_HEIGHTS: [f32; 5] = [102.0, 90.0, 432.0, 122.0, 272.0];

const SECTIONS: [SectionSpec; 5] = [
    SectionSpec {
        title: "1. COLLISION & MODULE TAGS",
        semantic: "PROP_SECTION_COLLISION",
        legacy: "EXED_PROP_SECTION_1",
        role: Role::Body,
        height: 102.0,
    },
    SectionSpec {
        title: "2. IDENTITY",
        semantic: "PROP_SECTION_IDENTITY",
        legacy: "EXED_PROP_SECTION_2",
        role: Role::Body,
        height: 90.0,
    },
    SectionSpec {
        title: "3A. OL.SERIA - SHARED PART STATS",
        semantic: "PROP_SECTION_OL_STATS",
        legacy: "EXED_PROP_SECTION_3",
        role: Role::Ol,
        height: 432.0,
    },
    SectionSpec {
        title: "3B. PARTS.SERIA - BODY PHYSICS",
        semantic: "PROP_SECTION_BODY_PHYSICS",
        legacy: "EXED_PROP_SECTION_4",
        role: Role::BodySub,
        height: 122.0,
    },
    SectionSpec {
        title: "4. LOGIC, TRANSFORM & PLACEMENT",
        semantic: "PROP_SECTION_LOGIC",
        legacy: "EXED_PROP_SECTION_5",
        role: Role::Body,
        height: 272.0,
    },
];

const FIELDS: &[FieldSpec] = &[
    FieldSpec {
        section: 1,
        id: c"ED_PROP_NAME",
        x: -68.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 1,
        id: c"ED_PROP_OID",
        x: 158.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 1,
        id: c"ED_PROP_SHIPNAME",
        x: -68.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 1,
        id: c"ED_PROP_COUNT",
        x: 158.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 1,
        id: c"ED_PROP_DESC",
        x: -68.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 1,
        id: c"ED_PROP_ICON",
        x: 158.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_PRICE",
        x: -68.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_RESOURCE",
        x: 158.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_ARMOR",
        x: -68.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_POWER",
        x: 158.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_POWER_NEED",
        x: -68.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: Some(("POWER NEED", "EXED_PROP_POWER_NEED")),
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_POWER_PRIORITY",
        x: 158.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: Some(("POWER PRI", "EXED_PROP_POWER_PRIORITY")),
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_AMMOBOX",
        x: -68.0,
        y: 109.0,
        w: 100.0,
        h: 26.0,
        caption: Some(("AMMO BOX", "EXED_PROP_AMMOBOX")),
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_AMMOBOX_NEED",
        x: 158.0,
        y: 109.0,
        w: 100.0,
        h: 26.0,
        caption: Some(("AMMO NEED", "EXED_PROP_AMMOBOX_NEED")),
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_AMMOBOX_PRI",
        x: -68.0,
        y: 141.0,
        w: 100.0,
        h: 26.0,
        caption: Some(("AMMO PRI", "EXED_PROP_AMMOBOX_PRI")),
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_FUEL_NEED",
        x: 158.0,
        y: 141.0,
        w: 100.0,
        h: 26.0,
        caption: Some(("FUEL NEED", "EXED_PROP_FUEL_NEED")),
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_THRUST",
        x: -68.0,
        y: 173.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_AT",
        x: 158.0,
        y: 173.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_LEGFORCE",
        x: -68.0,
        y: 205.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_ROTATION",
        x: 158.0,
        y: 205.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_BURN_TEMP",
        x: -68.0,
        y: 237.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_BURN_GEN",
        x: 158.0,
        y: 237.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_WEAPON_AMMO",
        x: -68.0,
        y: 269.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_WEAPON_TYPE",
        x: 158.0,
        y: 269.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_WEAPON_LOAD",
        x: -68.0,
        y: 301.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_WEAPON_RELOAD",
        x: 158.0,
        y: 301.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 2,
        id: c"ED_PROP_WEAPON_RATE",
        x: -68.0,
        y: 333.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_DENSITY",
        x: -68.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_BRIGHTNESS",
        x: 158.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_HP",
        x: -68.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_EXPLOSIVE",
        x: -68.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_EXPLOSIVE_R",
        x: 158.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_FUEL",
        x: -68.0,
        y: 109.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 3,
        id: c"ED_PROP_BURN_HP",
        x: 158.0,
        y: 109.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_GLOGIC",
        x: -68.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_STAGE",
        x: 158.0,
        y: 13.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_ROTAT",
        x: -68.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_Z",
        x: 158.0,
        y: 45.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_SCALE_X",
        x: -68.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_SCALE_Y",
        x: 158.0,
        y: 77.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_ELOGIC",
        x: -68.0,
        y: 109.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_TILEGROUP",
        x: 158.0,
        y: 109.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_TILESCRIPT",
        x: -68.0,
        y: 141.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
    FieldSpec {
        section: 4,
        id: c"ED_PROP_FLOOR",
        x: -68.0,
        y: 173.0,
        w: 100.0,
        h: 26.0,
        caption: None,
    },
];

const BUTTONS: &[ButtonSpec] = &[
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER1",
        x: -181.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER2",
        x: -148.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER3",
        x: -115.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER4",
        x: -82.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER5",
        x: -49.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER6",
        x: -16.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER7",
        x: 16.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER8",
        x: 49.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER9",
        x: 82.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER10",
        x: 115.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER11",
        x: 148.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LAYER12",
        x: 181.5,
        y: 14.0,
        w: 28.0,
        h: 28.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LEFTTHRUST",
        x: -127.5,
        y: 51.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_RIGHTTHRUST",
        x: -42.5,
        y: 51.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_LEG",
        x: 42.5,
        y: 51.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_CANNON_01",
        x: 127.5,
        y: 51.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_CANNON_02",
        x: -85.0,
        y: 87.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_MISSILE",
        x: 0.0,
        y: 87.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 0,
        id: c"ED_PROP_EVAC",
        x: 85.0,
        y: 87.0,
        w: 75.0,
        h: 30.0,
    },
    ButtonSpec {
        section: 3,
        id: c"ED_PROP_HP_LOCK",
        x: 26.0,
        y: 45.0,
        w: 68.0,
        h: 26.0,
    },
    ButtonSpec {
        section: 4,
        id: c"ED_PROP_GLOGIC_ON",
        x: 15.0,
        y: 13.0,
        w: 50.0,
        h: 26.0,
    },
    ButtonSpec {
        section: 4,
        id: c"ED_PROP_FLOOR_ON",
        x: 2.5,
        y: 172.5,
        w: 25.0,
        h: 25.0,
    },
    ButtonSpec {
        section: 4,
        id: c"ED_PROP_FLOOR_AUX",
        x: 32.5,
        y: 172.5,
        w: 25.0,
        h: 25.0,
    },
    ButtonSpec {
        section: 4,
        id: c"ED_PROP_FLOOR_SUP",
        x: 62.5,
        y: 172.5,
        w: 25.0,
        h: 25.0,
    },
    ButtonSpec {
        section: 4,
        id: c"ED_PROP_FLOOR_EXTRA",
        x: 92.5,
        y: 172.5,
        w: 25.0,
        h: 25.0,
    },
];

const WIDGETS: &[WidgetSpec] = &[
    WidgetSpec {
        section: 2,
        id: c"ED_PROP_RESOURCES",
        x: -68.0,
        y: 402.0,
    },
    WidgetSpec {
        section: 4,
        id: c"ED_PROP_ELOGICS",
        x: -68.0,
        y: 242.0,
    },
];

const EXTRA_LABELS: &[ExtraLabelSpec] = &[
    ExtraLabelSpec {
        section: 2,
        english: "RESOURCES",
        legacy: "EXED_PROP_RESOURCES",
        left_x: -118.0,
        y: 363.0,
        h: 14.0,
        font: "dinpro_14_reg",
        color: 0xff90a4ae,
    },
    ExtraLabelSpec {
        section: 4,
        english: "EDITOR LOGIC LIST",
        legacy: "EXED_PROP_EDITOR_LOGIC_LIST",
        left_x: -118.0,
        y: 203.0,
        h: 14.0,
        font: "dinpro_14_reg",
        color: 0xff90a4ae,
    },
];

/// Restyles/re-lays out the PROPERTIES panel after the native editor builder ran.
pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() {
        log::error!("hf_extended_editor: properties accordion restyle panicked");
    }
}

/// Handles a click on one of our section header hitboxes (`true` means consumed).
pub(crate) fn handle_click(element: usize, button: u32) -> bool {
    if element == 0 || button != 1 {
        return false;
    }
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_mut() else {
        return false;
    };
    let Some(index) = state
        .headers
        .iter()
        .position(|header| header.hitbox == element)
    else {
        return false;
    };
    state.open = if state.open == Some(index) {
        None
    } else {
        Some(index)
    };
    log::info!(
        "hf_extended_editor: properties section {} -> {}",
        index,
        if state.open.is_some() {
            "expanded"
        } else {
            "collapsed"
        }
    );
    apply_layout_state(state);
    true
}

fn restyle() {
    let panel = engine::find(PANEL_NAME);
    if panel == 0 {
        log::warn!("hf_extended_editor: ED_PROP_PANEL missing; skipping properties accordion");
        return;
    }
    log::info!(
        "hf_extended_editor: properties accordion before: {} sprites({})",
        engine::describe(panel),
        engine::sprite_summary(panel),
    );

    // `FindGuiElement` only returns active (state != 0) elements, so cache every native
    // control handle now, while the builder has shown all of them; collapsed ones are hidden
    // later and could not be found by name again.
    let mut fields_handles = Vec::with_capacity(FIELDS.len());
    let mut caption_handles = Vec::with_capacity(FIELDS.len());
    for (index, spec) in FIELDS.iter().enumerate() {
        let gui = engine::find(spec.id.to_bytes_with_nul());
        let mut caption_handle = 0;
        if gui == 0 {
            log::warn!(
                "hf_extended_editor: properties field {} missing",
                spec.id.to_string_lossy()
            );
        } else {
            if let Some((english, legacy)) = spec.caption {
                let caption = locale::localized_caption(english, Some(legacy));
                engine::assign_escadra_bytes(gui + engine::GUI_TEXT, &caption);
            }
            // Native text fields draw GUI_TEXT as a plain caption (no rich-label parsing), so
            // move the caption into a dedicated rich label that supports `{glossary=...}`.
            let caption = engine::read_escadra_bytes(gui + engine::GUI_TEXT).unwrap_or_default();
            if !caption.is_empty() {
                if let Some(caption_gui) = build_field_caption(panel, index, gui, &caption, spec.h)
                {
                    caption_handle = caption_gui;
                    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
                } else {
                    log::warn!(
                        "hf_extended_editor: could not build properties caption for {}",
                        spec.id.to_string_lossy()
                    );
                }
            }
        }
        fields_handles.push(gui);
        caption_handles.push(caption_handle);
    }
    let mut button_handles = Vec::with_capacity(BUTTONS.len());
    for spec in BUTTONS {
        let gui = engine::find(spec.id.to_bytes_with_nul());
        if gui == 0 {
            log::warn!(
                "hf_extended_editor: properties button {} missing",
                spec.id.to_string_lossy()
            );
        }
        button_handles.push(gui);
    }
    let mut widget_handles = Vec::with_capacity(WIDGETS.len());
    for spec in WIDGETS {
        let gui = engine::find(spec.id.to_bytes_with_nul());
        if gui == 0 {
            log::warn!(
                "hf_extended_editor: properties widget {} missing",
                spec.id.to_string_lossy()
            );
        }
        widget_handles.push(gui);
    }

    let mut state = State {
        panel,
        fields: fields_handles,
        captions: caption_handles,
        buttons: button_handles,
        widgets: widget_handles,
        headers: Vec::with_capacity(SECTIONS.len()),
        extra_labels: Vec::with_capacity(EXTRA_LABELS.len()),
        open: Some(1),
        height: 0.0,
    };

    for (index, section) in SECTIONS.iter().enumerate() {
        let hitbox = build_child_element(
            panel,
            &format!("EXED_PROP_HIT_{index}\0"),
            HEADER_HIT_W,
            HEADER_H,
            FONT_18,
            3,
            true,
            true,
        );
        let label = build_child_element(
            panel,
            &format!("EXED_PROP_HDR_{index}\0"),
            CONTENT_W,
            HEADER_H,
            FONT_18,
            4,
            false,
            false,
        );
        let bar = build_child_element(
            panel,
            &format!("EXED_PROP_BAR_{index}\0"),
            ACCENT_W,
            ACCENT_H,
            FONT_14,
            2,
            false,
            false,
        );
        if let Some(bar) = bar {
            // SAFETY: bar is a live child element on the game thread.
            unsafe {
                mem::write::<u8>(bar + engine::BODY_MESH_RENDER, 1);
                mem::write::<u32>(bar + engine::BODY_MESH_COLOR, section.role.accent());
            }
        } else {
            log::warn!("hf_extended_editor: missing properties accent bar {index}");
        }
        state.headers.push(HeaderHandles {
            hitbox: hitbox.unwrap_or(0),
            label: label.unwrap_or(0),
            bar: bar.unwrap_or(0),
        });
    }

    for (index, spec) in EXTRA_LABELS.iter().enumerate() {
        let name = format!("EXED_PROP_EXTRA_{index}\0").into_bytes();
        let caption = locale::localized_caption(spec.english, Some(spec.legacy));
        let mut markup = Vec::new();
        markup.extend_from_slice(
            format!("{{font={}}}{{align=0}}{{color={}}}", spec.font, spec.color).as_bytes(),
        );
        markup.extend_from_slice(&caption);
        let gui = unsafe {
            engine::build_child(
                panel,
                &RootSpec {
                    name: &name,
                    markup: &markup,
                    width: 180.0,
                    height: spec.h,
                    position: (spec.left_x, 0.0),
                    stage: 4,
                    font: FONT_14,
                    scale: 1.0,
                    background: None,
                    sprite_scale: 1.0,
                    focusable: false,
                    clickable: false,
                },
            )
        };
        if let Some(gui) = gui {
            clear_child_background(gui);
            raise_glossary_children(gui);
            state.extra_labels.push(gui);
        } else {
            log::warn!(
                "hf_extended_editor: could not build properties extra label {index} '{}'",
                spec.english
            );
            state.extra_labels.push(0);
        }
    }

    log::info!(
        "hf_extended_editor: properties accordion built {} header(s), {} extra label(s)",
        state.headers.len(),
        state.extra_labels.len()
    );
    {
        let mut guard = STATE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(state);
    }
    apply_layout();
}

/// Builds a rich-label caption for a native `ED_PROP_*` text field (native fields draw `text`
/// with `Text_DrawRotatedLabel`, which cannot parse `{glossary=...}` markup). The caption label
/// copies the field's font, scale, blend and colour so replacing the plain caption is invisible
/// apart from enabling rich-label links.
fn build_field_caption(
    panel: usize,
    index: usize,
    field: usize,
    caption: &[u8],
    height: f32,
) -> Option<usize> {
    let raw_font = engine::read_escadra_bytes(field + engine::GUI_FONT).unwrap_or_default();
    let font_name = String::from_utf8_lossy(&raw_font)
        .trim_end_matches('\0')
        .to_string();
    let font_name = if font_name.is_empty() {
        "dinpro_14_reg".to_string()
    } else {
        font_name
    };
    let mut font_bytes = font_name.as_bytes().to_vec();
    font_bytes.push(0);
    let font_scale = mem::f32_or(field + engine::GUI_FONT_SCALE, 1.0);
    let font_blend = mem::u32_or(field + engine::GUI_FONT_BLEND, 2);
    let font_color = mem::u32_or(field + GUI_FONT_COLOR, 0x00ff_ffff) & 0x00ff_ffff;
    let name = format!("EXED_PROP_CAP_{index}\0");
    let gui = unsafe {
        engine::build_child(
            panel,
            &RootSpec {
                name: name.as_bytes(),
                markup: b"\0",
                width: CAPTION_MAX_WIDTH,
                height,
                position: (0.0, 0.0),
                stage: 0,
                font: &font_bytes,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    }?;
    clear_child_background(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, font_name.as_bytes());
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, font_scale);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, font_blend);
        mem::write::<u32>(gui + GUI_FONT_COLOR, font_color);
        mem::write::<i32>(gui + engine::GUI_ALIGN, 0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
    }
    let markup = field_caption_markup(field, caption);
    // SAFETY: gui is a live child element on the game thread.
    unsafe { engine::layout_markup(gui, &markup) };
    let text_height = engine::text_height(gui);
    let shift_y = ((height - text_height) * 0.5).max(0.0);
    unsafe { mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, shift_y) };
    raise_glossary_children(gui);
    Some(gui)
}

fn field_caption_markup(field: usize, caption: &[u8]) -> Vec<u8> {
    let raw_font = engine::read_escadra_bytes(field + engine::GUI_FONT).unwrap_or_default();
    let font_name = String::from_utf8_lossy(&raw_font)
        .trim_end_matches('\0')
        .to_string();
    let font_name = if font_name.is_empty() {
        "dinpro_14_reg".to_string()
    } else {
        font_name
    };
    let font_color = mem::u32_or(field + GUI_FONT_COLOR, 0x00ff_ffff) & 0x00ff_ffff;
    let mut markup = format!(
        "{{font={font_name}}}{{align=0}}{{color={}}}",
        0xff00_0000 | font_color
    )
    .into_bytes();
    markup.extend_from_slice(caption);
    markup
}

/// Replaces one generated field caption (for fields whose native `GUI_TEXT` was moved into an
/// `EXED_PROP_CAP_*` rich label) and re-lays out the panel so the caption keeps its left gap.
pub(crate) fn set_field_caption(id: &CStr, caption: &[u8]) -> bool {
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(state) = guard.as_mut() else {
        return false;
    };
    let Some(index) = FIELDS.iter().position(|spec| spec.id == id) else {
        return false;
    };
    let field = state.fields.get(index).copied().unwrap_or(0);
    let gui = state.captions.get(index).copied().unwrap_or(0);
    if field == 0 || gui == 0 || !mem::readable(gui, 8) {
        return false;
    }
    let markup = field_caption_markup(field, caption);
    unsafe {
        mem::write::<i32>(gui + engine::GUI_ALIGN, 0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
    }
    clear_glossary_children(gui);
    // SAFETY: gui is a live generated caption label on the game thread.
    unsafe { engine::layout_markup(gui, &markup) };
    let text_height = engine::text_height(gui);
    let shift_y = ((FIELDS[index].h - text_height) * 0.5).max(0.0);
    unsafe { mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, shift_y) };
    raise_glossary_children(gui);
    apply_layout_state(state);
    true
}

fn build_child_element(
    panel: usize,
    name: &str,
    width: f32,
    height: f32,
    font: &[u8],
    stage: i32,
    focusable: bool,
    clickable: bool,
) -> Option<usize> {
    let name = name.as_bytes();
    let gui = unsafe {
        engine::build_child(
            panel,
            &RootSpec {
                name,
                markup: b"\0",
                width,
                height,
                position: (0.0, 0.0),
                stage,
                font,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable,
                clickable,
            },
        )
    };
    if let Some(gui) = gui {
        clear_child_background(gui);
    }
    gui
}

/// Removes the default gray `gui_std` backing from our custom text/hitbox children.
fn clear_child_background(gui: usize) {
    engine::reset_gui_strings(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, b"");
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::gui_load(gui);
}

fn apply_layout() {
    let mut guard = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(state) = guard.as_mut() {
        apply_layout_state(state);
    }
}

fn apply_layout_state(state: &mut State) {
    let panel = state.panel;
    if panel == 0 {
        return;
    }

    let mut y = CONTENT_TOP;
    let mut header_y = [0.0_f32; 5];
    let mut content_start = [0.0_f32; 5];
    for index in 0..SECTIONS.len() {
        header_y[index] = y;
        y += HEADER_STEP;
        if state.open == Some(index) {
            content_start[index] = y;
            y += SECTIONS[index].height + SECTION_GAP;
        }
    }
    let height = y + BOTTOM_MARGIN;

    if (state.height - height).abs() > 0.01 {
        engine::resize_gui(panel, PANEL_W, height);
        state.height = height;
    }
    engine::place(panel, PANEL_LEFT + PANEL_W * 0.5, PANEL_TOP + height * 0.5);

    for index in 0..state.headers.len() {
        let header = state.headers[index];
        let center_y = header_y[index] + HEADER_H * 0.5 - height * 0.5;
        if header.hitbox != 0 {
            engine::set_visible_with_glossary(header.hitbox, true);
            engine::place(header.hitbox, 0.0, center_y);
        }
        if header.bar != 0 {
            engine::set_visible_with_glossary(header.bar, true);
            engine::place(header.bar, ACCENT_X, center_y);
        }
        if header.label != 0 {
            engine::set_visible_with_glossary(header.label, true);
            update_header_label(header.label, index, state.open == Some(index));
            let width = engine::text_width(header.label);
            engine::place(header.label, HEADER_TEXT_LEFT + width * 0.5, center_y);
        }
    }

    for (index, spec) in FIELDS.iter().enumerate() {
        let gui = state.fields.get(index).copied().unwrap_or(0);
        let caption = state.captions.get(index).copied().unwrap_or(0);
        if state.open != Some(spec.section) {
            engine::set_visible_with_glossary(gui, false);
            engine::set_visible_with_glossary(caption, false);
            continue;
        }
        let y = content_start[spec.section] + spec.y - height * 0.5;
        if gui != 0 {
            engine::set_visible_with_glossary(gui, true);
            ensure_size(gui, spec.w, spec.h);
            engine::place(gui, spec.x, y);
        }
        if caption != 0 {
            engine::set_visible_with_glossary(caption, true);
            let width = engine::text_width(caption).max(1.0);
            engine::place(
                caption,
                spec.x - spec.w * 0.5 - CAPTION_GAP - width * 0.5,
                y,
            );
        }
    }
    for (index, spec) in BUTTONS.iter().enumerate() {
        let gui = state.buttons.get(index).copied().unwrap_or(0);
        if gui == 0 {
            continue;
        }
        if state.open == Some(spec.section) {
            engine::set_visible_with_glossary(gui, true);
            ensure_size(gui, spec.w, spec.h);
            engine::place(
                gui,
                spec.x,
                content_start[spec.section] + spec.y - height * 0.5,
            );
        } else {
            engine::set_visible_with_glossary(gui, false);
        }
    }
    for (index, spec) in WIDGETS.iter().enumerate() {
        let gui = state.widgets.get(index).copied().unwrap_or(0);
        if gui == 0 {
            continue;
        }
        if state.open == Some(spec.section) {
            engine::show(gui);
            engine::place(
                gui,
                spec.x,
                content_start[spec.section] + spec.y - height * 0.5,
            );
        } else {
            engine::hide(gui);
        }
    }
    for (index, spec) in EXTRA_LABELS.iter().enumerate() {
        let gui = state.extra_labels.get(index).copied().unwrap_or(0);
        if gui == 0 {
            continue;
        }
        if state.open == Some(spec.section) {
            engine::set_visible_with_glossary(gui, true);
            let width = engine::text_width(gui);
            engine::place(
                gui,
                spec.left_x + width * 0.5,
                content_start[spec.section] + spec.y - height * 0.5,
            );
        } else {
            engine::set_visible_with_glossary(gui, false);
        }
    }

    log::info!(
        "hf_extended_editor: properties layout width={} height={height:.0} open={:?}",
        PANEL_W,
        state.open
    );
}

fn ensure_size(gui: usize, width: f32, height: f32) {
    let current_w = mem::f32_or(gui + engine::BODY_HITBOX_WIDTH, 1.64);
    let current_h = mem::f32_or(gui + engine::BODY_HITBOX_HEIGHT, 1.64);
    if (current_w - width).abs() > 0.5 || (current_h - height).abs() > 0.5 {
        engine::resize_gui(gui, width, height);
    }
}

fn update_header_label(label: usize, index: usize, open: bool) {
    let section = &SECTIONS[index];
    let marker = if open { "[-]" } else { "[+]" };
    let caption =
        locale::localized_caption_keyed(section.title, section.semantic, Some(section.legacy));
    let mut markup = Vec::new();
    markup.extend_from_slice(
        format!(
            "{{font=dinpro_18_med}}{{align=0}}{{color={}}}",
            section.role.text()
        )
        .as_bytes(),
    );
    markup.extend_from_slice(marker.as_bytes());
    markup.push(b' ');
    markup.extend_from_slice(&caption);
    clear_glossary_children(label);
    // SAFETY: label is a live child element on the game thread.
    unsafe { engine::layout_markup(label, &markup) };
    raise_glossary_children(label);
}

fn clear_glossary_children(gui: usize) {
    engine::clear_glossary_children(gui);
}

fn raise_glossary_children(gui: usize) {
    let raised = engine::raise_glossary_children(gui);
    if raised > 0 {
        let (ax, ay) = engine::ancestor_offset(gui);
        log::info!(
            "hf_extended_editor: properties GL_GLOSSARY raised {raised} child(ren) of {gui:#x}, ancestor offset ({ax:.1},{ay:.1})"
        );
    }
}
