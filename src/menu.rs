use std::{
    ffi::{c_char, CStr},
    mem::{offset_of, size_of, transmute},
};

use highfleet::v1_163::{body::Body, gui::Gui};

use crate::engine;

pub const NATIVE_NEW: usize = 0x140334094;
pub const IDENTIFIER: usize = offset_of!(Gui, identifier);
pub const TITLE_ACTION: &CStr = c"TITLE_EXTEDITOR";
pub const EXIT_ACTION: &CStr = c"ED_EXTEDITOR_EXIT";

const GUI_ROOT: usize = 0x147fc6f88;
const GUI_CTOR: usize = 0x14012a910;
const RESET_GUI_STRINGS: usize = 0x14015cc30;
const BODY_ADD_SPRITE: usize = 0x14001be50;
const BODY_UPDATE_HUD_MARKERS: usize = 0x14002d7b0;
const STRING_APPEND_ENG_SUFFIX: usize = 0x1401b20f0;
const TITLE_ANIMATION_BASE: &[u8] = b"title_exteditor";
/// Vertical title button: adjacent to the CAMPAIGN panel, between ribbon and quote plate.
/// Screen-space position in 1920x1080: centre (711, 650.5) -> world (-249, 110.5).
const TITLE_X: f32 = -249.0;
const TITLE_Y: f32 = 110.5;
const TITLE_WIDTH: f32 = 48.0;
const TITLE_HEIGHT: f32 = 177.0;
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
    add_title_animation_button();
}

/// Builds the title-menu button the same way `Title_BuildMainMenu` builds the stock buttons:
/// an empty GUI shell plus one `title_*` animation sprite; `Gui_BootTitlePass` tints and hovers it.
unsafe fn add_title_animation_button() {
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

    attach(root, button, 0, 0);
    init(
        button,
        TITLE_ACTION.as_ptr(),
        TITLE_X,
        TITLE_Y,
        TITLE_WIDTH,
        TITLE_HEIGHT,
        c"".as_ptr(),
        c"".as_ptr(),
        c"".as_ptr(),
        c"".as_ptr(),
        c"".as_ptr(),
        1.0,
    );
    let reset: unsafe extern "C" fn(*mut u8) = transmute(RESET_GUI_STRINGS);
    reset(button);

    if let Some(animation) = title_animation_name() {
        let add_sprite: unsafe extern "C" fn(
            *mut u8,
            i32,
            *const c_char,
            f32,
            bool,
            i32,
        ) -> *mut u8 = transmute(BODY_ADD_SPRITE);
        let sprite = add_sprite(button, 0, animation.as_ptr().cast(), -1.0, false, -1);
        if sprite.is_null() {
            log::warn!(
                "hf_extended_editor: title animation '{:?}' could not be added",
                String::from_utf8_lossy(&animation)
            );
        } else {
            sprite.add(0xd4).cast::<i32>().write(0);
            sprite.add(0x118).cast::<f32>().write(0.462_745_1);
            sprite.add(0x11c).cast::<f32>().write(0.286_274_52);
            sprite.add(0x120).cast::<f32>().write(1.0);
            sprite.add(0x124).cast::<f32>().write(0.0);
        }
    } else {
        log::warn!("hf_extended_editor: could not build title animation name");
    }

    button.add(offset_of!(Body, focusable)).write(1);
    button.add(offset_of!(Body, dragable)).write(0);
    button.add(offset_of!(Gui, clickable)).write(1);
    load(button);
    button.add(0x8f8).cast::<f32>().write(0.1);
    button.add(offset_of!(Gui, gui_i1)).cast::<i32>().write(1);
    let markers: unsafe extern "C" fn(*mut u8, u8) = transmute(BODY_UPDATE_HUD_MARKERS);
    markers(button, 0);
}

/// Resolves `title_exteditor` with the engine's language suffix (`_eng` when English).
unsafe fn title_animation_name() -> Option<Vec<u8>> {
    let mut source = [0_u64; 4];
    let mut destination = [0_u64; 4];
    if !engine::write_fresh_escadra_bytes(source.as_mut_ptr() as usize, TITLE_ANIMATION_BASE) {
        return None;
    }
    let append: unsafe extern "C" fn(*mut u8, *mut u8) -> *mut u8 =
        transmute(STRING_APPEND_ENG_SUFFIX);
    let result = append(
        destination.as_mut_ptr() as *mut u8,
        source.as_mut_ptr() as *mut u8,
    );
    let address = if result.is_null() {
        destination.as_ptr() as usize
    } else {
        result as usize
    };
    let mut bytes = engine::read_escadra_bytes(address)?;
    bytes.push(0);
    Some(bytes)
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

    let ([normal, focus, pressed], color) =
        ([c"gui_std", c"gui_std_focus", c"gui_std_click"], 0xffffffff);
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
    button
        .add(offset_of!(Gui, text_color))
        .cast::<u32>()
        .write(color);
    assign_string(button as usize + offset_of!(Gui, text), caption);
    load(button);
}
