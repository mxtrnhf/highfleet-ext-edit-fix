mod menu;

use std::{
    ffi::{c_char, CStr},
    mem::transmute,
    path::Path,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed},
};

use patchy::{
    CallBridge, Condition, FlagPolicy, KeepReturn, PatchSession, StackAlignment, Trampoline,
};

highfleet_mod_api::export_logger!();
patchy::export_patchy!();

const EDITOR_SHELL: &CStr = c"EditorExtended.seria";
const TITLE_SHELL: &CStr = c"Title.seria";
const PROFILE_SIZE: usize = 0x5e8; // native allocation at 0x1402954a5
const PROFILE_CTOR: usize = 0x140289530;
const QUEUE_LEVEL: usize = 0x14025afd0;
const CONSTRUCTOR_MODE: usize = 0x1403ef36a;
const CURRENT_LEVEL: usize = 0x1403c13b0;
const PENDING_LEVEL: usize = 0x1403c1390;
const LEVEL_SCRIPT: usize = 0x1403c2b80;

// All writes happen on the native game thread. The game owns its current
// campaign profile; this pointer is only the native object allocated by us.
static EDITOR_PROFILE: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static RETURNING: AtomicBool = AtomicBool::new(false);

#[no_mangle]
unsafe extern "C" fn version(version: *const c_char) -> bool {
    // SAFETY: Modloader supplies a NUL-terminated version string.
    !version.is_null() && CStr::from_ptr(version).to_bytes() == b"Steam 1.163"
}

#[no_mangle]
extern "C" fn init() -> bool {
    // SAFETY: Modloader has accepted the executable version before init.
    match unsafe { install() } {
        Ok(()) => {
            log::info!(
                "hf_extended_editor v{}: hooks installed",
                env!("CARGO_PKG_VERSION")
            );
            true
        }
        Err(error) => {
            log::error!("hf_extended_editor: {error}");
            false
        }
    }
}

/// SAFETY: `string` is a live native string borrowed on the game thread.
unsafe fn native_string_is(string: usize, expected: &CStr) -> bool {
    let compare: unsafe extern "C" fn(usize, *const c_char) -> bool = transmute(0x140004a70usize);
    compare(string, expected.as_ptr())
}

unsafe fn queue_level(name: &CStr) {
    // SAFETY: Game thread, a static filename, and save-outgoing-level disabled.
    let queue: unsafe extern "C" fn(*const c_char, u8, u8) = transmute(QUEUE_LEVEL);
    queue(name.as_ptr(), 0, 0);
}

unsafe fn enter_editor() {
    if session_active()
        || !native_string_is(CURRENT_LEVEL, TITLE_SHELL)
        || !native_string_is(PENDING_LEVEL, c"")
    {
        return;
    }
    if !Path::new("Data/Levels/EditorExtended.seria").is_file() {
        log::error!("hf_extended_editor: EditorExtended.seria is missing");
        return;
    }
    // SAFETY: Use the same native allocation and constructor as the engine's
    // standalone profile at 0x1402954a5. No slot list owns this object.
    let allocate: unsafe extern "C" fn(usize) -> *mut u8 = transmute(menu::NATIVE_NEW);
    let construct: unsafe extern "C" fn(*mut u8) -> *mut u8 = transmute(PROFILE_CTOR);
    let storage = allocate(PROFILE_SIZE);
    if storage.is_null() {
        log::error!("hf_extended_editor: could not allocate transient profile");
        return;
    }
    EDITOR_PROFILE.store(construct(storage), Relaxed);
    queue_level(EDITOR_SHELL);
    log::info!("hf_extended_editor: opening editor with transient profile");
}

unsafe extern "C" fn exit_editor() -> bool {
    if !session_active() {
        return false;
    }
    if !RETURNING.load(Relaxed) && native_string_is(CURRENT_LEVEL, EDITOR_SHELL) {
        if !Path::new("Data/Levels/Title.seria").is_file() {
            log::error!("hf_extended_editor: Title.seria is missing");
            return true;
        }
        RETURNING.store(true, Relaxed);
        // App_ReloadSeria performs the native close once at its normal seam.
        queue_level(TITLE_SHELL);
        log::info!("hf_extended_editor: returning to title");
    }
    true
}

unsafe extern "C" fn finish_title_menu() {
    // SAFETY: Native title UI is being rebuilt after the editor teardown and
    // level deserialize. Use the native deleting destructor only for our
    // scratch Profile (same slot as the cache deletion at 0x14028aefd).
    let profile = EDITOR_PROFILE.swap(null_mut(), Relaxed);
    if !profile.is_null() {
        let vtable = profile.cast::<*const usize>().read();
        let destroy: unsafe extern "C" fn(*mut u8, u32) = transmute(vtable.read());
        destroy(profile, 1);
        RETURNING.store(false, Relaxed);
        log::info!("hf_extended_editor: transient profile released");
    }
    menu::add_title_button();
}

extern "C" fn session_active() -> bool {
    !EDITOR_PROFILE.load(Relaxed).is_null()
}

extern "C" fn should_clone_held_item() -> bool {
    // SAFETY: The verified Steam 1.163 image owns this mode byte. This runs
    // on the editor input thread at the native reads of the same byte.
    session_active() || unsafe { (CONSTRUCTOR_MODE as *const u8).read() != 0 }
}

extern "C" fn transient_profile() -> *mut u8 {
    EDITOR_PROFILE.load(Relaxed)
}

unsafe extern "C" fn handle_click(gui: usize, button: u32) -> bool {
    // SAFETY: !ClickFunc has validated the GUI type before this seam. The
    // identifier belongs to the live native control at R12.
    let identifier = gui + menu::IDENTIFIER;
    if native_string_is(identifier, menu::TITLE_ACTION) {
        if button == 1 {
            enter_editor();
        }
        return true;
    }
    if native_string_is(identifier, menu::EXIT_ACTION) {
        if button == 1 {
            exit_editor();
        }
        return true;
    }
    session_active()
        && [c"ED_SHPWRK_EXIT", c"EDITOR_EXIT_YES", c"SCR_ED_RUN"]
            .iter()
            .any(|name| native_string_is(identifier, name))
        && exit_editor()
}

unsafe extern "C" fn initialize_editor(menu_mode: u8, reset_view: u8, constructor_mode: u8) {
    // SAFETY: Replacement for the exact native call in the extended phase-1
    // branch. Its three arguments are unchanged.
    let initialize: unsafe extern "C" fn(u8, u8, u8) = transmute(0x1400beea0usize);
    initialize(menu_mode, reset_view, constructor_mode);
    if session_active() {
        menu::add_exit_button();
    }
}

unsafe extern "C" fn load_level() -> bool {
    // The older community shortcut copies EditorExtended over Credits.
    // Restore the native script only for that exact pair; never touch the file.
    if native_string_is(PENDING_LEVEL, c"Credits.seria")
        && native_string_is(LEVEL_SCRIPT, c"SCR_EDITOR_EXTENDED")
    {
        menu::assign_string(LEVEL_SCRIPT, b"SCR_CREDITS");
    }
    let load: unsafe extern "C" fn() -> bool = transmute(0x1402d4270usize);
    load()
}

unsafe extern "C" fn close_phase_three() -> bool {
    if exit_editor() {
        return true;
    }
    let close: unsafe extern "C" fn() = transmute(0x1400d2260usize);
    close();
    false
}

unsafe extern "C" fn serialize_parts(library: usize, path: *const c_char) {
    if !session_active() {
        let serialize: unsafe extern "C" fn(usize, *const c_char) -> bool =
            transmute(0x14024e3e0usize);
        serialize(library, path);
    }
}

/// Bridge for a native void call replacement, or a callback in straight-line
/// code. The named native sites below are already in an aligned game frame.
fn aligned_call(callback: *const (), keep_return: KeepReturn) -> CallBridge<'static> {
    CallBridge {
        callback,
        incoming_stack: StackAlignment::Aligned16,
        flags: FlagPolicy::Preserve,
        keep_return,
        before_call: &[],
        after_call: &[],
    }
}

/// Stage an optional early return or a jump inside the same native frame.
///
/// SAFETY: `address..address+size` contains relocatable whole instructions
/// when `replay` is set. Both the normal and handled continuation must be
/// valid for this site's live registers, flags and stack.
unsafe fn branch_on_callback(
    patches: &mut PatchSession,
    address: usize,
    size: usize,
    bridge: CallBridge<'_>,
    destination: Option<usize>,
    replay: bool,
) -> patchy::Result {
    patches.detour_trampoline(address, size, |site| {
        let mut code = Trampoline::new();
        let handled = code.new_label();
        code.call(bridge).jump_if(Condition::NotEqual, handled);
        if replay {
            site.replay_verbatim(&mut code);
        }
        site.resume(&mut code);
        code.bind(handled)?;
        match destination {
            Some(address) => code.relative_jump(address),
            None => code.bytes(&[0xc3]),
        };
        Ok(code)
    })?;
    Ok(())
}

unsafe fn install() -> patchy::Result {
    let mut patches = PatchSession::new()?;
    // SAFETY: These are the documented 1.163 seams in findings.md. The
    // title/click sites are after native validation; their relocated MOV/LEA
    // instructions are stack/register-relative. Predicate bridges restore
    // the live argument registers before taking either continuation.
    patches.detour_trampoline(0x1401fc71d, 7, |site| {
        let mut code = Trampoline::new();
        code.call(aligned_call(
            finish_title_menu as *const (),
            KeepReturn::Neither,
        ));
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        Ok(code)
    })?;
    let predicate = |callback, before_call| CallBridge {
        flags: FlagPolicy::KeepProduced,
        before_call,
        after_call: &[0x84, 0xc0], // test al, al
        ..aligned_call(callback, KeepReturn::Neither)
    };
    branch_on_callback(
        &mut patches,
        0x14012f1e3,
        7,
        // mov rcx, r12; mov edx, r13d (saved native button code)
        predicate(
            handle_click as *const (),
            &[0x4c, 0x89, 0xe1, 0x44, 0x89, 0xea],
        ),
        Some(0x14013e3fe),
        true,
    )?;
    branch_on_callback(
        &mut patches,
        0x140211220,
        5,
        CallBridge {
            incoming_stack: StackAlignment::Offset8,
            ..predicate(exit_editor as *const (), &[])
        },
        None,
        true,
    )?;
    branch_on_callback(
        &mut patches,
        0x140292ab0,
        6,
        CallBridge {
            callback: transient_profile as *const (),
            incoming_stack: StackAlignment::Offset8,
            flags: FlagPolicy::KeepProduced,
            keep_return: KeepReturn::Rax,
            before_call: &[],
            after_call: &[0x48, 0x85, 0xc0], // test rax, rax
        },
        None,
        true,
    )?;
    // Phase 0's original CALL is rel32 and must be reissued, not copied.
    patches.detour_trampoline(0x1402b39b9, 5, |site| {
        let mut code = Trampoline::new();
        let active = code.new_label();
        code.call(predicate(session_active as *const (), &[]))
            .jump_if(Condition::NotEqual, active)
            .absolute_call(0x140292a90usize as *const ());
        site.resume(&mut code);
        code.bind(active)?.relative_jump(0x1402c755c);
        Ok(code)
    })?;
    branch_on_callback(
        &mut patches,
        0x1402b38ef,
        5,
        predicate(close_phase_three as *const (), &[]),
        Some(0x1402c7562),
        false,
    )?;
    // Skip fleet collection and fuel payout during our close, but still clear
    // pending fuel and let the native routine release its GUI and libraries.
    patches.detour_trampoline(0x1400d22bd, 5, |site| {
        let mut code = Trampoline::new();
        let active = code.new_label();
        code.call(predicate(session_active as *const (), &[]))
            .jump_if(Condition::NotEqual, active)
            .absolute_call(0x140292a90usize as *const ());
        site.resume(&mut code);
        code.bind(active)?.relative_jump(0x1400d22e8);
        Ok(code)
    })?;
    patches.patch_call(
        0x1400d230e,
        5,
        aligned_call(serialize_parts as *const (), KeepReturn::Neither),
    )?;
    patches.patch_call(
        0x1402b3911,
        5,
        aligned_call(initialize_editor as *const (), KeepReturn::Neither),
    )?;
    patches.patch_call(
        0x140240f04,
        5,
        aligned_call(load_level as *const (), KeepReturn::Rax),
    )?;
    // Editor_MouseButtonHandler checks constructor mode before making its
    // clone and again before handing the clone to the cursor. Both seams
    // replace just the CMP; the following JZ still sees the predicate's ZF.
    // The native Shift, category, placement and failed-clone guards remain.
    let clone_mode = predicate(should_clone_held_item as *const (), &[]);
    patches.patch_call(0x1400bc0a2, 6, clone_mode)?;
    patches.patch_call(0x1400bc13d, 7, clone_mode)?;
    patches.install_permanently()
}
