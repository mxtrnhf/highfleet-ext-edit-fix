use std::{
    ffi::{c_char, CStr},
    mem::{offset_of, size_of, transmute},
};

use highfleet::v1_163::{body::Body, gui::Gui};

pub const NATIVE_NEW: usize = 0x140334094;
pub const IDENTIFIER: usize = offset_of!(Gui, identifier);
pub const TITLE_ACTION: &CStr = c"TITLE_EXTEDITOR";
pub const EXIT_ACTION: &CStr = c"ED_EXTEDITOR_EXIT";

const GUI_ROOT: usize = 0x147fc6f88;
const GUI_CTOR: usize = 0x14012a910;
const TITLE_WIDTH: f32 = 416.0; // TITLE_SQUARE; both stock button columns
const TITLE_Y: f32 = 355.0; // below the stock title footer
const TITLE_YELLOW: u32 = 0xffa8fc00;
const _: () = assert!(size_of::<Gui>() == 0xe70 && IDENTIFIER == 0xa40);

type GuiInit = unsafe extern "C" fn(
    *mut u8,
    *const c_char,
    f32,
    f32,
    f32,
    f32,
    *const c_char,
    *const c_char,
    *const c_char,
    *const c_char,
    *const c_char,
    f32,
);

/// SAFETY: `destination` is a live initialized game string on the game thread.
pub unsafe fn assign_string(destination: usize, text: &[u8]) {
    let assign: unsafe extern "C" fn(usize, *const u8, usize) = transmute(0x1400056e0usize);
    assign(destination, text.as_ptr(), text.len());
}

pub unsafe fn add_title_button() {
    add_button(TITLE_ACTION, b"EXTENDED EDITOR", TITLE_Y, TITLE_WIDTH);
}

pub unsafe fn add_exit_button() {
    add_button(EXIT_ACTION, b"BACK TO MENU", 470.0, 212.0);
}

/// SAFETY: Only call from native menu construction on the game thread. All
/// pointers are borrowed; the native root owns the attached GUI and tears it
/// down with the title or editor controls' prefixes.
unsafe fn add_button(name: &CStr, caption: &[u8], y: f32, width: f32) {
    let root = (GUI_ROOT as *const *mut u8).read();
    if root.is_null() {
        return;
    }
    let allocate: unsafe extern "C" fn(usize) -> *mut u8 = transmute(NATIVE_NEW);
    let construct: unsafe extern "C" fn(*mut u8, u8) -> *mut u8 = transmute(GUI_CTOR);
    let storage = allocate(size_of::<Gui>());
    if storage.is_null() {
        return;
    }
    let button = construct(storage, 0);
    let root_vtable = root.cast::<*const usize>().read();
    let vtable = button.cast::<*const usize>().read();
    let attach: unsafe extern "C" fn(*mut u8, *mut u8, usize, usize) =
        transmute(root_vtable.add(0x50 / size_of::<usize>()).read());
    let init: GuiInit = transmute(vtable.add(0x2c0 / size_of::<usize>()).read());
    let load: unsafe extern "C" fn(*mut u8) =
        transmute(vtable.add(0x88 / size_of::<usize>()).read());

    let title_style = name == TITLE_ACTION;
    let ([normal, focus, pressed], color) = if title_style {
        (
            [c"hud_flat_green", c"thin_white", c"editor_yellow"],
            TITLE_YELLOW,
        )
    } else {
        ([c"gui_std", c"gui_std_focus", c"gui_std_click"], 0xffffffff)
    };
    attach(root, button, 0, 0);
    init(
        button,
        name.as_ptr(),
        0.0,
        y,
        width,
        42.0,
        c"".as_ptr(),
        normal.as_ptr(),
        focus.as_ptr(),
        pressed.as_ptr(),
        c"dinpro_20_black".as_ptr(),
        1.0,
    );
    button.add(offset_of!(Body, focusable)).write(1);
    button.add(offset_of!(Body, dragable)).write(0);
    button.add(offset_of!(Gui, clickable)).write(1);
    button.add(offset_of!(Gui, gui_i1)).cast::<i32>().write(1);
    button.add(offset_of!(Gui, align)).cast::<i32>().write(2);
    if title_style {
        button
            .add(offset_of!(Gui, font_blend))
            .cast::<i32>()
            .write(0);
    }
    button
        .add(offset_of!(Gui, text_color))
        .cast::<u32>()
        .write(color);
    assign_string(button as usize + offset_of!(Gui, text), caption);
    load(button);
}
