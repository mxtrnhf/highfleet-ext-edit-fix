mod seria;

use std::{
    mem::{offset_of, size_of, transmute},
    str,
    sync::Mutex,
};

use highfleet::{
    general::{EscadraString, IObject, Link, Node},
    v1_163::{body::Body, gui::Gui, part_stats::PartStats},
};
use patchy::{KeepReturn, PatchSession, StackAlignment, Trampoline};

use crate::{aligned_call, menu, native_string_is, prop_ui, session_active, RETURNING};

const SELECTION_BEGIN: usize = 0x1403ef3d0;
const SELECTION_END: usize = 0x1403ef3d8;
const ACTIVE_CONTROL: usize = 0x143a13e08;
const GET_STATS: usize = 0x140281e00;
const STATS_OID: usize = 0x48; // native m_oid registration at 0x1402821ff
const PRICE_FIELD: &std::ffi::CStr = c"ED_PROP_PRICE";
const VALUE_STRING: usize = offset_of!(Gui, value_str);
const EDITED_FLAG: usize = 0xc98; // native price refresh skips the active edit
const PRICE: usize = offset_of!(PartStats, price);
const _: () = assert!(
    offset_of!(IObject, code) == 0x28
        && offset_of!(Node, id) == 0x78
        && offset_of!(Body, part_index) == 0x188
        && size_of::<Link>() == 0x18
        && offset_of!(Link, target) == 8
        && size_of::<EscadraString>() == 0x20
        && VALUE_STRING == 0xa60
        && PRICE == 0x88
);

#[derive(PartialEq, Eq)]
struct Target {
    body_id: i64,
    part_index: i32,
    oid: Vec<u8>,
}

struct Edit {
    control: usize,
    target: Target,
    original_price: i32,
}

static EDIT: Mutex<Option<Edit>> = Mutex::new(None);

pub fn clear_edit() {
    if let Ok(mut edit) = EDIT.lock() {
        *edit = None;
    }
}

/// SAFETY: `body` is borrowed from the native inspector selection on the game
/// thread. Check its native class code before reading the Body prefix.
unsafe fn body_stats(body: usize) -> Option<(*mut u8, i32)> {
    if body == 0 || ((body + offset_of!(IObject, code)) as *const u32).read() & 0x4000f != 0x0f {
        return None;
    }
    let index = ((body + offset_of!(Body, part_index)) as *const i32).read();
    let get_stats: unsafe extern "C" fn(i32) -> *mut u8 = transmute(GET_STATS);
    let stats = get_stats(index);
    (!stats.is_null()).then_some((stats, index))
}

/// SAFETY: Read the native selection on its game thread. A list of exactly
/// one Link supplies a live target; no native pointer is saved past the call.
unsafe fn selected_target() -> Option<(Target, *mut i32)> {
    let begin = (SELECTION_BEGIN as *const usize).read();
    let end = (SELECTION_END as *const usize).read();
    if begin == 0 || end.checked_sub(begin)? != size_of::<Link>() {
        return None;
    }
    let body = ((begin + offset_of!(Link, target)) as *const usize).read();
    let (stats, part_index) = body_stats(body)?;
    let mut oid = [0; 64];
    let oid = copied_string(stats as usize + STATS_OID, &mut oid)?;
    if oid.is_empty() || !oid.iter().all(|byte| (b' '..=b'~').contains(byte)) {
        return None;
    }
    let target = Target {
        body_id: ((body + offset_of!(Node, id)) as *const i64).read(),
        part_index,
        oid: oid.to_vec(),
    };
    Some((target, stats.add(PRICE).cast()))
}

/// SAFETY: `address` is a live native EscadraString used by the caller on the
/// game thread. Copy only its checked payload into Rust-owned storage.
unsafe fn copied_string(address: usize, buffer: &mut [u8]) -> Option<&[u8]> {
    let length = ((address + 0x10) as *const usize).read();
    let capacity = ((address + 0x18) as *const usize).read();
    if length > capacity || length > buffer.len() {
        return None;
    }
    let source = if capacity > 15 {
        (address as *const *const u8).read()
    } else {
        address as *const u8
    };
    if source.is_null() {
        return None;
    }
    source.copy_to_nonoverlapping(buffer.as_mut_ptr(), length);
    buffer.get(..length)
}

unsafe extern "C" fn label_row(control: usize) {
    if session_active() {
        menu::assign_string(control + offset_of!(Gui, text), b"OL PRICE");
    }
}

/// Updates the generated PROPERTIES caption label once the accordion has moved the native
/// caption out of `GUI_TEXT`; builder-time writes stay in `GUI_TEXT` for `prop_ui` to capture.
unsafe fn set_caption(control: usize, text: &[u8]) {
    if !prop_ui::set_field_caption(PRICE_FIELD, text) {
        menu::assign_string(control + offset_of!(Gui, text), text);
    }
}

unsafe extern "C" fn display_price(body: usize) -> i32 {
    if !session_active() {
        // SAFETY: This replaces the original GetValue call in just the price row.
        let get_value: unsafe extern "C" fn(usize) -> i32 = transmute(0x140048b80usize);
        return get_value(body);
    }
    body_stats(body).map_or(0, |(stats, _)| stats.add(PRICE).cast::<i32>().read())
}

unsafe extern "C" fn begin_edit() {
    if !session_active() {
        return;
    }
    clear_edit();
    // SAFETY: Gui_SetActiveElement has just run the validated control's native
    // begin-edit callback and published its live link target.
    let control = (ACTIVE_CONTROL as *const usize).read();
    if control == 0 || !native_string_is(control + menu::IDENTIFIER, PRICE_FIELD) {
        return;
    }
    set_caption(control, b"OL PRICE");
    let Some((target, price)) = selected_target() else {
        set_caption(control, b"SELECT ONE PART");
        return;
    };
    let original_price = price.read();
    // The native display setter passes through f32. Seed the input with the
    // exact integer, including prices that cannot be represented by that float.
    menu::assign_string(
        control + VALUE_STRING,
        original_price.to_string().as_bytes(),
    );
    if let Ok(mut edit) = EDIT.lock() {
        *edit = Some(Edit {
            control,
            target,
            original_price,
        });
    }
}

unsafe extern "C" fn finish_edit(control: usize, key: u32) {
    if !session_active() || control == 0 || (key != 13 && key != 27) {
        return;
    }
    // SAFETY: At Gui_HandleTextInputCommit entry the original, still-focused
    // control and its native input string are live. The original key handler
    // runs after this callback, including native cancellation on Escape.
    if !native_string_is(control + menu::IDENTIFIER, PRICE_FIELD) {
        return;
    }
    let edit = EDIT.lock().ok().and_then(|mut edit| edit.take());
    if key != 13 || RETURNING.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Some(edit) = edit.filter(|edit| edit.control == control) else {
        return;
    };
    if (ACTIVE_CONTROL as *const usize).read() != control
        || ((control + EDITED_FLAG) as *const u8).read() == 0
    {
        return;
    }
    match save_price(control, edit) {
        Ok(changed) => {
            if changed {
                set_caption(control, b"OL PRICE SAVED");
            }
        }
        Err(error) => {
            set_caption(control, b"OL PRICE: ERROR");
            log::warn!("hf_extended_editor: OL price not saved: {error}");
        }
    }
}

/// SAFETY: Caller owns the native input callback; selection and Stats interior
/// pointer are borrowed only until the synchronous disk update returns.
unsafe fn save_price(control: usize, edit: Edit) -> Result<bool, String> {
    let Some((target, live_price)) = selected_target() else {
        return Err("select exactly one part before editing its price".into());
    };
    if target != edit.target || live_price.read() != edit.original_price {
        return Err("selection or price changed during the edit".into());
    }
    let mut buffer = [0; 24];
    let price = copied_string(control + VALUE_STRING, &mut buffer)
        .and_then(|bytes| str::from_utf8(bytes).ok())
        .and_then(|text| text.trim().parse::<i32>().ok())
        .filter(|price| *price >= 0)
        .ok_or("price must be an integer from 0 to 2147483647")?;
    if price == edit.original_price {
        return Ok(false);
    }
    seria::save_price(&target.oid, edit.original_price, price)?;
    live_price.write(price);
    log::info!(
        "hf_extended_editor: saved OL price for {}: {} -> {price}",
        String::from_utf8_lossy(&target.oid),
        edit.original_price,
    );
    Ok(true)
}

pub unsafe fn install(patches: &mut PatchSession) -> patchy::Result {
    // SAFETY: Verified Steam 1.163 sites. The first replaces the stock price
    // getter call; the others replay whole register/stack-relative instructions.
    patches.patch_call(
        0x14014d4f2,
        5,
        aligned_call(display_price as *const (), KeepReturn::Rax),
    )?;
    for (address, length, bridge) in [
        (
            0x1400c9914,
            7,
            patchy::CallBridge {
                before_call: &[0x48, 0x89, 0xf1], // mov rcx, rsi (new price row)
                ..aligned_call(label_row as *const (), KeepReturn::Neither)
            },
        ),
        (
            0x14025f24f,
            7,
            aligned_call(begin_edit as *const (), KeepReturn::Neither),
        ),
        (
            0x14012d920,
            6,
            patchy::CallBridge {
                incoming_stack: StackAlignment::Offset8,
                ..aligned_call(finish_edit as *const (), KeepReturn::Neither)
            },
        ),
    ] {
        patches.detour_trampoline(address, length, |site| {
            let mut code = Trampoline::new();
            code.call(bridge);
            site.replay_verbatim(&mut code);
            site.resume(&mut code);
            Ok(code)
        })?;
    }
    Ok(())
}
