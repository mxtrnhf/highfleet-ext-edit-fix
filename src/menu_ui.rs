//! Restyle of the extended editor's legacy MAIN TOOLS panel and its three buttons.
//!
//! The native builder creates a `Panel` plus `ED_CREATE` / `ED_OBJECT` / `ED_SAVELOAD` children
//! with the old `gui_std` distortion button look. This module keeps those exact live elements (and
//! their identifiers and links, so native click/drag handling keeps working), removes the custom
//! paper/question-mark textures from the editor UI, keeps the native default gray buttons in a
//! vertical 4:1-width stack below a separate glossary-capable title, and shrinks the panel hitbox
//! to a translucent 230x120 drag box so accidental grabs are less likely. Dragging moves the title along with the panel.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::engine::{self, RootSpec};
use crate::locale;
use crate::mem;

const PANEL_NAME: &[u8] = b"ED_MAIN_PANEL\0";
const TITLE_NAME: &[u8] = b"EXED_MAIN_TOOLS_TITLE\0";
const CREATE_NAME: &[u8] = b"ED_CREATE\0";
const OBJECT_NAME: &[u8] = b"ED_OBJECT\0";
const SAVELOAD_NAME: &[u8] = b"ED_SAVELOAD\0";
const NEW_SHIP_NAME: &[u8] = b"EXED_NEW_SHIP\0";
const CLEAR_SHIPS_NAME: &[u8] = b"EXED_CLEAR_SHIPS\0";
const NEW_PART_NAME: &[u8] = b"EXED_NEW_PART\0";
const SIMULATE_BATTLE_NAME: &[u8] = b"EXED_SIMULATE_BATTLE\0";

/// Sensible menu grab-box size instead of the legacy 500x90 strip (sized for four button rows).
const PANEL_SIZE: (f32, f32) = (230.0, 180.0);
/// Subtle translucent white fill showing the drag hitbox (ARGB, alpha ~19%).
const DRAG_BOX_COLOR: u32 = 0x30ff_ffff;
/// Screen-centre position of the menu panel (top-left area, 20 px from the left edge).
const PANEL_CENTER: (f32, f32) = (-825.0, -476.0);

/// Title is a separate rich-label element so it can sit above the button stack without the
/// legacy Panel's fixed `top + 30` caption offset. It follows the panel's dragged position.
const TITLE_SIZE: (f32, f32) = (210.0, 20.0);
const TITLE_OFFSET: (f32, f32) = (0.0, -46.0);
const TITLE_SCALE: f32 = 0.8;
const STAGE_TITLE: i32 = 0x40;

/// Main-tools buttons are stacked vertically below the title.
/// Each button is 104x26 = width 4 * height (1:4 height:width).
const BUTTON_WIDTH: f32 = 104.0;
const BUTTON_HEIGHT: f32 = 26.0;
const BUTTON_CENTER_X: f32 = -60.0;
const EXTRA_BUTTON_CENTER_X: f32 = 60.0;
const BUTTON_CENTERS_Y: [f32; 4] = [-19.0, 11.0, 41.0, 71.0];
/// Bottom SIMULATE BATTLE row spans both columns from the left edge of the left column to the
/// right edge of the right column (2*104 + 16px column gap = 224px, centred at 0).
const FULL_BUTTON_WIDTH: f32 = 224.0;
const FULL_BUTTON_CENTER_X: f32 = 0.0;

/// Style prefixes followed by the localized caption (which may carry its own markup/glossary).
const TITLE_STYLE: &[u8] = b"{font=dinpro_18_med}{align=2}{color=4294967295}";
const BUTTON_STYLE: &[u8] = b"{font=dinpro_14_reg}{align=2}{max=100}{color=4294967295}";
const FULL_BUTTON_STYLE: &[u8] = b"{font=dinpro_14_reg}{align=2}{max=220}{color=4294967295}";
const TITLE_FONT: &[u8] = b"dinpro_18_med\0";
const BUTTON_FONT: &[u8] = b"dinpro_14_reg\0";

static PANEL: AtomicUsize = AtomicUsize::new(0);
static TITLE: AtomicUsize = AtomicUsize::new(0);
static LAST_TITLE_X: AtomicUsize = AtomicUsize::new(0);
static LAST_TITLE_Y: AtomicUsize = AtomicUsize::new(0);
static PANIC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

/// Restyles the legacy main-tools elements after the editor GUI was built.
pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(restyle)).is_err() && !PANIC.swap(true, Ordering::Relaxed) {
        log::error!("hf_extended_editor: main tools restyle panicked");
    }
}

/// Keeps the separate title element attached to the live (possibly dragged) panel position.
pub(crate) fn tick() {
    let panel = PANEL.load(Ordering::Relaxed);
    let title = TITLE.load(Ordering::Relaxed);
    if panel == 0 || title == 0 {
        return;
    }
    if engine::find(TITLE_NAME) != title || engine::find(PANEL_NAME) != panel {
        return;
    }
    let (px, py) = engine::position(panel);
    if !px.is_finite() || !py.is_finite() {
        return;
    }
    let x = px + TITLE_OFFSET.0;
    let y = py + TITLE_OFFSET.1;
    let x_bits = x.to_bits() as usize;
    let y_bits = y.to_bits() as usize;
    if LAST_TITLE_X.load(Ordering::Relaxed) == x_bits
        && LAST_TITLE_Y.load(Ordering::Relaxed) == y_bits
    {
        return;
    }
    engine::place(title, x, y);
    LAST_TITLE_X.store(x_bits, Ordering::Relaxed);
    LAST_TITLE_Y.store(y_bits, Ordering::Relaxed);
}

fn restyle() {
    let panel = engine::find(PANEL_NAME);
    let create = engine::find(CREATE_NAME);
    let object = engine::find(OBJECT_NAME);
    let saveload = engine::find(SAVELOAD_NAME);
    if panel == 0 || create == 0 || object == 0 || saveload == 0 {
        log::warn!(
            "hf_extended_editor: main tools elements missing (panel={panel:#x} create={create:#x} object={object:#x} saveload={saveload:#x}); keeping legacy look"
        );
        return;
    }

    let title_caption = locale::localized_caption("MAIN TOOLS", Some("EXED_MAIN_PANEL"));
    let create_caption = locale::localized_caption("CREATE", Some("EXED_CREATE"));
    let object_caption = locale::localized_caption("EDIT", Some("EXED_OBJECT"));
    let saveload_caption = locale::localized_caption("SAVE/LOAD", Some("EXED_SAVELOAD"));

    restyle_panel(panel, &title_caption);
    restyle_button(
        create,
        "CREATE",
        BUTTON_CENTERS_Y[0],
        BUTTON_FONT,
        BUTTON_STYLE,
        &create_caption,
    );
    restyle_button(
        object,
        "EDIT",
        BUTTON_CENTERS_Y[1],
        BUTTON_FONT,
        BUTTON_STYLE,
        &object_caption,
    );
    restyle_button(
        saveload,
        "SAVE/LOAD",
        BUTTON_CENTERS_Y[2],
        BUTTON_FONT,
        BUTTON_STYLE,
        &saveload_caption,
    );

    let new_ship_caption = locale::localized_caption("NEW SHIP", Some("EXED_NEW_SHIP"));
    let clear_ships_caption = locale::localized_caption("CLEAR SHIPS", Some("EXED_CLEAR_SHIPS"));
    let new_part_caption = locale::localized_caption("NEW PART", Some("EXED_NEW_PART"));
    let simulate_battle_caption =
        locale::localized_caption("SIMULATE BATTLE", Some("EXED_SIMULATE_BATTLE"));
    build_extra_button(
        panel,
        NEW_SHIP_NAME,
        EXTRA_BUTTON_CENTER_X,
        BUTTON_WIDTH,
        BUTTON_STYLE,
        BUTTON_CENTERS_Y[0],
        "NEW SHIP",
        &new_ship_caption,
    );
    build_extra_button(
        panel,
        CLEAR_SHIPS_NAME,
        EXTRA_BUTTON_CENTER_X,
        BUTTON_WIDTH,
        BUTTON_STYLE,
        BUTTON_CENTERS_Y[1],
        "CLEAR SHIPS",
        &clear_ships_caption,
    );
    build_extra_button(
        panel,
        NEW_PART_NAME,
        EXTRA_BUTTON_CENTER_X,
        BUTTON_WIDTH,
        BUTTON_STYLE,
        BUTTON_CENTERS_Y[2],
        "NEW PART",
        &new_part_caption,
    );
    build_extra_button(
        panel,
        SIMULATE_BATTLE_NAME,
        FULL_BUTTON_CENTER_X,
        FULL_BUTTON_WIDTH,
        FULL_BUTTON_STYLE,
        BUTTON_CENTERS_Y[3],
        "SIMULATE BATTLE",
        &simulate_battle_caption,
    );
}

/// Builds one of the new main-tools buttons as a native focusable/clickable child with a stable
/// identifier and a localized rich-label caption.
#[allow(clippy::too_many_arguments)]
fn build_extra_button(
    panel: usize,
    name: &[u8],
    center_x: f32,
    width: f32,
    style: &[u8],
    center_y: f32,
    label: &str,
    caption: &[u8],
) {
    if engine::find(name) != 0 {
        return;
    }
    let gui = unsafe {
        engine::build_child(
            panel,
            &RootSpec {
                name,
                markup: b"\0",
                width,
                height: BUTTON_HEIGHT,
                position: (center_x, center_y),
                stage: 0,
                font: BUTTON_FONT,
                scale: 1.0,
                background: None,
                sprite_scale: 1.0,
                focusable: true,
                clickable: true,
            },
        )
    };
    let Some(gui) = gui else {
        log::warn!("hf_extended_editor: could not build main tools button {label}");
        return;
    };
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME, b"gui_std");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS, b"gui_std_focus");
    engine::assign_escadra_bytes(gui + engine::GUI_BACKNAME_USE, b"gui_std_click");
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, BUTTON_FONT);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 5.0);
    }
    engine::gui_load(gui);
    let mut markup = Vec::with_capacity(style.len() + caption.len());
    markup.extend_from_slice(style);
    markup.extend_from_slice(caption);
    // SAFETY: gui is a live editor element on the game thread.
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };
    log::info!(
        "hf_extended_editor: main tools placeholder button {label} built {gui:#x}: {} {}",
        engine::describe(gui),
        engine::label_summary(gui),
    );
}

/// Shrinks and repositions the transparent legacy Panel, making it a tight drag box with no
/// caption of its own; the title is built as a separate rich-label element above the buttons.
fn restyle_panel(gui: usize, caption: &[u8]) {
    let text = engine::read_escadra_bytes(gui + engine::GUI_TEXT).unwrap_or_default();
    let back = engine::read_escadra_bytes(gui + engine::GUI_BACKNAME).unwrap_or_default();
    log::info!(
        "hf_extended_editor: main tools before restyle panel: {} sprites({}) text='{}' back='{}'",
        engine::describe(gui),
        engine::sprite_summary(gui),
        printable(&text),
        printable(&back),
    );

    // Drop the old distortion/hat/background art but keep identifier and native drag links.
    engine::reset_gui_strings(gui);
    // Panel's own top-hat name lives after the Gui prefix (+0xe70 in the 0xe98-byte Panel).
    engine::assign_escadra_bytes(gui + 0xe70, b"");
    engine::clear_sprites(gui);
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    clear_glossary_children(gui);

    engine::resize_gui(gui, PANEL_SIZE.0, PANEL_SIZE.1);
    engine::place(gui, PANEL_CENTER.0, PANEL_CENTER.1);
    // Draw the translucent light mesh rectangle behind the whole MAIN TOOLS section.
    unsafe {
        mem::write::<u8>(gui + engine::BODY_MESH_RENDER, 1);
        mem::write::<u32>(gui + engine::BODY_MESH_COLOR, DRAG_BOX_COLOR);
    }
    PANEL.store(gui, Ordering::Relaxed);
    engine::gui_load(gui);

    let title_position = (
        PANEL_CENTER.0 + TITLE_OFFSET.0,
        PANEL_CENTER.1 + TITLE_OFFSET.1,
    );
    let title = unsafe {
        engine::build_root(&RootSpec {
            name: TITLE_NAME,
            markup: b"\0",
            width: TITLE_SIZE.0,
            height: TITLE_SIZE.1,
            position: title_position,
            stage: STAGE_TITLE,
            font: TITLE_FONT,
            scale: 1.0,
            background: None,
            sprite_scale: 1.0,
            focusable: false,
            clickable: false,
        })
    };
    if let Some(title) = title {
        TITLE.store(title, Ordering::Relaxed);
        LAST_TITLE_X.store(title_position.0.to_bits() as usize, Ordering::Relaxed);
        LAST_TITLE_Y.store(title_position.1.to_bits() as usize, Ordering::Relaxed);
        // `GUI_DefaultConstructor` assigns default `gui_std*` backgrounds; clear them so the
        // title renders as text only (the glossary markup stays live as a hoverable link).
        engine::reset_gui_strings(title);
        engine::assign_escadra_bytes(title + engine::GUI_BACKNAME, b"");
        engine::assign_escadra_bytes(title + engine::GUI_BACKNAME_FOCUS, b"");
        engine::assign_escadra_bytes(title + engine::GUI_BACKNAME_USE, b"");
        engine::clear_sprites(title);
        engine::assign_escadra_bytes(title + engine::GUI_TEXT, b"");
        engine::assign_escadra_bytes(title + engine::GUI_NOTE, b"");
        engine::gui_load(title);
        let mut markup = Vec::with_capacity(TITLE_STYLE.len() + caption.len());
        markup.extend_from_slice(TITLE_STYLE);
        markup.extend_from_slice(caption);
        // Scale the MAIN TOOLS caption to 0.8x (layout and draw both use GUI_FONT_SCALE, while
        // Text_DrawRichLabel multiplies it by BODY_SCALE_X/Y which stays 1.0).
        unsafe { mem::write::<f32>(title + engine::GUI_FONT_SCALE, TITLE_SCALE) };
        clear_glossary_children(title);
        // SAFETY: title is a live root element on the game thread.
        unsafe { engine::layout_markup(title, &markup) };
        raise_glossary_children(title);
        log::info!(
            "hf_extended_editor: main tools title {title:#x} at ({:.1},{:.1}) {}",
            title_position.0,
            title_position.1,
            engine::label_summary(title),
        );
    } else {
        log::error!("hf_extended_editor: could not build main tools title element");
    }

    log::info!(
        "hf_extended_editor: main tools after restyle panel (no background texture, tight drag box {}x{}): {} sprites({})",
        PANEL_SIZE.0,
        PANEL_SIZE.1,
        engine::describe(gui),
        engine::sprite_summary(gui),
    );
}

/// Keeps the native default gray `gui_std` button style, resizes the hitbox to 104x26 and swaps
/// the caption to a localizable rich label.
#[allow(clippy::too_many_arguments)]
fn restyle_button(
    gui: usize,
    label: &str,
    center_y: f32,
    font: &[u8],
    style: &[u8],
    caption: &[u8],
) {
    let text = engine::read_escadra_bytes(gui + engine::GUI_TEXT).unwrap_or_default();
    let back = engine::read_escadra_bytes(gui + engine::GUI_BACKNAME).unwrap_or_default();
    let focus = engine::read_escadra_bytes(gui + engine::GUI_BACKNAME_FOCUS).unwrap_or_default();
    let used = engine::read_escadra_bytes(gui + engine::GUI_BACKNAME_USE).unwrap_or_default();
    log::info!(
        "hf_extended_editor: main tools before restyle {label}: {} sprites({}) text='{}' back='{}' focus='{}' use='{}'",
        engine::describe(gui),
        engine::sprite_summary(gui),
        printable(&text),
        printable(&back),
        printable(&focus),
        printable(&used),
    );

    // Keep the native state Distortion names (gui_std/gui_std_focus/gui_std_click) and their
    // resolved media handle: these are the engine's default gray buttons. Only drop stray sprites.
    engine::clear_sprites(gui);
    engine::resize_gui(gui, BUTTON_WIDTH, BUTTON_HEIGHT);
    engine::place(gui, BUTTON_CENTER_X, center_y);
    engine::assign_escadra_bytes(gui + engine::GUI_TEXT, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_NOTE, b"");
    engine::assign_escadra_bytes(gui + engine::GUI_FONT, font);
    unsafe {
        mem::write::<f32>(gui + engine::GUI_FONT_SCALE, 1.0);
        mem::write::<u32>(gui + engine::GUI_FONT_BLEND, 2);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + engine::GUI_TEXT_SHIFT_Y, 5.0);
    }

    clear_glossary_children(gui);
    engine::gui_load(gui);

    let mut markup = Vec::with_capacity(style.len() + caption.len());
    markup.extend_from_slice(style);
    markup.extend_from_slice(caption);
    // SAFETY: gui is a live legacy editor element on the game thread.
    unsafe { engine::relayout_markup_with_glossary(gui, &markup) };

    log::info!(
        "hf_extended_editor: main tools after restyle {label} (default gray button {BUTTON_WIDTH:.0}x{BUTTON_HEIGHT:.0}): {} sprites({}) {}",
        engine::describe(gui),
        engine::sprite_summary(gui),
        engine::label_summary(gui),
    );
}

fn clear_glossary_children(gui: usize) {
    engine::clear_glossary_children(gui);
}

/// `Gui_LayoutText` creates `GL_GLOSSARY` children relative to their parent's stage, so raise each
/// live glossary child to the effective stage just above its parent.
fn raise_glossary_children(gui: usize) {
    let raised = engine::raise_glossary_children(gui);
    if raised > 0 {
        log::info!(
            "hf_extended_editor: main tools raised {raised} GL_GLOSSARY child(ren) of {gui:#x}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_escapes_non_printable_bytes() {
        assert_eq!(printable(b"AB"), "AB");
        assert_eq!(printable(&[0, 0xff]), "\\x00\\xff");
    }

    #[test]
    fn battle_button_spans_both_main_tools_columns() {
        let left_edge = BUTTON_CENTER_X - BUTTON_WIDTH * 0.5;
        let right_edge = EXTRA_BUTTON_CENTER_X + BUTTON_WIDTH * 0.5;
        assert!((FULL_BUTTON_WIDTH - (right_edge - left_edge)).abs() < 0.01);
        assert!((FULL_BUTTON_CENTER_X - (left_edge + right_edge) * 0.5).abs() < 0.01);
        assert!(FULL_BUTTON_WIDTH <= PANEL_SIZE.0 - 6.0);
    }
}
