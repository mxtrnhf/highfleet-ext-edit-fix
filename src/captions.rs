//! Rich-label conversion for native Extended Editor captions whose locale value contains markup
//! (`{glossary=...}`, `{font=...}`, ...).
//!
//! Native editor controls draw their caption as plain text through `Gui_Draw`, `Panel_Draw` or
//! `Slider_Draw`, none of which parse rich markup except through the element's `str` rich label.
//! Plain translations stay untouched; only values containing `{` are moved onto the element's own
//! rich label (`Gui_Draw` buttons/labels) or onto a generated child rich label (text-field and
//! slider captions, panel titles).

use std::collections::HashMap;
use std::sync::Mutex;

use crate::engine::{self, RootSpec};
use crate::mem;

const GUI_DRAW: usize = 0x1_4016_6420;
const PANEL_DRAW: usize = 0x1_4016_7310;
const SLIDER_DRAW: usize = 0x1_4016_7cc0;
const GUI_FONT_COLOR: usize = 0xa8c;
const DRAW_SLOT: usize = 0x238;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Field,
    Panel,
    Slider,
}

struct SyncEntry {
    owner: usize,
    caption: usize,
    kind: Kind,
}

static SYNCS: Mutex<Vec<SyncEntry>> = Mutex::new(Vec::new());
static DYNAMIC: Mutex<Option<HashMap<usize, Vec<u8>>>> = Mutex::new(None);

/// Clears per-editor-session generated caption tracking before the editor GUI is rebuilt.
pub(crate) fn clear_sync() {
    SYNCS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    if let Ok(mut dynamic) = DYNAMIC.lock() {
        *dynamic = Some(HashMap::new());
    }
}

/// Updates a native dynamic caption whose localized value contains markup, clearing the plain
/// caption text and re-laying out the rich label only when the markup actually changed. Plain
/// values are written back to `GUI_TEXT` and replace any earlier rich caption.
pub(crate) fn apply_dynamic(gui: usize, text: &[u8]) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let mut guard = DYNAMIC
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let map = guard.get_or_insert_with(HashMap::new);
    if !text.contains(&b'{') {
        let had_rich = map.remove(&gui).is_some();
        engine::assign_escadra_bytes(gui + engine::GUI_TEXT, text);
        if had_rich {
            engine::clear_glossary_children(gui);
            unsafe { engine::layout_markup(gui, b"\0") };
        }
        return;
    }
    let changed = map
        .get(&gui)
        .map(|previous| previous.as_slice() != text)
        .unwrap_or(true)
        || mem::u64_or(gui + engine::GUI_RICH_LABEL_LENGTH, 0) == 0;
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    if changed {
        let markup = markup_for(gui, text, 2);
        let (_, height) = engine::size(gui);
        unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
        let text_height = engine::text_height(gui);
        unsafe {
            mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
            mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, (height - text_height) * 0.5);
        }
        map.insert(gui, text.to_vec());
    }
}

fn font_of(owner: usize) -> Vec<u8> {
    let raw = engine::read_escadra_bytes(owner + engine::GUI_FONT).unwrap_or_default();
    let name = String::from_utf8_lossy(&raw)
        .trim_end_matches('\0')
        .to_string();
    let name = if name.is_empty() {
        "dinpro_14_reg".to_string()
    } else {
        name
    };
    let mut bytes = name.into_bytes();
    bytes.push(0);
    bytes
}

fn markup_for(owner: usize, text: &[u8], align: i32) -> Vec<u8> {
    let font = font_of(owner);
    let font = String::from_utf8_lossy(&font[..font.len().saturating_sub(1)]).into_owned();
    let color = 0xff00_0000 | (mem::u32_or(owner + GUI_FONT_COLOR, 0x00ff_ffff) & 0x00ff_ffff);
    let mut markup = format!("{{font={font}}}{{align={align}}}{{color={color}}}").into_bytes();
    markup.extend_from_slice(text);
    markup
}

fn copy_style(owner: usize, target: usize) {
    let font = font_of(owner);
    let font_body = &font[..font.len().saturating_sub(1)];
    engine::assign_escadra_bytes(target + engine::GUI_FONT, font_body);
    unsafe {
        mem::write::<f32>(
            target + engine::GUI_FONT_SCALE,
            mem::f32_or(owner + engine::GUI_FONT_SCALE, 1.0),
        );
        mem::write::<u32>(
            target + engine::GUI_FONT_BLEND,
            mem::u32_or(owner + engine::GUI_FONT_BLEND, 2),
        );
        mem::write::<u32>(
            target + GUI_FONT_COLOR,
            mem::u32_or(owner + GUI_FONT_COLOR, 0x00ff_ffff),
        );
    }
}

fn unique_name(prefix: &str, owner: usize) -> Vec<u8> {
    let id = engine::name_of(owner);
    let cleaned: String = id
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .take(24)
        .collect();
    format!("{prefix}_{cleaned}\0").into_bytes()
}

fn kind_for_slider(width: f32, height: f32) -> Kind {
    if width < height {
        Kind::Slider
    } else {
        Kind::Field
    }
}

/// Converts one native caption containing rich markup. Returns `true` when converted.
pub(crate) fn convert_if_markup(gui: usize) -> bool {
    if gui == 0 || !mem::readable(gui, 8) {
        return false;
    }
    let text = engine::read_escadra_bytes(gui + engine::GUI_TEXT).unwrap_or_default();
    if !text.contains(&b'{') {
        return false;
    }
    let vtable = mem::pointer(gui);
    let draw = if vtable == 0 {
        0
    } else {
        mem::pointer(vtable + DRAW_SLOT)
    };
    let converted = if draw == GUI_DRAW {
        let textable = mem::u8_or(gui + engine::GUI_TEXTABLE, 0);
        if textable == 0 {
            convert_in_place(gui, &text)
        } else if engine::name_of(gui).starts_with("ED_PROP_") {
            false
        } else {
            convert_field_caption(gui, &text)
        }
    } else if draw == PANEL_DRAW {
        convert_panel_caption(gui, &text)
    } else if draw == SLIDER_DRAW {
        convert_slider_caption(gui, &text)
    } else {
        log::warn!(
            "hf_extended_editor: rich caption '{}' uses unsupported draw virtual {draw:#x}",
            engine::name_of(gui)
        );
        false
    };
    converted
}

/// Converts every native `ED_*` element whose localized caption contains markup.
pub(crate) fn convert_all() {
    let Some(elements) = engine::all_elements() else {
        log::warn!("hf_extended_editor: rich caption pass could not walk GUI elements");
        return;
    };
    let mut converted = 0;
    for gui in elements {
        let id = engine::name_of(gui);
        if !id.starts_with("ED_") {
            continue;
        }
        if id == "ED_MAIN_PANEL"
            || id == "ED_CREATE"
            || id == "ED_OBJECT"
            || id == "ED_SAVELOAD"
            || id.starts_with("ED_SAVELOAD_")
        {
            continue;
        }
        if convert_if_markup(gui) {
            converted += 1;
        }
    }
    if converted > 0 {
        log::info!("hf_extended_editor: converted {converted} native rich caption(s)");
    }
}

fn convert_in_place(gui: usize, text: &[u8]) -> bool {
    let (_, height) = engine::size(gui);
    let markup = markup_for(gui, text, 2);
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
    let text_height = engine::text_height(gui);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, (height - text_height) * 0.5);
    }
    true
}

fn convert_field_caption(owner: usize, text: &[u8]) -> bool {
    let parent = mem::pointer(owner + engine::BODY_MASTER_TARGET);
    if parent == 0 || !mem::readable(parent, 8) {
        return false;
    }
    let name = unique_name("EXED_FCAP", owner);
    let font = font_of(owner);
    let markup = markup_for(owner, text, 0);
    let (_, owner_h) = engine::size(owner);
    let Some(caption) = (unsafe {
        engine::build_child(
            parent,
            &RootSpec {
                name: &name,
                markup: &markup,
                width: 400.0,
                height: owner_h.max(16.0),
                position: (0.0, 0.0),
                stage: 1,
                font: &font,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    }) else {
        return false;
    };
    copy_style(owner, caption);
    unsafe {
        mem::write::<f32>(caption + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(caption + engine::GUI_TEXT_SHIFT_Y, 0.0);
        engine::relayout_markup_with_glossary(caption, &markup);
    }
    engine::assign_escadra_bytes(owner + engine::GUI_TEXT, b"");
    SYNCS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(SyncEntry {
            owner,
            caption,
            kind: Kind::Field,
        });
    tick_entry(owner, caption, Kind::Field);
    true
}

fn convert_slider_caption(owner: usize, text: &[u8]) -> bool {
    let parent = mem::pointer(owner + engine::BODY_MASTER_TARGET);
    if parent == 0 || !mem::readable(parent, 8) {
        return false;
    }
    let name = unique_name("EXED_SCAP", owner);
    let font = font_of(owner);
    let markup = markup_for(owner, text, 0);
    let (owner_w, owner_h) = engine::size(owner);
    let Some(caption) = (unsafe {
        engine::build_child(
            parent,
            &RootSpec {
                name: &name,
                markup: &markup,
                width: 200.0,
                height: owner_h.max(12.0),
                position: (0.0, 0.0),
                stage: 1,
                font: &font,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    }) else {
        return false;
    };
    copy_style(owner, caption);
    unsafe {
        mem::write::<f32>(caption + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(caption + engine::GUI_TEXT_SHIFT_Y, 0.0);
        engine::relayout_markup_with_glossary(caption, &markup);
    }
    engine::assign_escadra_bytes(owner + engine::GUI_TEXT, b"");
    let kind = kind_for_slider(owner_w, owner_h);
    SYNCS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(SyncEntry {
            owner,
            caption,
            kind,
        });
    tick_entry(owner, caption, kind);
    true
}

fn convert_panel_caption(panel: usize, text: &[u8]) -> bool {
    let name = unique_name("EXED_PCAP", panel);
    let font = font_of(panel);
    let markup = markup_for(panel, text, 0);
    let Some(caption) = (unsafe {
        engine::build_child(
            panel,
            &RootSpec {
                name: &name,
                markup: &markup,
                width: 460.0,
                height: 26.0,
                position: (0.0, 0.0),
                stage: 1,
                font: &font,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    }) else {
        return false;
    };
    copy_style(panel, caption);
    unsafe {
        mem::write::<f32>(caption + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(caption + engine::GUI_TEXT_SHIFT_Y, 0.0);
        engine::relayout_markup_with_glossary(caption, &markup);
    }
    engine::assign_escadra_bytes(panel + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(panel + engine::GUI_NOTE, b"");
    SYNCS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(SyncEntry {
            owner: panel,
            caption,
            kind: Kind::Panel,
        });
    tick_entry(panel, caption, Kind::Panel);
    true
}

fn tick_entry(owner: usize, caption: usize, kind: Kind) -> bool {
    if !mem::readable(owner, 0x220) || !mem::readable(caption, 0x220) {
        return false;
    }
    let visible = mem::i32_or(owner + engine::NODE_STATE, 0) >= 2;
    engine::set_visible_with_glossary(caption, visible);
    if !visible {
        return true;
    }
    let caption_w = engine::text_width(caption);
    let caption_h = engine::text_height(caption);
    match kind {
        Kind::Panel => {
            let (owner_w, owner_h) = engine::size(owner);
            let x = -owner_w * 0.5 + 30.0 + caption_w * 0.5;
            let y = -owner_h * 0.5 + 25.0 + caption_h * 0.5;
            engine::place(caption, x, y);
        }
        Kind::Field | Kind::Slider => {
            let (owner_x, owner_y) = engine::position(owner);
            let (owner_w, owner_h) = engine::size(owner);
            if kind == Kind::Slider && owner_w < owner_h {
                let y = owner_y - owner_h * 0.5 - 10.0 - caption_h * 0.5;
                engine::place(caption, owner_x, y);
            } else {
                let x = owner_x - owner_w * 0.5 - 7.0 - caption_w * 0.5;
                engine::place(caption, x, owner_y);
            }
        }
    }
    true
}

/// Per-frame sync of generated caption labels with their owner's state, position and size.
pub(crate) fn tick() {
    let mut syncs = SYNCS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    syncs.retain(|entry| tick_entry(entry.owner, entry.caption, entry.kind));
}
