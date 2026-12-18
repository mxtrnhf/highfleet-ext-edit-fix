//! Merged `hf_multi_joint` v1.1.0: several gimballed parts (joint bodies) on one hull block.
//!
//! Vanilla gives every hull block one slot that accepts a joint body (engine, gun or leg), and
//! rejects a second one for two independent reasons:
//!
//! * `Body_IsMountedOrPaired` (`0x1402dd230`) reports a free joint slot as taken as soon as any
//!   other slot of the same class on the same host is occupied, so the first gimballed part
//!   consumes every further joint slot of the block. The entry detour answers for the slot it was
//!   given and keeps only the cross-class rules: a joint body still blocks the block's rigid
//!   interior slots, and a rigid interior part still blocks its joint slots.
//! * The power pass in `Creature_CalculateStats` marks a part as power-grid-connected only when
//!   the slot walk reaches it. A second joint body (or an outside generator) is missed, so it
//!   never draws power. The in-place edit `0x140080086` marks every attached part as connected.
//!
//! `hf_extended_editor` only runs on Steam 1.163, so the 1.163 addresses and slot offsets are
//! hardcoded here; `hf_multi_joint`'s 1.151 target is not carried over.

use patchy::{PatchSession, Trampoline};

use crate::mem;

const IMAGE_BASE: usize = 0x1_4000_0000;
const _: () = assert!(IMAGE_BASE == 0x140000000);

/// `Body_IsMountedOrPaired` entry (RVA `0x2dd230` in the 1.163 image).
pub(crate) const MOUNT_SITE: usize = 0x1_402d_d230;
/// First 11 bytes of `Body_IsMountedOrPaired`, identical in 1.163/1.151:
/// `CMP qword ptr [RCX + 0x58], 0` / `JNZ +0x9c`.
const MOUNT_PROBE: [u8; 11] = [
    0x48, 0x83, 0x79, 0x58, 0x00, 0x0f, 0x85, 0x9c, 0x00, 0x00, 0x00,
];
/// The first instruction of the function, which the entry detour replaces.
const MOUNT_STOLEN: [u8; 5] = [0x48, 0x83, 0x79, 0x58, 0x00];
/// `m_slots` begin offset inside the operand of `MOV RAX, [R8 + offset]` at entry + 41.
const SLOTS_BEGIN_1163: [u8; 4] = [0x50, 0x03, 0x00, 0x00];

/// `Creature_CalculateStats` power-connection reset (`MOV byte ptr [RBX + 0x814], 0`), 1.163.
pub(crate) const POWER_SITE: usize = 0x1_4008_0086;
pub(crate) const POWER_VANILLA: [u8; 7] = [0xc6, 0x83, 0x14, 0x08, 0x00, 0x00, 0x00];
pub(crate) const POWER_PATCHED: [u8; 7] = [0xc6, 0x83, 0x14, 0x08, 0x00, 0x00, 0x01];

/// Slot fields (identical in 1.163/1.151).
const OCCUPANT: usize = 0x58;
const MASTER: usize = 0x70;
const MASK: usize = 0xb8;
/// `Body::m_slots` begin in 1.163.
const SLOTS_BEGIN: usize = 0x350;

/// True when an occupied `sibling_mask` slot on the same host must block a free `self_mask` slot.
///
/// Only the cross-class case blocks; same-class occupancy is allowed.
pub(crate) fn blocks(self_mask: u64, sibling_mask: u64) -> bool {
    if self_mask & 0x40 == 0 {
        return false;
    }

    if self_mask & 0x180 != 0 {
        // Joint slot: a rigid interior part blocks it, another joint does not.
        sibling_mask & 0x40 != 0 && sibling_mask & 0x180 == 0
    } else {
        // Rigid interior slot: a joint part blocks it.
        sibling_mask & 0x180 != 0
    }
}

/// The hooked `Body_IsMountedOrPaired(slot)`.
extern "C" fn is_mounted_or_paired(slot: *const u8) -> u8 {
    std::panic::catch_unwind(|| {
        // SAFETY: the game passes a live Slot; the callback only reads its fields and the host's
        // slot vector, matching the vanilla function.
        unsafe { answer(slot) }
    })
    .unwrap_or(0)
}

unsafe fn answer(slot: *const u8) -> u8 {
    if slot.is_null() {
        return 0;
    }

    // SAFETY: a live slot; the field offsets are the Slot layout of 1.163.
    if unsafe { read_usize(slot.add(OCCUPANT)) } != 0 {
        return 1;
    }

    // SAFETY: same slot.
    let mask = unsafe { read_u64(slot.add(MASK)) };
    if mask & 0x40 == 0 {
        return 0;
    }

    // SAFETY: same slot.
    let host = unsafe { read_usize(slot.add(MASTER)) };
    if host == 0 {
        return 0;
    }

    // SAFETY: the host is a live Body; the vector header is two pointers.
    let begin = unsafe { read_usize((host as *const u8).add(SLOTS_BEGIN)) };
    let end = unsafe { read_usize((host as *const u8).add(SLOTS_BEGIN + 8)) };
    if begin == 0 || end < begin {
        return 0;
    }

    let count = (end - begin) / 8;
    if count > 4096 {
        // A plausible ship has at most a few dozen slots; refuse a corrupt vector.
        return 0;
    }

    for index in 0..count {
        // SAFETY: the vector was created by the game and the index is inside it.
        let sibling = unsafe { read_usize((begin as *const u8).add(index * 8)) };
        if sibling == 0 {
            continue;
        }
        // SAFETY: sibling is a live Slot pointer from the host's own vector.
        if unsafe { read_usize((sibling as *const u8).add(OCCUPANT)) } == 0 {
            continue;
        }
        // SAFETY: same sibling.
        let sibling_mask = unsafe { read_u64((sibling as *const u8).add(MASK)) };
        if blocks(mask, sibling_mask) {
            return 1;
        }
    }

    0
}

unsafe fn read_usize(address: *const u8) -> usize {
    // SAFETY: the caller guarantees the address is readable; the reads are deliberately unaligned.
    unsafe { std::ptr::read_unaligned(address as *const usize) }
}

unsafe fn read_u64(address: *const u8) -> u64 {
    // SAFETY: the caller guarantees the address is readable.
    unsafe { std::ptr::read_unaligned(address as *const u64) }
}

/// Stages the two merged multi-joint edits into `patches`, checking the vanilla bytes first.
///
/// The mount site becoming `Body_IsMountedOrPaired`'s replacement and the power site's immediate
/// byte are each skipped with a descriptive log line when another mod already changed them.
pub(crate) fn install(patches: &mut PatchSession) {
    install_mount(patches);
    install_power(patches);
}

fn install_mount(patches: &mut PatchSession) {
    let readable_len = MOUNT_PROBE.len() + 41 + SLOTS_BEGIN_1163.len();
    if !mem::readable(MOUNT_SITE, readable_len) {
        log::error!(
            "hf_extended_editor: multi-joint mount site {MOUNT_SITE:#x} is not readable; mount fix skipped"
        );
        return;
    }
    // SAFETY: the range was just proved readable for the probe length.
    let probe = unsafe { std::slice::from_raw_parts(MOUNT_SITE as *const u8, MOUNT_PROBE.len()) };
    if probe != MOUNT_PROBE {
        log::error!(
            "hf_extended_editor: multi-joint mount site {MOUNT_SITE:#x} bytes {probe:02x?} differ from the recorded 1.163 build; mount fix skipped"
        );
        return;
    }
    // SAFETY: the same readable range, at entry + 41.
    let slot_offset = unsafe {
        std::slice::from_raw_parts((MOUNT_SITE + 41) as *const u8, SLOTS_BEGIN_1163.len())
    };
    if slot_offset != SLOTS_BEGIN_1163 {
        log::error!(
            "hf_extended_editor: multi-joint mount site {MOUNT_SITE:#x} slot offset bytes {slot_offset:02x?} differ; mount fix skipped"
        );
        return;
    }

    // A function entry has RSP 8 mod 16, so SUB RSP,8 around the callback call is required.
    // The callback returns the bool in AL, which is the game's return value; the stolen CMP is
    // replaced rather than replayed.
    let staged = unsafe {
        patches.detour_trampoline(MOUNT_SITE, MOUNT_STOLEN.len(), |_site| {
            let mut code = Trampoline::new();
            code.bytes(&[0x48, 0x83, 0xec, 0x08]); // SUB RSP, 8
            code.absolute_call(is_mounted_or_paired as *const ());
            code.bytes(&[0x48, 0x83, 0xc4, 0x08]); // ADD RSP, 8
            code.bytes(&[0xc3]); // RET
            Ok(code)
        })
    };
    match staged {
        Ok(_) => log::info!(
            "hf_extended_editor: multi-joint mount hook installed at {MOUNT_SITE:#x}: each joint slot is judged on its own; rigid interior slots still exclude joint bodies and vice versa"
        ),
        Err(error) => log::error!("hf_extended_editor: multi-joint mount hook failed: {error}"),
    }
}

fn install_power(patches: &mut PatchSession) {
    if !mem::readable(POWER_SITE, POWER_VANILLA.len()) {
        log::error!(
            "hf_extended_editor: multi-joint power site {POWER_SITE:#x} is not readable; power fix skipped"
        );
        return;
    }
    // SAFETY: the range was just proved readable for the instruction length.
    let current =
        unsafe { std::slice::from_raw_parts(POWER_SITE as *const u8, POWER_VANILLA.len()) };
    if current == POWER_PATCHED {
        log::info!("hf_extended_editor: multi-joint power site {POWER_SITE:#x} already patched");
        return;
    }
    if current != POWER_VANILLA {
        log::error!(
            "hf_extended_editor: multi-joint power site {POWER_SITE:#x} bytes {current:02x?} differ from the recorded 1.163 build; power fix skipped"
        );
        return;
    }
    // SAFETY: the instruction bytes were verified above and POWER_PATCHED has the same length.
    let staged = unsafe {
        patches.overwrite_named(
            "hf_extended_editor multi_joint power",
            POWER_SITE,
            &POWER_PATCHED,
        )
    };
    match staged {
        Ok(_) => log::info!(
            "hf_extended_editor: multi-joint power fix applied at {POWER_SITE:#x}: every attached part counts as connected to the power grid"
        ),
        Err(error) => log::error!("hf_extended_editor: multi-joint power fix failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOINT_2003: u64 = 0x7d3;
    const JOINT_2019: u64 = 0x7e3;
    const RIGID_1097: u64 = 0x449;
    const RIGID_1609: u64 = 0x649;
    const RIGID_1105: u64 = 0x451;
    const RIGID_EDGE: u64 = 0x5;
    const LEG_282: u64 = 0x11a;

    #[test]
    fn one_joint_does_not_block_another() {
        assert!(!blocks(JOINT_2003, JOINT_2003));
        assert!(!blocks(JOINT_2003, JOINT_2019));
        assert!(!blocks(JOINT_2019, JOINT_2003));
    }

    #[test]
    fn a_joint_blocks_the_rigid_interior_slots() {
        assert!(blocks(JOINT_2003, RIGID_1097));
        assert!(blocks(JOINT_2003, RIGID_1609));
        assert!(blocks(JOINT_2003, RIGID_1105));
    }

    #[test]
    fn a_rigid_interior_part_blocks_the_joint_slots() {
        assert!(blocks(RIGID_1097, JOINT_2003));
        assert!(blocks(RIGID_1609, JOINT_2003));
        assert!(blocks(RIGID_1105, JOINT_2019));
    }

    #[test]
    fn rigid_interior_slots_do_not_block_each_other() {
        assert!(!blocks(RIGID_1097, RIGID_1097));
        assert!(!blocks(RIGID_1609, RIGID_1097));
        assert!(!blocks(RIGID_1105, RIGID_1609));
    }

    #[test]
    fn edge_slots_never_block_and_are_never_blocked() {
        for self_mask in [RIGID_EDGE, JOINT_2003, RIGID_1097] {
            assert!(!blocks(self_mask, RIGID_EDGE));
        }
        assert!(!blocks(RIGID_EDGE, JOINT_2003));
        assert!(!blocks(RIGID_EDGE, RIGID_1097));
    }

    #[test]
    fn a_leg_blocks_rigid_interior_slots_but_not_joint_slots() {
        assert!(blocks(RIGID_1609, LEG_282));
        assert!(!blocks(JOINT_2003, LEG_282));
    }

    #[test]
    fn the_masks_are_the_recorded_vanilla_ones() {
        assert_eq!(JOINT_2003 & 0x180, 0x180);
        assert_eq!(JOINT_2019 & 0x180, 0x180);
        assert_eq!(RIGID_1097 & 0x40, 0x40);
        assert_eq!(RIGID_1097 & 0x180, 0);
        assert_eq!(RIGID_1609 & 0x40, 0x40);
        assert_eq!(RIGID_1609 & 0x180, 0);
        assert_eq!(RIGID_EDGE & 0x40, 0);
    }

    #[test]
    fn the_1163_sites_and_bytes_are_the_recorded_ones() {
        assert_eq!(MOUNT_SITE, 0x1402dd230);
        assert_eq!(POWER_SITE, 0x140080086);
        assert_eq!(MOUNT_STOLEN, MOUNT_PROBE[..5]);
        assert_eq!(MOUNT_STOLEN, [0x48, 0x83, 0x79, 0x58, 0x00]);
        assert_eq!(SLOTS_BEGIN_1163, 0x350u32.to_le_bytes());
        assert_eq!(POWER_VANILLA.len(), POWER_PATCHED.len());
        assert_eq!(POWER_VANILLA[..6], POWER_PATCHED[..6]);
        assert_eq!(POWER_PATCHED[6], 1);
    }
}
