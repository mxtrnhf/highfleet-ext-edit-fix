//! Fix for the native EDIT -> SUB child-add coordinate bug.
//!
//! `Editor_HandleClickMode9` (`0x1400bbb10`) attaches `g_pHeldShipPart` to the first selected
//! part with `parent->vtable+0x50` (`Body::Add`, `0x140019ab0`), which converts the child's world
//! position/angle into the parent's local space, then switches to mode 4. It never releases the
//! held-part link (`g_pHeldShipPart` / the global link registry at `0x1403c0d80`), so later mouse
//! moves run `Body_PlaceAtScreenPoint` (`Body` vtable `+0x138`, `0x1400190d0`) on the new child and
//! overwrite its local `m_position` with cursor/world coordinates before the design is saved.
//!
//! Hook the 5-byte `MOV ECX,4` at `0x1400bbbc9`, immediately after `Body::Add` returns and
//! before the native `CALL Editor_SetMode(4)`, and release the held link exactly like a normal
//! editor drop (`DtorGlobal_LinkRegistry(0, 0)`). The child stays attached to its selected parent
//! with the parent-local position/angle produced by `Body::Add`.

use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::mem;

/// `MOV ECX, 4` after `CALL qword ptr [RAX + 0x50]` (`Body::Add`) in `Editor_HandleClickMode9`.
pub(crate) const POST_ATTACH_SITE: usize = 0x1_400b_bbc9;
pub(crate) const POST_ATTACH_STOLEN: [u8; 5] = [0xb9, 0x04, 0x00, 0x00, 0x00];

const HELD_PART_GLOBAL: usize = 0x1_403c_0d88;
const BODY_MASTER_TARGET: usize = 0x88;
const BODY_POSITION_X: usize = 0x128;
const BODY_POSITION_Y: usize = 0x12c;
const DTOR_GLOBAL_LINK_REGISTRY: usize = 0x1_4018_5e60;

/// Raw prelude for the post-attach detour: save all volatile GPRs, call the Rust callback, restore
/// them, then replay the stolen `MOV ECX,4`. At the site the editor stack is 16-aligned;
/// seven pushes (56 bytes) plus `SUB RSP,0x28` restores 16-alignment before the callback call.
pub(crate) fn post_attach_prelude(callback: usize) -> Vec<u8> {
    let mut code: Vec<u8> = vec![
        0x50, 0x51, 0x52, // push rax, rcx, rdx
        0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, // push r8..r11
        0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend_from_slice(&(callback as u64).to_le_bytes());
    code.extend_from_slice(&[
        0xff, 0xd0, // call rax
        0x48, 0x83, 0xc4, 0x28, // add rsp, 0x28
        0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, // pop r11..r8
        0x5a, 0x59, 0x58, // pop rdx, rcx, rax
    ]);
    code
}

/// Clears the native held-part link and link registry after the SUB child-add success path.
pub(crate) extern "C" fn release_held_after_child_add() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !crate::session_active() {
            return;
        }
        let held = mem::pointer(HELD_PART_GLOBAL);
        if held == 0 {
            return;
        }
        let master = mem::pointer(held + BODY_MASTER_TARGET);
        let x = mem::f32_or(held + BODY_POSITION_X, f32::NAN);
        let y = mem::f32_or(held + BODY_POSITION_Y, f32::NAN);
        let drop_held: extern "C" fn(usize, u8) =
            unsafe { std::mem::transmute(DTOR_GLOBAL_LINK_REGISTRY) };
        // SAFETY: game thread, inside Editor_HandleClickMode9 after Body::Add attached the child;
        // DtorGlobal_LinkRegistry(0, 0) is the same release call normal drops use.
        unsafe { drop_held(0, 0) };
        let after = mem::pointer(HELD_PART_GLOBAL);
        log::info!(
            "hf_extended_editor: SUB child-add released held part {held:#x} (master={master:#x}, local=({x:.2},{y:.2}), held_after={after:#x})"
        );
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stolen_mov_bytes_are_documented_site() {
        assert_eq!(POST_ATTACH_SITE, 0x1400bbbc9);
        assert_eq!(POST_ATTACH_STOLEN, [0xb9, 0x04, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn prelude_has_call_and_restore_shape() {
        let code = post_attach_prelude(0x1122_3344_5566_7788);
        assert!(code
            .windows(8)
            .any(|window| window == 0x1122_3344_5566_7788usize.to_le_bytes()));
        assert!(code.ends_with(&[0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]));
    }
}
