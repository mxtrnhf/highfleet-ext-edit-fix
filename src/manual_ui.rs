//! Extended-editor manual button, slide-in panel and page navigation.
//!
//! Portions adapted from `hf_manual` v0.1.0 (MIT, Copyright (c) 2026 Duumvir-hf).
//! The elements are root-level native GUI children; frames are driven from the editor label-pass
//! entry and clicks from the mod's existing `ClickFunc` hook.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::engine::{self, RootSpec};
use crate::mem;
use crate::pages::{self, Page};

// Distinct from hf_manual's MANUAL_* identifiers: hf_manual's HandleClick hook intercepts those
// names by identifier even when its own elements are not present.
const BOX_NAME: &[u8] = b"EXED_MANUAL_BOX\0";
const PANEL_NAME: &[u8] = b"EXED_MANUAL_PANEL\0";
const PREV_NAME: &[u8] = b"EXED_MANUAL_PREV\0";
const NEXT_NAME: &[u8] = b"EXED_MANUAL_NEXT\0";
const CLOSE_NAME: &[u8] = b"EXED_MANUAL_CLOSE\0";
const STATUS_NAME: &[u8] = b"EXED_MANUAL_STATUS\0";

const FONT_FLASH: &[u8] = b"flash_large\0";
const FONT_DINPRO: &[u8] = b"dinpro_16_med\0";
const FONT_BUTTON: &[u8] = b"dinpro_18_med\0";

/// Bottom-right margin of the 1920x1080 screen (GUI origin is the screen centre, +y down).
const SCREEN_HALF_W: f32 = 960.0;
const SCREEN_HALF_H: f32 = 540.0;
const BOX_RIGHT_MARGIN: f32 = 25.0;
const BOX_BOTTOM_MARGIN: f32 = 20.0;
const FALLBACK_BOX_SIZE: (f32, f32) = (90.0, 80.0);

const PANEL_BASE: (f32, f32) = (0.0, 0.0);
const PANEL_SIZE: (f32, f32) = (980.0, 610.0);
const PANEL_BG_ANIMATION_NAME: &str = "ext_ed_background";
const PANEL_BG_ANIMATION: &[u8] = b"ext_ed_background\0";
const BUTTON_ANIMATION_NAME: &str = "ext_ed_manual_button";
const BUTTON_ANIMATION: &[u8] = b"ext_ed_manual_button\0";
const SLIDE_DISTANCE: f32 = 1000.0;
const SLIDE_STEP: f32 = 0.02 / 0.3;

const PREV_SIZE: (f32, f32) = (160.0, 36.0);
const PREV_OFFSET: (f32, f32) = (-330.0, 245.0);
const NEXT_SIZE: (f32, f32) = (160.0, 36.0);
const NEXT_OFFSET: (f32, f32) = (330.0, 245.0);
const CLOSE_SIZE: (f32, f32) = (48.0, 48.0);
const CLOSE_OFFSET: (f32, f32) = (438.0, -255.0);
const STATUS_SIZE: (f32, f32) = (760.0, 24.0);
const STATUS_OFFSET: (f32, f32) = (0.0, 272.0);

const FALLBACK_BOX_ART: &[u8] = b"note_mini_close\0";
const FALLBACK_BOX_ART_SCALE: f32 = 1.7;
const FALLBACK_BOX_MARKUP: &[u8] = b"{font=flash_large}{align=2}{color=4294967295}M\0";
const EMPTY_MARKUP: &[u8] = b"\0";
const PREV_MARKUP: &[u8] = b"{font=dinpro_18_med}{align=2}{color=4294967295}PREV\0";
const NEXT_MARKUP: &[u8] = b"{font=dinpro_18_med}{align=2}{color=4294967295}NEXT\0";
const CLOSE_MARKUP: &[u8] = b"{font=flash_large}{align=2}{color=4294967295}X\0";
const STATUS_MARKUP: &[u8] = b"{font=dinpro_16_med}{align=2}{color=4294967295} \0";
const PANEL_MARKUP: &[u8] = b"{font=dinpro_16_med}{align=0}{max=820} \0";

// Above the legacy editor's panels (stage 60) and below the native cursor body (stage 0x45).
const STAGE_PANEL: i32 = 0x41;
const STAGE_CONTROL: i32 = 0x42;

const CLOSED: u32 = 0;
const OPENING: u32 = 1;
const OPEN: u32 = 2;
const CLOSING: u32 = 3;

static ELEMENTS_READY: AtomicBool = AtomicBool::new(false);
static BOX: AtomicUsize = AtomicUsize::new(0);
static PANEL: AtomicUsize = AtomicUsize::new(0);
static PREV: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
static CLOSE: AtomicUsize = AtomicUsize::new(0);
static STATUS: AtomicUsize = AtomicUsize::new(0);
static SLIDE_STATE: AtomicU32 = AtomicU32::new(CLOSED);
static SLIDE_PROGRESS: AtomicU32 = AtomicU32::new(0);
static SLIDE_LOGGED: AtomicBool = AtomicBool::new(false);
static TICK_COUNT: AtomicU64 = AtomicU64::new(0);
static PAGE_INDEX: AtomicUsize = AtomicUsize::new(0);
static PAGE_TURNS: AtomicU32 = AtomicU32::new(0);
static LAST_CLICK_MS: AtomicU64 = AtomicU64::new(0);
static PANIC: AtomicBool = AtomicBool::new(false);
static PAGES: Mutex<Vec<Page>> = Mutex::new(Vec::new());
static TITLE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn reload_pages() {
    let data = pages::load();
    *PAGES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = data.pages;
    *TITLE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = data.title;
}

fn page_count() -> usize {
    PAGES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len()
}

/// Rebuilds or reuses the manual elements after the extended editor GUI was built.
pub(crate) fn on_editor_gui() {
    if catch_unwind(AssertUnwindSafe(editor_gui)).is_err() && !PANIC.swap(true, Ordering::Relaxed) {
        log::error!("hf_extended_editor: manual on_editor_gui panicked");
    }
}

fn editor_gui() {
    let root = engine::world_root();
    log::info!("hf_extended_editor: editor GUI built, world root={root:#x}");
    reload_pages();
    if ELEMENTS_READY.load(Ordering::Relaxed) {
        let found = engine::find(BOX_NAME);
        let cached = BOX.load(Ordering::Relaxed);
        let live = found != 0
            && found == cached
            && engine::state(found).unwrap_or(0) != 0
            && mem::pointer(found + engine::BODY_MASTER_TARGET) == root;
        if live {
            engine::show(found);
            log::info!("hf_extended_editor: reused EXED_MANUAL_BOX {found:#x}");
            return;
        }
        log::info!("hf_extended_editor: old EXED_MANUAL_* elements gone; rebuilding");
        clear_elements();
    }
    if root == 0 {
        log::error!("hf_extended_editor: world root null; not building manual elements");
        return;
    }
    build_elements();
}

/// Per-frame slide update, called from the editor label-pass entry hook.
pub(crate) fn tick() {
    if catch_unwind(AssertUnwindSafe(tick_inner)).is_err() && !PANIC.swap(true, Ordering::Relaxed) {
        log::error!("hf_extended_editor: manual tick panicked");
    }
}

fn tick_inner() {
    let frame = TICK_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if !ELEMENTS_READY.load(Ordering::Relaxed) {
        return;
    }
    let box_gui = BOX.load(Ordering::Relaxed);
    if box_gui == 0 || engine::find(BOX_NAME) != box_gui {
        log::info!("hf_extended_editor: EXED_MANUAL_* elements gone; clearing cached handles");
        clear_elements();
        return;
    }
    step_slide(frame);
}

fn build_elements() {
    if ELEMENTS_READY.load(Ordering::Relaxed) || engine::world_root() == 0 {
        return;
    }

    let button_extent = engine::animation_extent(engine::animation(BUTTON_ANIMATION_NAME));
    let (box_art, box_scale, box_markup, box_size): (&[u8], f32, &[u8], (f32, f32)) =
        match button_extent {
            Some((width, height)) => (BUTTON_ANIMATION, 1.0, EMPTY_MARKUP, (width, height)),
            None => {
                log::warn!(
                    "hf_extended_editor: missing animation '{BUTTON_ANIMATION_NAME}'; using the fallback manual icon"
                );
                (
                    FALLBACK_BOX_ART,
                    FALLBACK_BOX_ART_SCALE,
                    FALLBACK_BOX_MARKUP,
                    FALLBACK_BOX_SIZE,
                )
            }
        };
    let box_pos = (
        SCREEN_HALF_W - BOX_RIGHT_MARGIN - box_size.0 * 0.5,
        SCREEN_HALF_H - BOX_BOTTOM_MARGIN - box_size.1 * 0.5,
    );
    let box_gui = unsafe {
        engine::build_root(&RootSpec {
            name: BOX_NAME,
            markup: box_markup,
            width: box_size.0,
            height: box_size.1,
            position: box_pos,
            stage: STAGE_PANEL,
            font: FONT_FLASH,
            scale: 1.0,
            background: Some(box_art),
            sprite_scale: box_scale,
            focusable: true,
            clickable: true,
        })
    };
    if let Some(gui) = box_gui {
        BOX.store(gui, Ordering::Relaxed);
        log::info!("hf_extended_editor: built EXED_MANUAL_BOX {gui:#x}");
    }

    let panel_has_background = engine::animation(PANEL_BG_ANIMATION_NAME) != 0;
    if !panel_has_background {
        log::warn!(
            "hf_extended_editor: missing animation '{PANEL_BG_ANIMATION_NAME}'; manual panel will have no background"
        );
    }
    let panel = unsafe {
        engine::build_root(&RootSpec {
            name: PANEL_NAME,
            markup: PANEL_MARKUP,
            width: PANEL_SIZE.0,
            height: PANEL_SIZE.1,
            position: (PANEL_BASE.0 - SLIDE_DISTANCE, PANEL_BASE.1),
            stage: STAGE_PANEL,
            font: FONT_DINPRO,
            scale: 1.0,
            background: panel_has_background.then_some(PANEL_BG_ANIMATION),
            sprite_scale: 1.0,
            focusable: false,
            clickable: false,
        })
    };
    if let Some(gui) = panel {
        PANEL.store(gui, Ordering::Relaxed);
        log::info!("hf_extended_editor: built EXED_MANUAL_PANEL {gui:#x}");
    }

    let prev = unsafe {
        engine::build_root(&RootSpec {
            name: PREV_NAME,
            markup: PREV_MARKUP,
            width: PREV_SIZE.0,
            height: PREV_SIZE.1,
            position: (
                PANEL_BASE.0 - SLIDE_DISTANCE + PREV_OFFSET.0,
                PANEL_BASE.1 + PREV_OFFSET.1,
            ),
            stage: STAGE_CONTROL,
            font: FONT_BUTTON,
            scale: 1.0,
            background: None,
            sprite_scale: 1.0,
            focusable: true,
            clickable: true,
        })
    };
    if let Some(gui) = prev {
        PREV.store(gui, Ordering::Relaxed);
    }

    let next = unsafe {
        engine::build_root(&RootSpec {
            name: NEXT_NAME,
            markup: NEXT_MARKUP,
            width: NEXT_SIZE.0,
            height: NEXT_SIZE.1,
            position: (
                PANEL_BASE.0 - SLIDE_DISTANCE + NEXT_OFFSET.0,
                PANEL_BASE.1 + NEXT_OFFSET.1,
            ),
            stage: STAGE_CONTROL,
            font: FONT_BUTTON,
            scale: 1.0,
            background: None,
            sprite_scale: 1.0,
            focusable: true,
            clickable: true,
        })
    };
    if let Some(gui) = next {
        NEXT.store(gui, Ordering::Relaxed);
    }

    let close = unsafe {
        engine::build_root(&RootSpec {
            name: CLOSE_NAME,
            markup: CLOSE_MARKUP,
            width: CLOSE_SIZE.0,
            height: CLOSE_SIZE.1,
            position: (
                PANEL_BASE.0 - SLIDE_DISTANCE + CLOSE_OFFSET.0,
                PANEL_BASE.1 + CLOSE_OFFSET.1,
            ),
            stage: STAGE_CONTROL,
            font: FONT_FLASH,
            scale: 1.0,
            background: None,
            sprite_scale: 1.0,
            focusable: true,
            clickable: true,
        })
    };
    if let Some(gui) = close {
        CLOSE.store(gui, Ordering::Relaxed);
    }

    let status = unsafe {
        engine::build_root(&RootSpec {
            name: STATUS_NAME,
            markup: STATUS_MARKUP,
            width: STATUS_SIZE.0,
            height: STATUS_SIZE.1,
            position: (
                PANEL_BASE.0 - SLIDE_DISTANCE + STATUS_OFFSET.0,
                PANEL_BASE.1 + STATUS_OFFSET.1,
            ),
            stage: STAGE_CONTROL,
            font: FONT_DINPRO,
            scale: 1.0,
            background: None,
            sprite_scale: 1.0,
            focusable: false,
            clickable: false,
        })
    };
    if let Some(gui) = status {
        STATUS.store(gui, Ordering::Relaxed);
    }

    if BOX.load(Ordering::Relaxed) == 0 || PANEL.load(Ordering::Relaxed) == 0 {
        log::error!("hf_extended_editor: manual box or panel build failed");
        clear_elements();
        return;
    }

    for element in [
        PANEL.load(Ordering::Relaxed),
        PREV.load(Ordering::Relaxed),
        NEXT.load(Ordering::Relaxed),
        CLOSE.load(Ordering::Relaxed),
        STATUS.load(Ordering::Relaxed),
    ] {
        if element != 0 {
            engine::hide(element);
        }
    }
    SLIDE_STATE.store(CLOSED, Ordering::Relaxed);
    SLIDE_PROGRESS.store(0, Ordering::Relaxed);
    SLIDE_LOGGED.store(false, Ordering::Relaxed);
    ELEMENTS_READY.store(true, Ordering::Relaxed);
    apply_page(PAGE_INDEX.load(Ordering::Relaxed));
    log::info!(
        "hf_extended_editor: manual elements ready ({} page(s) available)",
        page_count()
    );
}

fn clear_elements() {
    BOX.store(0, Ordering::Relaxed);
    PANEL.store(0, Ordering::Relaxed);
    PREV.store(0, Ordering::Relaxed);
    NEXT.store(0, Ordering::Relaxed);
    CLOSE.store(0, Ordering::Relaxed);
    STATUS.store(0, Ordering::Relaxed);
    SLIDE_STATE.store(CLOSED, Ordering::Relaxed);
    SLIDE_PROGRESS.store(0, Ordering::Relaxed);
    SLIDE_LOGGED.store(false, Ordering::Relaxed);
    ELEMENTS_READY.store(false, Ordering::Relaxed);
}

fn random_index(length: usize) -> usize {
    if length <= 1 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(nanos);
    hasher.write_u64(TICK_COUNT.load(Ordering::Relaxed));
    hasher.write_usize(PAGE_INDEX.load(Ordering::Relaxed));
    (hasher.finish() as usize) % length
}

fn apply_page(index: usize) {
    let (markup, total) = {
        let pages = PAGES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if pages.is_empty() {
            return;
        }
        let index = index % pages.len();
        PAGE_INDEX.store(index, Ordering::Relaxed);
        (pages[index].markup.clone(), pages.len())
    };
    let index = PAGE_INDEX.load(Ordering::Relaxed);

    let panel_gui = PANEL.load(Ordering::Relaxed);
    if panel_gui != 0 {
        let mut markup = markup;
        if markup.is_empty() {
            markup.push(b' ');
        }
        markup.push(0);
        clear_glossary_children(panel_gui);
        // SAFETY: panel_gui is a live manual element on the game thread.
        unsafe { engine::layout_markup(panel_gui, &markup) };
        raise_glossary_children(panel_gui);
        apply_page_background(panel_gui);
    }

    let status_gui = STATUS.load(Ordering::Relaxed);
    if status_gui != 0 {
        let title = TITLE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut markup = b"{font=dinpro_16_med}{align=2}{color=4294967295}".to_vec();
        if !title.is_empty() {
            markup.extend_from_slice(&title);
            markup.extend_from_slice(b"  ");
        }
        markup.extend_from_slice(format!("{}/{}", index + 1, total).as_bytes());
        markup.push(0);
        // SAFETY: status_gui is a live manual element on the game thread.
        unsafe { engine::layout_markup(status_gui, &markup) };
    }

    log::info!("hf_extended_editor: manual page {}/{}", index + 1, total);
}

const GLOSSARY_NAME: &[u8] = b"GL_GLOSSARY\0";

/// Re-laying out the panel rich label does not destroy the previous page's `GL_GLOSSARY` child
/// elements, so blue link words from earlier pages stayed on screen. Kill the manual panel's old
/// glossary children through the native body-kill slot before laying out the new page.
fn clear_glossary_children(panel_gui: usize) {
    for child in engine::children(panel_gui) {
        if !engine::name_is(child, GLOSSARY_NAME) || engine::state(child).unwrap_or(0) == 0 {
            continue;
        }
        let vtable = mem::pointer(child);
        let kill_address = if vtable == 0 {
            0
        } else {
            mem::pointer(vtable + 0x48)
        };
        if kill_address == 0 {
            continue;
        }
        let kill: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(kill_address) };
        // SAFETY: child is a live attached GUI node on the game thread; vtable+0x48 is Body_Kill.
        unsafe { kill(child as *mut u8) };
        log::info!("hf_extended_editor: manual cleared stale GL_GLOSSARY child {child:#x}");
    }
}

/// `Gui_LayoutText` creates `GL_GLOSSARY` child elements from `{glossary=...}` markup with the
/// default low stage, so the panel's own stage (above the editor panels) draws its opaque body over
/// them. Raise only those manual-panel children just above their parent; vanilla dialogue elements
/// and their glossary links are left untouched.
fn raise_glossary_children(panel_gui: usize) {
    let panel_stage = mem::i32_or(panel_gui + engine::BODY_STAGE, STAGE_PANEL);
    let target_stage = panel_stage + 1;
    for child in engine::children(panel_gui) {
        if !engine::name_is(child, GLOSSARY_NAME) || engine::state(child).unwrap_or(0) == 0 {
            continue;
        }
        let old_stage = mem::i32_or(child + engine::BODY_STAGE, 0);
        // SAFETY: child is a live GUI node attached to the manual panel on the game thread.
        unsafe {
            mem::write::<i32>(child + engine::BODY_STAGE, target_stage);
            mem::write::<f32>(child + engine::BODY_OPACITY, 1.0);
            mem::write::<f32>(child + engine::BODY_COMPUTED_OPACITY, 1.0);
        }
        engine::show(child);
        log::info!(
            "hf_extended_editor: manual GL_GLOSSARY child {child:#x} stage {old_stage} -> {target_stage}"
        );
    }
}

fn apply_page_background(panel_gui: usize) {
    let anim = engine::animation(PANEL_BG_ANIMATION_NAME);
    if anim == 0 {
        return;
    }
    let scale = engine::animation_extent(anim)
        .map(|(width, height)| (PANEL_SIZE.0 / width).min(PANEL_SIZE.1 / height))
        .unwrap_or(1.0);
    if engine::set_background_animation(panel_gui, PANEL_BG_ANIMATION_NAME, scale) {
        log::info!(
            "hf_extended_editor: manual page background '{PANEL_BG_ANIMATION_NAME}' (scale {scale:.3})"
        );
    } else {
        log::warn!(
            "hf_extended_editor: could not switch panel background to '{PANEL_BG_ANIMATION_NAME}'"
        );
    }
}

fn place_panel_children(x: f32, y: f32) {
    let elements = [
        (PREV.load(Ordering::Relaxed), PREV_OFFSET),
        (NEXT.load(Ordering::Relaxed), NEXT_OFFSET),
        (CLOSE.load(Ordering::Relaxed), CLOSE_OFFSET),
        (STATUS.load(Ordering::Relaxed), STATUS_OFFSET),
    ];
    for (element, offset) in elements {
        if element != 0 {
            engine::place(element, x + offset.0, y + offset.1);
        }
    }
}

fn step_slide(frame: u64) {
    let panel = PANEL.load(Ordering::Relaxed);
    if panel == 0
        || engine::state(panel) == Some(0) && SLIDE_STATE.load(Ordering::Relaxed) == CLOSED
    {
        return;
    }

    let mut state = SLIDE_STATE.load(Ordering::Relaxed);
    let mut progress = SLIDE_PROGRESS.load(Ordering::Relaxed) as f32 / 1_000_000.0;
    let old_progress = progress;

    match state {
        OPENING => {
            progress += SLIDE_STEP;
            if progress >= 1.0 {
                progress = 1.0;
                state = OPEN;
                SLIDE_STATE.store(state, Ordering::Relaxed);
                log::info!("hf_extended_editor: manual slide OPEN complete at frame {frame}");
                if !SLIDE_LOGGED.swap(true, Ordering::Relaxed) {
                    log::info!(
                        "hf_extended_editor: manual panel-open pos=({:.1},{:.1}) label={}",
                        mem::f32_or(panel + engine::BODY_POSITION_X, 0.0),
                        mem::f32_or(panel + engine::BODY_POSITION_Y, 0.0),
                        engine::label_summary(panel)
                    );
                }
            }
        }
        CLOSING => {
            progress -= SLIDE_STEP;
            if progress <= 0.0 {
                progress = 0.0;
                state = CLOSED;
                SLIDE_STATE.store(state, Ordering::Relaxed);
                for element in [
                    panel,
                    PREV.load(Ordering::Relaxed),
                    NEXT.load(Ordering::Relaxed),
                    CLOSE.load(Ordering::Relaxed),
                    STATUS.load(Ordering::Relaxed),
                ] {
                    engine::hide(element);
                }
                log::info!("hf_extended_editor: manual slide CLOSED at frame {frame}");
            }
        }
        OPEN => {}
        _ => return,
    }

    if progress != old_progress || state == CLOSED {
        SLIDE_PROGRESS.store((progress * 1_000_000.0).round() as u32, Ordering::Relaxed);
        let x = PANEL_BASE.0 - SLIDE_DISTANCE * (1.0 - progress);
        engine::place(panel, x, PANEL_BASE.1);
        place_panel_children(x, PANEL_BASE.1);
    }
}

/// Handles a `ClickFunc` hit on one of the manual elements; `true` means consumed.
pub(crate) fn handle_click(element: usize, button: u32) -> bool {
    if element == 0 {
        return false;
    }
    if engine::name_is(element, BOX_NAME) {
        if button == 1 && debounced() {
            toggle_panel();
        }
        return true;
    }
    if engine::name_is(element, PREV_NAME) {
        if button == 1 && debounced() {
            turn_page(-1);
        }
        return true;
    }
    if engine::name_is(element, NEXT_NAME) {
        if button == 1 && debounced() {
            turn_page(1);
        }
        return true;
    }
    if engine::name_is(element, CLOSE_NAME) {
        if button == 1 && debounced() {
            close_panel();
        }
        return true;
    }
    false
}

fn debounced() -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let last = LAST_CLICK_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 150 {
        return false;
    }
    LAST_CLICK_MS.store(now, Ordering::Relaxed);
    true
}

fn turn_page(delta: i32) {
    let total = page_count() as i64;
    if total <= 1 {
        return;
    }
    let current = PAGE_INDEX.load(Ordering::Relaxed) as i64;
    let next = (current + i64::from(delta)).rem_euclid(total) as usize;
    let turns = PAGE_TURNS.fetch_add(1, Ordering::Relaxed) + 1;
    log::info!(
        "hf_extended_editor: manual turn #{turns} delta={delta} -> page {}",
        next + 1
    );
    apply_page(next);
}

fn toggle_panel() {
    let state = SLIDE_STATE.load(Ordering::Relaxed);
    if state == CLOSED || state == CLOSING {
        open_panel();
    } else {
        close_panel();
    }
}

fn open_panel() {
    let panel = PANEL.load(Ordering::Relaxed);
    if panel == 0 {
        log::warn!("hf_extended_editor: manual open requested but panel was not built");
        return;
    }
    let progress = SLIDE_PROGRESS.load(Ordering::Relaxed) as f32 / 1_000_000.0;
    SLIDE_STATE.store(OPENING, Ordering::Relaxed);
    for element in [
        panel,
        PREV.load(Ordering::Relaxed),
        NEXT.load(Ordering::Relaxed),
        CLOSE.load(Ordering::Relaxed),
        STATUS.load(Ordering::Relaxed),
    ] {
        if element != 0 {
            engine::show(element);
        }
    }
    apply_page(PAGE_INDEX.load(Ordering::Relaxed));
    let x = PANEL_BASE.0 - SLIDE_DISTANCE * (1.0 - progress);
    engine::place(panel, x, PANEL_BASE.1);
    place_panel_children(x, PANEL_BASE.1);
    log::info!(
        "hf_extended_editor: manual open from progress={progress:.3} x={x:.1} (step {SLIDE_STEP:.4}/tick)"
    );
}

fn close_panel() {
    let state = SLIDE_STATE.load(Ordering::Relaxed);
    if state == CLOSED {
        return;
    }
    if state != CLOSING {
        SLIDE_STATE.store(CLOSING, Ordering::Relaxed);
        log::info!("hf_extended_editor: manual closing panel");
    }
}
