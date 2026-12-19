//! Modal warning / confirmation dialogs in the regular editor's native style.
//!
//! Both the CLEAR SHIPS confirmation and the first-entry disclaimer reuse the game's
//! `Gui_CreateConfirmDialog` (`0x1401c32b0`), which builds the same centred shade + panel + text +
//! YES/NO controls as the regular editor's exit/reset/load/overwrite warnings. The warning text
//! comes from localizable keys (`EXED_CLEAR_SHIPS_WARNING` / `EXED_DISCLAIMER_WARNING`) wrapped in
//! the regular editor's `{max=265}{font=dinpro_16_med}{color=...}{align=2}` markup.
//!
//! Disclaimer acceptance is runtime-only (one warning per game process): accepting suppresses the
//! warning for later editor entries in the same session, and a fresh game launch warns again.

use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::{engine, locale};

const CLEAR_SHIPS_DIALOG: &str = "EXED_CLEAR_SHIPS_CONFIRM";
const DISCLAIMER_DIALOG: &str = "EXED_DISCLAIMER_CONFIRM";
const CLEAR_YES: &[u8] = b"EXED_CLEAR_SHIPS_CONFIRM_YES\0";
const CLEAR_NO: &[u8] = b"EXED_CLEAR_SHIPS_CONFIRM_NO\0";
const DISCLAIMER_YES: &[u8] = b"EXED_DISCLAIMER_CONFIRM_YES\0";
const DISCLAIMER_NO: &[u8] = b"EXED_DISCLAIMER_CONFIRM_NO\0";
const EXIT_YES: &[u8] = b"EDITOR_EXIT_YES\0";
const EXIT_NO: &[u8] = b"EDITOR_EXIT_NO\0";

const OK_BUTTON_KEY: &CStr = c"OK_BUTTON";
const CANCEL_BUTTON_KEY: &CStr = c"CANCEL_BUTTON";

const CREATE_CONFIRM_DIALOG: usize = 0x1_401c_32b0;
const DESTROY_ELEMENTS_BY_NAME: usize = 0x1_401a_9420;
const STRING_TIDY: usize = 0x1_4000_6d70;
const WARNING_COLOR: u32 = 0xffe2_d7b3;

const CLEAR_SHIPS_WARNING_KEY: &str = "EXED_CLEAR_SHIPS_WARNING";
const CLEAR_SHIPS_WARNING_FALLBACK: &str =
    "Remove all placed ships and parts from the editor? This cannot be undone.";
const DISCLAIMER_WARNING_KEY: &str = "EXED_DISCLAIMER_WARNING";
const DISCLAIMER_WARNING_FALLBACK: &str =
    "The Extended Editor is an experimental modding tool. It can corrupt saves, profiles and libraries. Use it at your own risk.";

const MODAL_NONE: u8 = 0;
const MODAL_CLEAR_SHIPS: u8 = 1;
const MODAL_DISCLAIMER: u8 = 2;

static MODAL: AtomicU8 = AtomicU8::new(MODAL_NONE);
/// Runtime-only per-game-process acceptance of the first-entry disclaimer.
static DISCLAIMER_ACCEPTED: AtomicBool = AtomicBool::new(false);

#[repr(C, align(8))]
struct NameBuffer([u8; 0x20]);

fn warning_markup(text: &[u8]) -> Vec<u8> {
    let prefix = format!("{{max=265}}{{font=dinpro_16_med}}{{color={WARNING_COLOR}}}{{align=2}}");
    let mut markup = prefix.into_bytes();
    markup.extend_from_slice(text);
    markup
}

unsafe fn tidy(buffer: &mut NameBuffer) {
    let tidy: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(STRING_TIDY) };
    // SAFETY: buffer is an initialized EscadraName on this stack frame.
    unsafe { tidy(buffer.0.as_mut_ptr()) };
}

/// Creates one native confirm dialog; returns false when the text or name could not be prepared.
fn show_confirm_dialog(name: &str, text: &[u8]) -> bool {
    let mut name_buffer = NameBuffer([0; 0x20]);
    let mut text_buffer = NameBuffer([0; 0x20]);
    if !engine::write_fresh_escadra_bytes(name_buffer.0.as_mut_ptr() as usize, name.as_bytes()) {
        log::error!("hf_extended_editor: could not build warning dialog name '{name}'");
        return false;
    }
    let markup = warning_markup(text);
    if !engine::write_fresh_escadra_bytes(text_buffer.0.as_mut_ptr() as usize, &markup) {
        // SAFETY: name_buffer was initialized above.
        unsafe { tidy(&mut name_buffer) };
        log::error!("hf_extended_editor: could not build warning dialog text for '{name}'");
        return false;
    }
    let create: unsafe extern "C" fn(*mut u8, *mut u8, *const c_char, *const c_char, f32, f32) =
        unsafe { std::mem::transmute(CREATE_CONFIRM_DIALOG) };
    // SAFETY: both buffers are initialized EscadraNames and the two label keys are static
    // NUL-terminated strings; panelX/panelY are the two trailing stack floats the native
    // confirm-dialog builder reads (0, 0 centres the dialog, matching Editor_HandleEscapeKey).
    // Omitting them leaves stack garbage there and can push the panel and its buttons offscreen.
    unsafe {
        create(
            name_buffer.0.as_mut_ptr(),
            text_buffer.0.as_mut_ptr(),
            OK_BUTTON_KEY.as_ptr(),
            CANCEL_BUTTON_KEY.as_ptr(),
            0.0,
            0.0,
        );
        tidy(&mut text_buffer);
        tidy(&mut name_buffer);
    }
    for suffix in ["_BLACK", "_PNL", "_TXT", "_YES", "_NO"] {
        let mut element = format!("{name}{suffix}").into_bytes();
        element.push(0);
        let gui = engine::find(&element);
        if gui != 0 {
            log::info!(
                "hf_extended_editor: warning dialog element {}",
                engine::describe(gui)
            );
        } else {
            log::warn!(
                "hf_extended_editor: warning dialog element {name}{suffix} not found after creation"
            );
        }
    }
    true
}

fn destroy_dialog(name: &str) {
    let Ok(name) = std::ffi::CString::new(name) else {
        return;
    };
    let destroy: unsafe extern "C" fn(*const c_char) =
        unsafe { std::mem::transmute(DESTROY_ELEMENTS_BY_NAME) };
    // SAFETY: name is a NUL-terminated C string; this runs on the game thread.
    unsafe { destroy(name.as_ptr()) };
}

/// Opens the CLEAR SHIPS confirmation. Returns false (and logs) when the dialog could not be
/// created so the caller aborts the clear instead of executing it without a warning.
pub(crate) fn open_clear_ships_confirm() -> bool {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let text = locale::localized_caption_keyed(
            CLEAR_SHIPS_WARNING_FALLBACK,
            CLEAR_SHIPS_WARNING_KEY,
            None,
        );
        if !show_confirm_dialog(CLEAR_SHIPS_DIALOG, &text) {
            return false;
        }
        MODAL.store(MODAL_CLEAR_SHIPS, Ordering::Relaxed);
        log::info!("hf_extended_editor: CLEAR SHIPS confirmation opened");
        true
    }));
    match result {
        Ok(ok) => ok,
        Err(_) => {
            log::error!("hf_extended_editor: CLEAR SHIPS confirmation setup panicked");
            false
        }
    }
}

/// Shows the first-entry disclaimer once per game process until accepted.
pub(crate) fn on_editor_entry() {
    if catch_unwind(AssertUnwindSafe(editor_entry_inner)).is_err() {
        log::error!("hf_extended_editor: disclaimer setup panicked");
    }
}

fn editor_entry_inner() {
    MODAL.store(MODAL_NONE, Ordering::Relaxed);
    if DISCLAIMER_ACCEPTED.load(Ordering::Relaxed) {
        log::info!("hf_extended_editor: disclaimer already accepted this session; skipped");
        return;
    }
    let text =
        locale::localized_caption_keyed(DISCLAIMER_WARNING_FALLBACK, DISCLAIMER_WARNING_KEY, None);
    if show_confirm_dialog(DISCLAIMER_DIALOG, &text) {
        MODAL.store(MODAL_DISCLAIMER, Ordering::Relaxed);
        log::info!("hf_extended_editor: first-entry disclaimer shown");
    } else {
        log::error!("hf_extended_editor: could not show first-entry disclaimer");
    }
}

/// Clears modal state when the editor session ends.
pub(crate) fn reset() {
    MODAL.store(MODAL_NONE, Ordering::Relaxed);
}

/// Handles a click while a modal warning is open; returns true when the click is consumed and
/// must not reach underlying editor controls. Clicks on the native exit confirmation stay
/// available on top of the modal.
pub(crate) fn handle_click(gui: usize, button: u32) -> bool {
    let modal = MODAL.load(Ordering::Relaxed);
    if modal == MODAL_NONE {
        return false;
    }
    if engine::name_is(gui, EXIT_YES) || engine::name_is(gui, EXIT_NO) {
        return false;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        match modal {
            MODAL_CLEAR_SHIPS => {
                if button == 1 && engine::name_is(gui, CLEAR_YES) {
                    destroy_dialog(CLEAR_SHIPS_DIALOG);
                    MODAL.store(MODAL_NONE, Ordering::Relaxed);
                    log::info!("hf_extended_editor: CLEAR SHIPS confirmed");
                    crate::actions::run_clear_ships_safely();
                } else if button == 1 && engine::name_is(gui, CLEAR_NO) {
                    destroy_dialog(CLEAR_SHIPS_DIALOG);
                    MODAL.store(MODAL_NONE, Ordering::Relaxed);
                    log::info!("hf_extended_editor: CLEAR SHIPS cancelled");
                }
            }
            MODAL_DISCLAIMER => {
                if button == 1 && engine::name_is(gui, DISCLAIMER_YES) {
                    destroy_dialog(DISCLAIMER_DIALOG);
                    MODAL.store(MODAL_NONE, Ordering::Relaxed);
                    DISCLAIMER_ACCEPTED.store(true, Ordering::Relaxed);
                    log::info!(
                        "hf_extended_editor: disclaimer accepted for the rest of this game session"
                    );
                } else if button == 1 && engine::name_is(gui, DISCLAIMER_NO) {
                    destroy_dialog(DISCLAIMER_DIALOG);
                    MODAL.store(MODAL_NONE, Ordering::Relaxed);
                    log::info!("hf_extended_editor: disclaimer declined; returning to title");
                    // SAFETY: session active and on the game thread inside ClickFunc.
                    let _ = unsafe { crate::exit_editor() };
                }
            }
            _ => {}
        }
    }));
    if result.is_err() {
        log::error!("hf_extended_editor: modal warning click handler panicked");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warning_markup_matches_the_regular_editor_prefix() {
        let markup = warning_markup(b"Continue?");
        let text = String::from_utf8(markup).unwrap();
        assert!(text.starts_with("{max=265}{font=dinpro_16_med}{color="));
        assert!(text.ends_with("}{align=2}Continue?"));
        assert!(text.contains(&WARNING_COLOR.to_string()));
    }

    #[test]
    fn dialog_and_click_identifiers_are_distinct() {
        assert_ne!(CLEAR_YES, DISCLAIMER_YES);
        assert_ne!(CLEAR_NO, DISCLAIMER_NO);
        assert!(CLEAR_YES.starts_with(b"EXED_CLEAR_SHIPS_CONFIRM"));
        assert!(DISCLAIMER_YES.starts_with(b"EXED_DISCLAIMER_CONFIRM"));
        assert!(CLEAR_YES.starts_with(b"EXED_CLEAR_SHIPS_CONFIRM_YES"));
        assert!(DISCLAIMER_YES.starts_with(b"EXED_DISCLAIMER_CONFIRM_YES"));
        assert!(!b"EXED_CLEAR_SHIPS\0"
            .as_slice()
            .starts_with(CLEAR_SHIPS_DIALOG.as_bytes()));
    }
}
