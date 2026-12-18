//! Restyle of the extended editor's legacy SAVE/LOAD panel to mimic the regular Shipworks
//! SAVE/LOAD OBJECTS menu.
//!
//! Keeps every native `ED_SAVELOAD_*` element, identifier, link and click/edit handler untouched.
//! The panel and controls are re-laid out to the regular menu's geometry and `gui_mil` styling,
//! and the two group boards ("SAVE SHIP" / "LOAD SHIP") are rebuilt as read-only child elements.

use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_SAVELOAD_PANEL\0";
const NAME_NAME: &[u8] = b"ED_SAVELOAD_NAME\0";
const SAVE_NAME: &[u8] = b"ED_SAVELOAD_SAVE\0";
const LOAD_NAME: &[u8] = b"ED_SAVELOAD_LOAD\0";
const LIST_NAME: &[u8] = b"ED_SAVELOAD_LIST\0";

const BOARD_SAVE_NAME: &[u8] = b"EXED_SAVELOAD_BOARD_SAVE\0";
const BOARD_LOAD_NAME: &[u8] = b"EXED_SAVELOAD_BOARD_LOAD\0";
const CAPS_SAVE_NAME: &[u8] = b"EXED_SAVELOAD_SAVE_CAPS\0";
const CAPS_LOAD_NAME: &[u8] = b"EXED_SAVELOAD_LOAD_CAPS\0";

// Geometry copied from the regular editor's `DrawShipworksScreen` (`0x1400c3f70`) panel, with
// coordinates local to the panel centre (1920x1080 frame).
const PANEL_CENTER: (f32, f32) = (-750.0, -30.0);
const PANEL_WIDTH: f32 = 380.0;
const PANEL_HEIGHT: f32 = 840.0;

const FIELD_POS: (f32, f32) = (0.0, -285.0);
const FIELD_SIZE: (f32, f32) = (300.0, 50.0);

const SAVE_POS: (f32, f32) = (-90.0, -215.0);
const SAVE_SIZE: (f32, f32) = (120.0, 50.0);

const BOARD_SAVE_POS: (f32, f32) = (0.0, -255.0);
const BOARD_SAVE_SIZE: (f32, f32) = (340.0, 190.0);
const CAPS_SAVE_POS: (f32, f32) = (-90.0, -90.0);

const BOARD_LOAD_POS: (f32, f32) = (0.0, 130.0);
const BOARD_LOAD_SIZE: (f32, f32) = (340.0, 540.0);
const CAPS_LOAD_POS: (f32, f32) = (-90.0, -265.0);

const LIST_POS: (f32, f32) = (0.0, 100.0);
const LIST_SIZE: (f32, f32) = (300.0, 420.0);
const LIST_ROWS: i32 = 20;
const ROW_WIDTH: f32 = 280.0;
const ROW_HEIGHT: f32 = 20.0;
const LIST_FONT: &[u8] = b"dinpro_14_reg\0";
const ROW_NAME: &[u8] = b"GL_LIST_BUTTON\0";
/// `List_BuildScrollList` entry (`List` vtable slot `+0x358`); the hook rewrites the legacy
/// 250x500 / 50-row / `flash_large_shadow` arguments to the regular menu's 300x420 / 20-row /
/// `dinpro_14_reg` values before the native builder creates the row buttons and slider.
pub(crate) const LIST_BUILD_SITE: usize = 0x1_4016_a5c0;

const LOAD_POS: (f32, f32) = (-90.0, 355.0);
const LOAD_SIZE: (f32, f32) = (120.0, 50.0);

const CAPS_WIDTH: f32 = 90.0;
const CAPS_HEIGHT: f32 = 20.0;

const FONT_TITLE: &[u8] = b"dinpro_30_black\0";
const FONT_WIDGET: &[u8] = b"dinpro_18_black_shadow\0";
const FONT_LEGACY: &[u8] = b"flash_large_shadow\0";
const CAPS_FONT: &str = "dinpro_18_black_shadow";

const PANEL_HAT: &[u8] = b"gui_mil_click";
const PANEL_BACK: &[u8] = b"gui_mil";
const BUTTON_BACK: &[u8] = b"gui_mil";
const BUTTON_FOCUS: &[u8] = b"gui_mil_focus";
const BUTTON_USE: &[u8] = b"gui_mil";
const FIELD_USE: &[u8] = b"gui_mil_click";
const BOARD_BACK: &[u8] = b"editor_yellow";
const BOARD_FOCUS: &[u8] = b"gui_std_focus";
const BOARD_USE: &[u8] = b"gui_std_click";

/// Panel title colour (`0xff656857`); labels and buttons use the lighter beige `0xffe2d7b3`.
const COLOR_HEADER: u32 = 0xff65_6857;
const COLOR_BEIGE: u32 = 0xffe2_d7b3;
const GUI_FONT_COLOR: usize = 0xa8c;

/// Raw prelude for the `List_BuildScrollList` entry hook: saves the incoming argument registers
/// and XMMs, calls `override_list_build_args(original_rsp, this, guid)`, restores the machine
/// state, and lets the trampoline replay the stolen prologue.
pub(crate) fn list_build_prelude(callback: usize) -> Vec<u8> {
    let mut code = vec![
        0x49, 0x89, 0xE2, // mov r10, rsp (original entry rsp)
        0x49, 0x89, 0xC8, // mov r8, rcx (this)
        0x49, 0x89, 0xD1, // mov r9, rdx (guid)
        0x51, // push rcx
        0x52, // push rdx
        0x50, // push rax
        0x48, 0x81, 0xEC, 0x80, 0x00, 0x00, 0x00, // sub rsp, 0x80 (shadow + XMM saves)
    ];
    // Save XMM0..XMM5 to [rsp+0x20 .. rsp+0x70]; XMM2/XMM3 carry the x/y arguments.
    for index in 0..6u8 {
        code.extend([
            0xF3,
            0x0F,
            0x7F,
            0x44 | (index << 3),
            0x24,
            0x20 + index * 0x10,
        ]);
    }
    code.extend([
        0x4C, 0x89, 0xD1, // mov rcx, r10 (original rsp)
        0x4C, 0x89, 0xC2, // mov rdx, r8 (this)
        0x4D, 0x89, 0xC8, // mov r8, r9 (guid)
        0x48, 0xB8, // mov rax, imm64
    ]);
    code.extend((callback as u64).to_le_bytes());
    code.extend([
        0xFF, 0xD0, // call rax
    ]);
    for index in 0..6u8 {
        code.extend([
            0xF3,
            0x0F,
            0x6F,
            0x44 | (index << 3),
            0x24,
            0x20 + index * 0x10,
        ]);
    }
    code.extend([
        0x48, 0x81, 0xC4, 0x80, 0x00, 0x00, 0x00, // add rsp, 0x80
        0x58, // pop rax
        0x5A, // pop rdx
        0x59, // pop rcx
    ]);
    code
}

/// Entry hook for `List_BuildScrollList`: for the extended editor's `ED_SAVELOAD_LIST`, replace
/// the legacy builder's arguments with the regular menu's list geometry/font so the native row
/// buttons and slider are created correctly.
pub(crate) extern "C" fn override_list_build_args(original_rsp: usize, _this: usize, guid: usize) {
    if !crate::session_active() || original_rsp == 0 || guid == 0 {
        return;
    }
    let is_save_load = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: guid is the native C string argument of List_BuildScrollList on the game thread.
        let Ok(name) = unsafe { CStr::from_ptr(guid as *const i8) }.to_str() else {
            return false;
        };
        name == "ED_SAVELOAD_LIST"
    }))
    .unwrap_or(false);
    if !is_save_load {
        return;
    }
    // SAFETY: original_rsp points at the return address of the List_BuildScrollList call; its
    // stack arguments are live on the game thread and writable.
    unsafe {
        mem::write::<f32>(original_rsp + 0x28, LIST_SIZE.0);
        mem::write::<f32>(original_rsp + 0x30, LIST_SIZE.1);
        mem::write::<i32>(original_rsp + 0x38, LIST_ROWS);
        mem::write::<u8>(original_rsp + 0x40, 0);
        mem::write::<usize>(original_rsp + 0x48, LIST_FONT.as_ptr() as usize);
        mem::write::<f32>(original_rsp + 0x50, 1.0);
    }
    log::info!(
        "hf_extended_editor: save/load list builder override -> {:.0}x{:.0}, {} rows, font dinpro_14_reg",
        LIST_SIZE.0,
        LIST_SIZE.1,
        LIST_ROWS,
    );
}

/// Restyles the legacy save/load panel after the native editor GUI was built.
pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() {
        log::error!("hf_extended_editor: save/load restyle panicked");
    }
}

fn restyle() {
    let panel = engine::find(PANEL_NAME);
    let name = engine::find(NAME_NAME);
    let save = engine::find(SAVE_NAME);
    let load = engine::find(LOAD_NAME);
    let list = engine::find(LIST_NAME);
    if panel == 0 || name == 0 || save == 0 || load == 0 || list == 0 {
        log::warn!(
            "hf_extended_editor: save/load elements missing (panel={panel:#x} name={name:#x} save={save:#x} load={load:#x} list={list:#x}); keeping legacy look"
        );
        return;
    }
    log::info!(
        "hf_extended_editor: save/load before restyle: panel {} sprites({}) field {} save {} load {} list {}",
        engine::describe(panel),
        engine::sprite_summary(panel),
        engine::describe(name),
        engine::describe(save),
        engine::describe(load),
        engine::describe(list),
    );

    restyle_panel(panel);
    restyle_field(name);
    restyle_button(save, SAVE_POS, SAVE_SIZE);
    restyle_button(load, LOAD_POS, LOAD_SIZE);
    engine::resize_gui(list, LIST_SIZE.0, LIST_SIZE.1);
    engine::place(list, LIST_POS.0, LIST_POS.1);
    let mut rows = 0usize;
    let mut row_children = Vec::new();
    for child in engine::children(list) {
        if engine::name_is(child, ROW_NAME) {
            row_children.push(child);
        }
    }
    if row_children.len() == LIST_ROWS as usize {
        for row in row_children {
            engine::resize_gui(row, ROW_WIDTH, ROW_HEIGHT);
            rows += 1;
        }
    } else {
        log::warn!(
            "hf_extended_editor: save/load list has {} row(s), expected {}; row sizing skipped",
            row_children.len(),
            LIST_ROWS
        );
    }
    log::info!("hf_extended_editor: save/load list rows styled={rows}");

    if engine::find(BOARD_SAVE_NAME) == 0 {
        build_board_and_caps(
            panel,
            BOARD_SAVE_NAME,
            BOARD_SAVE_POS,
            BOARD_SAVE_SIZE,
            CAPS_SAVE_NAME,
            CAPS_SAVE_POS,
            "SAVE SHIP",
            "EXED_SAVE_SHIP",
        );
        build_board_and_caps(
            panel,
            BOARD_LOAD_NAME,
            BOARD_LOAD_POS,
            BOARD_LOAD_SIZE,
            CAPS_LOAD_NAME,
            CAPS_LOAD_POS,
            "LOAD SHIP",
            "EXED_LOAD_SHIP",
        );
    }

    log::info!(
        "hf_extended_editor: save/load after restyle: panel {} field {} save {} load {} list {}",
        engine::describe(panel),
        engine::describe(name),
        engine::describe(save),
        engine::describe(load),
        engine::describe(list),
    );
}

fn restyle_panel(panel: usize) {
    engine::reset_gui_strings(panel);
    engine::clear_sprites(panel);
    engine::assign_escadra_bytes(panel + engine::GUI_BACKNAME, PANEL_BACK);
    engine::assign_escadra_bytes(panel + engine::GUI_BACKNAME_FOCUS, PANEL_BACK);
    engine::assign_escadra_bytes(panel + engine::GUI_BACKNAME_USE, PANEL_BACK);
    // Panel's `m_backname_hat` (+0xe70) is the title bar fill; the regular panel uses
    // `gui_mil_click` there and `gui_mil` for its body.
    engine::assign_escadra_bytes(panel + 0xe70, PANEL_HAT);
    engine::assign_escadra_bytes(panel + engine::GUI_FONT, FONT_TITLE);
    unsafe {
        mem::write::<f32>(panel + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(panel + engine::GUI_FONT_BLEND, 2);
        mem::write::<u32>(panel + GUI_FONT_COLOR, COLOR_HEADER);
    }
    engine::resize_gui(panel, PANEL_WIDTH, PANEL_HEIGHT);
    engine::place(panel, PANEL_CENTER.0, PANEL_CENTER.1);
    engine::gui_load(panel);
    crate::captions::convert_if_markup(panel);
}

fn restyle_field(gui: usize) {
    engine::reset_gui_strings(gui);
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, BUTTON_BACK);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, BUTTON_FOCUS);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, FIELD_USE);
    // The legacy field's `text` is the "FILENAME" caption drawn outside the box; the regular
    // menu has no caption and shows only the value string.
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, FONT_WIDGET);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<u32>(gui + GUI_FONT_COLOR, COLOR_BEIGE);
    }
    engine::resize_gui(gui, FIELD_SIZE.0, FIELD_SIZE.1);
    engine::place(gui, FIELD_POS.0, FIELD_POS.1);
    engine::gui_load(gui);
}

fn restyle_button(gui: usize, position: (f32, f32), size: (f32, f32)) {
    engine::reset_gui_strings(gui);
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, BUTTON_BACK);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, BUTTON_FOCUS);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, BUTTON_USE);
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, FONT_WIDGET);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<u32>(gui + GUI_FONT_COLOR, COLOR_BEIGE);
    }
    engine::resize_gui(gui, size.0, size.1);
    engine::place(gui, position.0, position.1);
    engine::gui_load(gui);
    crate::captions::convert_if_markup(gui);
}

#[allow(clippy::too_many_arguments)]
fn build_board_and_caps(
    panel: usize,
    board_name: &[u8],
    board_pos: (f32, f32),
    board_size: (f32, f32),
    caps_name: &[u8],
    caps_pos: (f32, f32),
    caption_english: &str,
    caption_legacy: &str,
) {
    let Some(board) = build_board(panel, board_name, board_pos, board_size) else {
        log::warn!(
            "hf_extended_editor: could not build save/load board '{}'",
            String::from_utf8_lossy(board_name)
        );
        return;
    };
    if let Some(caps) = build_caps(board, caps_name, caps_pos, caption_english, caption_legacy) {
        log::info!(
            "hf_extended_editor: save/load caps '{}' built {caps:#x} {}",
            caption_english,
            engine::label_summary(caps),
        );
    } else {
        log::warn!(
            "hf_extended_editor: could not build save/load caps '{}'",
            caption_english
        );
    }
}

fn build_board(panel: usize, name: &[u8], position: (f32, f32), size: (f32, f32)) -> Option<usize> {
    let board = unsafe {
        engine::build_child(
            panel,
            &RootSpec {
                name,
                markup: b"\0",
                width: size.0,
                height: size.1,
                position,
                stage: 0,
                font: FONT_LEGACY,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    }?;
    engine::reset_gui_strings(board);
    engine::assign_escadra_bytes(board + engine::GUI_BACKNAME, BOARD_BACK);
    engine::assign_escadra_bytes(board + engine::GUI_BACKNAME_FOCUS, BOARD_FOCUS);
    engine::assign_escadra_bytes(board + engine::GUI_BACKNAME_USE, BOARD_USE);
    engine::assign_escadra_bytes(board + engine::GUI_TEXT, b" ");
    engine::gui_load(board);
    Some(board)
}

fn build_caps(
    board: usize,
    name: &[u8],
    position: (f32, f32),
    caption_english: &str,
    caption_legacy: &str,
) -> Option<usize> {
    let caps = unsafe {
        engine::build_child(
            board,
            &RootSpec {
                name,
                markup: b"\0",
                width: CAPS_WIDTH,
                height: CAPS_HEIGHT,
                position,
                stage: 1,
                font: FONT_LEGACY,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: false,
                clickable: false,
            },
        )
    }?;
    engine::reset_gui_strings(caps);
    engine::assign_escadra_bytes(caps + engine::GUI_BACKNAME, b"");
    engine::assign_escadra_bytes(caps + engine::GUI_BACKNAME_FOCUS, b"");
    engine::assign_escadra_bytes(caps + engine::GUI_BACKNAME_USE, b"");
    unsafe {
        mem::write::<u8>(caps + engine::BODY_MESH_RENDER, 1);
        mem::write::<u32>(caps + engine::BODY_MESH_COLOR, COLOR_HEADER);
    }
    let caption = locale::localized_caption(caption_english, Some(caption_legacy));
    let mut markup = format!("{{font={CAPS_FONT}}}{{color={COLOR_BEIGE}}}").into_bytes();
    markup.extend_from_slice(&caption);
    // SAFETY: caps is a live child element on the game thread.
    unsafe { engine::relayout_markup_with_glossary(caps, &markup) };
    let width = (engine::text_width(caps) + 10.0).max(40.0);
    engine::resize_gui(caps, width, CAPS_HEIGHT);
    engine::gui_load(caps);
    Some(caps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_menu_geometry_is_consistent() {
        let board_save_top = BOARD_SAVE_POS.1 - BOARD_SAVE_SIZE.1 * 0.5;
        let board_save_bottom = BOARD_SAVE_POS.1 + BOARD_SAVE_SIZE.1 * 0.5;
        let field_top = FIELD_POS.1 - FIELD_SIZE.1 * 0.5;
        let save_bottom = SAVE_POS.1 + SAVE_SIZE.1 * 0.5;
        assert!(board_save_top < field_top && save_bottom < board_save_bottom);

        let board_load_top = BOARD_LOAD_POS.1 - BOARD_LOAD_SIZE.1 * 0.5;
        let board_load_bottom = BOARD_LOAD_POS.1 + BOARD_LOAD_SIZE.1 * 0.5;
        let list_top = LIST_POS.1 - LIST_SIZE.1 * 0.5;
        let list_bottom = LIST_POS.1 + LIST_SIZE.1 * 0.5;
        let load_bottom = LOAD_POS.1 + LOAD_SIZE.1 * 0.5;
        assert!(board_load_top < list_top && list_bottom < LOAD_POS.1 - LOAD_SIZE.1 * 0.5);
        assert!(load_bottom < board_load_bottom);
        assert!(board_save_bottom < board_load_top);
    }
}
