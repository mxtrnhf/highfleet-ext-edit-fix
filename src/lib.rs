mod actions;
mod battle;
mod captions;
mod engine;
mod image_ui;
mod library_ui;
mod locale;
mod manual_ui;
mod mem;
mod menu;
mod menu_ui;
mod mesh_ui;
mod modal;
mod multi_joint;
mod pages;
mod parts;
mod price;
mod prop_ui;
mod saveload_ui;
mod slots_ui;
mod stats;
mod sub_add;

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
pub(crate) const PENDING_LEVEL: usize = 0x1403c1390;
const LEVEL_SCRIPT: usize = 0x1403c2b80;

// All writes happen on the native game thread. The game owns its current
// campaign profile; this pointer is only the native object allocated by us.
static EDITOR_PROFILE: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static BATTLE_PROFILE: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static RETURNING: AtomicBool = AtomicBool::new(false);

#[no_mangle]
unsafe extern "C" fn version(version: *const c_char) -> bool {
    // SAFETY: Modloader supplies a NUL-terminated version string.
    !version.is_null() && CStr::from_ptr(version).to_bytes() == b"Steam 1.163"
}

#[no_mangle]
extern "C" fn init() -> bool {
    battle::recover_on_launch();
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

pub(crate) unsafe extern "C" fn exit_editor() -> bool {
    if !session_active() {
        return false;
    }
    if !RETURNING.load(Relaxed) && native_string_is(CURRENT_LEVEL, EDITOR_SHELL) {
        if !Path::new("Data/Levels/Title.seria").is_file() {
            log::error!("hf_extended_editor: Title.seria is missing");
            return true;
        }
        RETURNING.store(true, Relaxed);
        stats::save_on_exit();
        // App_ReloadSeria performs the native close once at its normal seam.
        queue_level(TITLE_SHELL);
        log::info!("hf_extended_editor: returning to title");
    }
    true
}

unsafe extern "C" fn finish_title_menu() {
    battle::on_title_menu();
    // SAFETY: Native title UI is being rebuilt after the editor teardown and
    // level deserialize. Use the native deleting destructor only for our
    // scratch Profile (same slot as the cache deletion at 0x14028aefd).
    let profile = EDITOR_PROFILE.swap(null_mut(), Relaxed);
    if !profile.is_null() {
        price::clear_edit();
        let vtable = profile.cast::<*const usize>().read();
        let destroy: unsafe extern "C" fn(*mut u8, u32) = transmute(vtable.read());
        destroy(profile, 1);
        RETURNING.store(false, Relaxed);
        log::info!("hf_extended_editor: transient profile released");
    }
    release_battle_profile();
    battle::clear_tracked_ships();
    stats::save_on_exit();
    library_ui::cleanup();
    image_ui::cleanup();
    mesh_ui::cleanup();
    slots_ui::cleanup();
    modal::reset();
    menu::add_title_button();
}

pub(crate) extern "C" fn session_active() -> bool {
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

/// Parks the transient editor profile so the native battle exit flow sees the real campaign
/// profile and our session hooks stand down.
pub(crate) fn park_profile_for_battle() -> bool {
    let profile = EDITOR_PROFILE.swap(null_mut(), Relaxed);
    if profile.is_null() {
        return false;
    }
    BATTLE_PROFILE.store(profile, Relaxed);
    log::info!("hf_extended_editor: transient editor profile parked for battle flow");
    true
}

/// Releases the parked transient editor profile once the simulated town battle is over.
pub(crate) fn release_battle_profile() {
    let profile = BATTLE_PROFILE.swap(null_mut(), Relaxed);
    if profile.is_null() {
        return;
    }
    unsafe {
        price::clear_edit();
        let vtable = profile.cast::<*const usize>().read();
        let destroy: unsafe extern "C" fn(*mut u8, u32) = transmute(vtable.read());
        destroy(profile, 1);
    }
    log::info!("hf_extended_editor: parked battle profile released");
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
    if session_active() && modal::handle_click(gui, button) {
        return true;
    }
    if session_active() && actions::handle_click(gui, button) {
        return true;
    }
    if session_active() && manual_ui::handle_click(gui, button) {
        return true;
    }
    if session_active() && prop_ui::handle_click(gui, button) {
        return true;
    }
    if session_active() && library_ui::handle_click(gui, button) {
        return true;
    }
    if session_active() && image_ui::handle_click(gui, button) {
        return true;
    }
    if session_active() && mesh_ui::handle_click(gui, button) {
        return true;
    }
    if session_active() && slots_ui::handle_click(gui, button) {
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
        // Reloads manual pages, glossary entries and locale text-file strings before either the
        // legacy caption pass or the rich-label main-tools restyle asks for them.
        manual_ui::on_editor_gui();
        locale::on_editor_entry();
        stats::on_editor_entry();
        prop_ui::on_editor_gui();
        menu_ui::on_editor_gui();
        library_ui::on_editor_gui();
        saveload_ui::on_editor_gui();
        image_ui::on_editor_gui();
        mesh_ui::on_editor_gui();
        slots_ui::on_editor_gui();
        modal::on_editor_entry();
    }
}

/// Runs before every editor label pass (`0x1400d4380` entry).
unsafe extern "C" fn editor_label_pass_pre() {
    if !session_active() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        manual_ui::tick();
        menu_ui::tick();
        library_ui::tick();
        locale::refresh_dynamic_captions();
        image_ui::tick();
        mesh_ui::tick();
        slots_ui::tick();
    }));
}

/// Raw prelude for the ctrl+LMB full-stack count hook in `GUI_ClickFunc`.
///
/// The stolen instruction is `mov r8d, [r14+0x7a8]` (7 bytes). This prelude saves the volatile
/// registers, passes the clicked body in `RCX`, calls `library_ui::full_stack_count`, moves its
/// `EAX` result into `R8D` (skipping the saved R8 on restore), restores everything else and jumps
/// to the branch continuation `0x14012ffd6`.
fn library_buy_count_prelude(callback: usize) -> Vec<u8> {
    let mut code = vec![
        0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53,
        0x53, // push rax..rbx
        0x4c, 0x89, 0xf1, // mov rcx, r14
        0x48, 0x83, 0xec,
        0x20, // sub rsp, 0x20 (shadow space; 64-byte pushes keep 16 alignment)
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend((callback as u64).to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax
        0x41, 0x89, 0xc0, // mov r8d, eax
        0x48, 0x83, 0xc4, 0x20, // add rsp, 0x20
        0x5b, // pop rbx
        0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, // pop r11, r10, r9
        0x48, 0x83, 0xc4, 0x08, // add rsp, 8 (skip saved r8, keep callback result in r8d)
        0x5a, 0x59, 0x58, // pop rdx, rcx, rax
    ]);
    code
}

/// Raw prelude for entry hooks on `Text_DrawSingleLineFormat` / `Text_DrawRotatedLabel`.
///
/// Both functions take the text pointer as the fifth argument at `[entry RSP + 0x28]`. The prelude
/// saves the caller-saved GPRs/XMMs, passes the address of that stack slot to `locale::translate_text_slot`,
/// restores everything, then lets the trampoline replay the stolen prologue.
fn text_slot_hook_prelude(callback: usize) -> Vec<u8> {
    let mut code: Vec<u8> = vec![
        0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41,
        0x53, // push rax,rcx,rdx,r8..r11
        0x48, 0x81, 0xec, 0x80, 0x00, 0x00, 0x00, // sub rsp, 0x80
        0x0f, 0x29, 0x44, 0x24, 0x20, // movaps [rsp+0x20], xmm0
        0x0f, 0x29, 0x4c, 0x24, 0x30, // movaps [rsp+0x30], xmm1
        0x0f, 0x29, 0x54, 0x24, 0x40, // movaps [rsp+0x40], xmm2
        0x0f, 0x29, 0x5c, 0x24, 0x50, // movaps [rsp+0x50], xmm3
        0x0f, 0x29, 0x64, 0x24, 0x60, // movaps [rsp+0x60], xmm4
        0x0f, 0x29, 0x6c, 0x24, 0x70, // movaps [rsp+0x70], xmm5
        0x48, 0x8d, 0x8c, 0x24, 0xe0, 0x00, 0x00, 0x00, // lea rcx, [rsp+0xe0]
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend(callback.to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax
        0x0f, 0x28, 0x44, 0x24, 0x20, // movaps xmm0, [rsp+0x20]
        0x0f, 0x28, 0x4c, 0x24, 0x30, // movaps xmm1, [rsp+0x30]
        0x0f, 0x28, 0x54, 0x24, 0x40, // movaps xmm2, [rsp+0x40]
        0x0f, 0x28, 0x5c, 0x24, 0x50, // movaps xmm3, [rsp+0x50]
        0x0f, 0x28, 0x64, 0x24, 0x60, // movaps xmm4, [rsp+0x60]
        0x0f, 0x28, 0x6c, 0x24, 0x70, // movaps xmm5, [rsp+0x70]
        0x48, 0x81, 0xc4, 0x80, 0x00, 0x00, 0x00, // add rsp, 0x80
        0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, // pop r11,r10,r9,r8
        0x5a, 0x59, 0x58, // pop rdx,rcx,rax
    ]);
    code
}

/// Raw prelude for the `~0e` glossary-child positioning call in `Text_ProcessTildeDirectives`.
///
/// The native call at `0x140162431` invokes `safeSetBodyPosition(child, x, y)` with `RCX=child`,
/// `RDI=parent` and `XMM1/XMM2` the local position. The prelude stages `x/y` and the parent
/// pointer, calls `engine::correct_glossary_position`, restores the adjusted floats, and forwards
/// the original call so the callee returns straight to the native continuation.
fn glossary_position_prelude(callback: usize) -> Vec<u8> {
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x40, // sub rsp, 0x40
        0x48, 0x89, 0x4c, 0x24, 0x28, // mov [rsp+0x28], rcx
        0xf3, 0x0f, 0x11, 0x4c, 0x24, 0x20, // movss [rsp+0x20], xmm1
        0xf3, 0x0f, 0x11, 0x54, 0x24, 0x24, // movss [rsp+0x24], xmm2
        0x48, 0x8b, 0xd7, // mov rdx, rdi
        0x4c, 0x8d, 0x44, 0x24, 0x20, // lea r8, [rsp+0x20]
        0x4c, 0x8d, 0x4c, 0x24, 0x24, // lea r9, [rsp+0x24]
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend((callback as u64).to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax
        0x48, 0x8b, 0x4c, 0x24, 0x28, // mov rcx, [rsp+0x28]
        0xf3, 0x0f, 0x10, 0x4c, 0x24, 0x20, // movss xmm1, [rsp+0x20]
        0xf3, 0x0f, 0x10, 0x54, 0x24, 0x24, // movss xmm2, [rsp+0x24]
        0x48, 0xb8, // mov rax, imm64
    ]);
    code.extend((0x1_4005_21f0usize as u64).to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax (native safeSetBodyPosition)
        0x48, 0x83, 0xc4, 0x40, // add rsp, 0x40
    ]);
    code
}

unsafe extern "C" fn load_level() -> bool {
    battle::on_level_load();
    // The older community shortcut copies EditorExtended over Credits.
    // Restore the native script only for that exact pair; never touch the file.
    if native_string_is(PENDING_LEVEL, c"Credits.seria")
        && native_string_is(LEVEL_SCRIPT, c"SCR_EDITOR_EXTENDED")
    {
        menu::assign_string(LEVEL_SCRIPT, b"SCR_CREDITS");
    }
    let load: unsafe extern "C" fn() -> bool = transmute(0x1402d4270usize);
    let ok = load();
    battle::on_level_loaded();
    ok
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
    // SAFETY: called on the game thread from the native close path with a live library and path.
    unsafe { parts::serialize_parts(library, path) };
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
        0x14012ec8b,
        5,
        aligned_call(
            stats::commit_property_edit as *const (),
            KeepReturn::Neither,
        ),
    )?;
    // Native ED_IMAGE_IMAGES click branch replaced String_AssignCopy on sprite+0x90 without
    // releasing the resolved animation (+0x78), so Sprite_Load early-returned and the first
    // animation stuck. Replace that one call with the proper name-set path.
    patches.patch_call(
        0x14013ad88,
        5,
        aligned_call(
            image_ui::native_assign_animation as *const (),
            KeepReturn::Neither,
        ),
    )?;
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
    // List_BuildScrollList entry: rewrite the legacy ED_SAVELOAD_LIST build arguments to the
    // regular Shipworks list geometry/font before the native row buttons and slider are created.
    patches.detour_trampoline(saveload_ui::LIST_BUILD_SITE, 7, |site| {
        let mut code = Trampoline::new();
        code.bytes(&saveload_ui::list_build_prelude(
            saveload_ui::override_list_build_args as *const () as usize,
        ));
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        Ok(code)
    })?;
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
    // Editor label pass entry: per-frame manual slide progress and dynamic caption refresh.
    // The qol elevation feature patches the CALL at 0x140303fb4, so hook the callee entry instead.
    patches.detour_trampoline(0x1400d4380, 7, |site| {
        let mut code = Trampoline::new();
        code.call(CallBridge {
            callback: editor_label_pass_pre as *const (),
            incoming_stack: StackAlignment::Offset8,
            flags: FlagPolicy::Preserve,
            keep_return: KeepReturn::Neither,
            before_call: &[],
            after_call: &[],
        });
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        Ok(code)
    })?;
    // ObjectList_SetupGridLayout after it fills the owner-children scratch array (mov rax,[rbx+0xeb8])
    // and before it assigns cells: lets the library search filter the visible grid while every body
    // stays in the live EDITOR_LIBRARY node. RBX is the live ObjectList.
    patches.detour_trampoline(0x14012e32e, 7, |site| {
        let mut code = Trampoline::new();
        code.call(CallBridge {
            callback: library_ui::filter_layout_scratch as *const (),
            incoming_stack: StackAlignment::Aligned16,
            flags: FlagPolicy::Preserve,
            keep_return: KeepReturn::Neither,
            before_call: &[0x48, 0x89, 0xd9], // mov rcx, rbx
            after_call: &[],
        });
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        Ok(code)
    })?;
    // Swap hardcoded editor literals before the two native text draw paths consume them.
    // Manual-file glossary definitions: override Gui_LookupStringByKey for GLOSS_* keys while
    // the extended editor session is active. Hook the post-prologue instruction at +6 rather
    // than the entry at 0x1401ae090, which hf_events detours for dialogue-table injection; the
    // spans are disjoint (0x1401ae090..0x1401ae096 and 0x1401ae096..0x1401ae09c). The entry's
    // four callee-saved pushes have already run at +6, so handled lookups unwind them directly.
    patches.detour_trampoline(0x1401ae096, 6, |site| {
        let mut code = Trampoline::new();
        let handled = code.new_label();
        code.call(CallBridge {
            callback: pages::glossary_lookup_override as *const (),
            incoming_stack: StackAlignment::Offset8,
            flags: FlagPolicy::KeepProduced,
            keep_return: KeepReturn::Rax,
            before_call: &[],
            after_call: &[0x48, 0x85, 0xc0], // test rax, rax
        })
        .jump_if(Condition::NotEqual, handled);
        // Replay PUSH R15; SUB RSP, 0x50 from 0x1401ae096.
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        code.bind(handled)?;
        // Unwind PUSH RBX; PUSH RBP; PUSH RDI; PUSH R13 from 0x1401ae090..0x1401ae095.
        code.bytes(&[0x41, 0x5d, 0x5f, 0x5d, 0x5b, 0xc3]); // pop r13; pop rdi; pop rbp; pop rbx; ret
        Ok(code)
    })?;
    patches.detour_trampoline(0x14016f290, 8, |site| {
        let mut code = Trampoline::new();
        code.bytes(&text_slot_hook_prelude(
            locale::translate_text_slot as *const () as usize,
        ));
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        Ok(code)
    })?;
    patches.detour_trampoline(0x14016eb40, 8, |site| {
        let mut code = Trampoline::new();
        code.bytes(&text_slot_hook_prelude(
            locale::translate_text_slot as *const () as usize,
        ));
        site.replay_verbatim(&mut code);
        site.resume(&mut code);
        Ok(code)
    })?;
    // ctrl+LMB full-stack count in GUI_ClickFunc's ED_LIBRARY_INV branch: detour the 7-byte
    // `mov r8d,[r14+0x7a8]` so PART MENUS clamps to one click while real library tabs return a
    // full-stack clone without detaching the prototype. This site is clear of hf_cargo's patch
    // at 0x14016301f.
    let buy_count_site = library_ui::LIBRARY_BUY_COUNT_SITE;
    let buy_count_site_ok = crate::mem::readable(buy_count_site, 7)
        && unsafe {
            std::slice::from_raw_parts(buy_count_site as *const u8, 7)
                == library_ui::LIBRARY_BUY_COUNT_STOLEN
        };
    if buy_count_site_ok {
        patches.detour_trampoline(buy_count_site, 7, |_site| {
            let mut code = Trampoline::new();
            code.bytes(&library_buy_count_prelude(
                library_ui::full_stack_count as *const () as usize,
            ));
            code.relative_jump(library_ui::LIBRARY_BUY_COUNT_CONTINUATION);
            Ok(code)
        })?;
        log::info!(
            "hf_extended_editor: ctrl+LMB library full-stack count hooked at {buy_count_site:#x}"
        );
    } else {
        log::error!(
            "hf_extended_editor: library ctrl+LMB site {buy_count_site:#x} bytes differ or unreadable"
        );
    }
    // EDIT -> SUB ADD: immediately after Body::Add attaches the picked child (and before
    // Editor_SetMode(4)), release the held part so mouse moves cannot overwrite the parent-local
    // position that Body::Add just computed for the new child.
    let child_add_site = sub_add::POST_ATTACH_SITE;
    let child_add_ok = mem::readable(child_add_site, sub_add::POST_ATTACH_STOLEN.len())
        && unsafe {
            std::slice::from_raw_parts(
                child_add_site as *const u8,
                sub_add::POST_ATTACH_STOLEN.len(),
            ) == sub_add::POST_ATTACH_STOLEN
        };
    if child_add_ok {
        patches.detour_trampoline(child_add_site, sub_add::POST_ATTACH_STOLEN.len(), |site| {
            let mut code = Trampoline::new();
            code.bytes(&sub_add::post_attach_prelude(
                sub_add::release_held_after_child_add as *const () as usize,
            ));
            site.replay_verbatim(&mut code);
            site.resume(&mut code);
            Ok(code)
        })?;
        log::info!(
            "hf_extended_editor: SUB child-add release hook installed at {child_add_site:#x}"
        );
    } else {
        log::error!(
            "hf_extended_editor: SUB child-add site {child_add_site:#x} bytes differ or unreadable"
        );
    }
    // Glossary `~0e` child positioning inside `Text_ProcessTildeDirectives`: subtract ancestor
    // offsets for `GL_GLOSSARY` children of labels nested under moved panels.
    let glossary_site = 0x1_4016_2431usize;
    let glossary_stolen = [0xe8, 0xba, 0xfd, 0xee, 0xff];
    let glossary_site_ok = crate::mem::readable(glossary_site, glossary_stolen.len())
        && unsafe {
            std::slice::from_raw_parts(glossary_site as *const u8, glossary_stolen.len())
                == glossary_stolen
        };
    if glossary_site_ok {
        patches.detour_trampoline(glossary_site, glossary_stolen.len(), |site| {
            let mut code = Trampoline::new();
            code.bytes(&glossary_position_prelude(
                engine::correct_glossary_position as *const () as usize,
            ));
            site.resume(&mut code);
            Ok(code)
        })?;
        log::info!("hf_extended_editor: glossary position hook installed at {glossary_site:#x}");
    } else {
        log::error!(
            "hf_extended_editor: glossary position site {glossary_site:#x} bytes differ or unreadable"
        );
    }
    // COUPLINGS mode lifecycle: log every Editor_SetMode transition and sanitize a damaged
    // slot-pin ring before the native teardown walks it (entry head is MOV RAX,RSP; MOV [RAX+8],RBX).
    let mode_site = slots_ui::SET_MODE_SITE;
    let mode_ok = mem::readable(mode_site, slots_ui::SET_MODE_STOLEN.len())
        && unsafe {
            std::slice::from_raw_parts(mode_site as *const u8, slots_ui::SET_MODE_STOLEN.len())
                == slots_ui::SET_MODE_STOLEN
        };
    if mode_ok {
        patches.detour_trampoline(mode_site, slots_ui::SET_MODE_STOLEN.len(), |site| {
            let mut code = Trampoline::new();
            code.call(CallBridge {
                callback: slots_ui::on_set_mode_entry as *const (),
                incoming_stack: StackAlignment::Offset8,
                flags: FlagPolicy::Preserve,
                keep_return: KeepReturn::Neither,
                before_call: &[],
                after_call: &[],
            });
            site.replay_verbatim(&mut code);
            site.resume(&mut code);
            Ok(code)
        })?;
        log::info!(
            "hf_extended_editor: COUPLINGS mode-transition hook installed at {mode_site:#x} (Editor_SetMode)"
        );
    } else {
        log::error!(
            "hf_extended_editor: COUPLINGS mode-transition site {mode_site:#x} bytes differ or unreadable; ring sanitize disabled"
        );
    }
    // COUPLINGS drag release: `Sound_UpdateMapInstruments` has no `ED_SLOT_PIN` branch, so a
    // dragged slot pin never wrote its position back into the `Slot`. Run before the identifier
    // comparisons (whole instruction `LEA RBX,[RDX+0xa40]`, 7 bytes) and replay it.
    let drag_site = slots_ui::DRAG_SYNC_SITE;
    let drag_ok = mem::readable(drag_site, slots_ui::DRAG_SYNC_STOLEN.len())
        && unsafe {
            std::slice::from_raw_parts(drag_site as *const u8, slots_ui::DRAG_SYNC_STOLEN.len())
                == slots_ui::DRAG_SYNC_STOLEN
        };
    if drag_ok {
        patches.detour_trampoline(drag_site, slots_ui::DRAG_SYNC_STOLEN.len(), |site| {
            let mut code = Trampoline::new();
            code.call(CallBridge {
                callback: slots_ui::on_drag_reset as *const (),
                incoming_stack: StackAlignment::Aligned16,
                flags: FlagPolicy::Preserve,
                keep_return: KeepReturn::Neither,
                before_call: &[],
                after_call: &[],
            });
            site.replay_verbatim(&mut code);
            site.resume(&mut code);
            Ok(code)
        })?;
        log::info!(
            "hf_extended_editor: COUPLINGS drag-sync hook installed at {drag_site:#x} (Sound_UpdateMapInstruments)"
        );
    } else {
        log::error!(
            "hf_extended_editor: COUPLINGS drag-sync site {drag_site:#x} bytes differ or unreadable; slot-pin drags will not persist"
        );
    }
    // Remember ship designs loaded by SAVE/LOAD during an editor session so SIMULATE BATTLE can
    // respawn them in the town scene after City.seria replaces the editor world.
    let volume_site = 0x1_4022_5c00usize;
    let volume_stolen = [0x48, 0x89, 0x5c, 0x24, 0x08];
    let volume_site_ok = mem::readable(volume_site, volume_stolen.len())
        && unsafe {
            std::slice::from_raw_parts(volume_site as *const u8, volume_stolen.len())
                == volume_stolen
        };
    if volume_site_ok {
        patches.detour_trampoline(volume_site, volume_stolen.len(), |site| {
            let mut code = Trampoline::new();
            code.call(CallBridge {
                callback: battle::on_volume_load as *const (),
                incoming_stack: StackAlignment::Offset8,
                flags: FlagPolicy::Preserve,
                keep_return: KeepReturn::Neither,
                before_call: &[],
                after_call: &[],
            });
            site.replay_verbatim(&mut code);
            site.resume(&mut code);
            Ok(code)
        })?;
        log::info!(
            "hf_extended_editor: ship-load tracking hook installed at {volume_site:#x} (Volume_LoadAndRecenter)"
        );
    } else {
        log::error!(
            "hf_extended_editor: ship-load tracking site {volume_site:#x} bytes differ or unreadable; SIMULATE BATTLE will not respawn tracked ships"
        );
    }
    price::install(&mut patches)?;
    // Merged hf_multi_joint v1.1.0: per-slot mount rules + power-grid connectivity.
    multi_joint::install(&mut patches);
    patches.install_permanently()
}
