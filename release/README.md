# HighFleet Extended Editor Fix

Adds an **Extended Editor** button to the main menu, returns to title via
**Back to Menu** or **Escape**, and uses the game's native clone path for
Shift-click copying. Credits and ordinary Shipworks keep their own buttons.

**HighFleet Steam 1.163 only · Requires [Modloader v4.2.0-preview.1](https://github.com/logdot/Highfleet-Modloader/releases/tag/v4.2.0-preview.1)**

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/mxtrnhf/highfleet-ext-edit-fix/issues)

## Install

1. Close the game and install Modloader.
2. Copy `Modloader/mods/hf_extended_editor.dll` into the game's `Modloader/mods/`.
   Keep only one editor DLL active.
3. Install the separate `hf_media_loader` DLL into `Modloader/mods/` (from the
   `hf_media_loader` repository) so the shared `Modloader/assets/` `.res` files are
   included in `Media/media.res`.
4. Copy `Modloader/assets/` (all locale files, artwork and `.res` manifests) into the
   game's `Modloader/assets/`. If upgrading from the old layout, remove
   `Modloader/ext_ed/` and any old `Include Modloader/ext_ed/...` line from `Media/media.res`.
5. On the first launch after adding or changing any `.res` file under `Modloader/assets/`,
   `hf_media_loader` backs up `Media/media.res` to `media.res.before-assets`, appends the
   missing `Include` lines and intentionally freezes the game until you close it. Launch
   again to play with the new media.

In Extended Editor, select one part and edit **OL Price** in its properties.
Press **Enter** to save to `Libraries/OL.seria`, or **Escape** to cancel.
This price applies to the entire part type. If a save fails, check the
Modloader log.

This DLL also includes the merged `hf_multi_joint` v1.1.0 fixes, so a hull block can carry several
gimballed parts (engines, guns, legs) and every attached part counts as connected to the power
grid; a generator outside a ferma also supplies the ship.
Add extra joint slots (`m_type=2003` on small blocks, `2019` on 4x4 blocks) to the block's
`m_slots` in `Libraries/parts.seria` as before.
Remove or disable the separate `hf_multi_joint.dll` when installing this mod; both patches are
always on and need no config file.

## COUPLINGS tab tools

The COUPLINGS tab now shows the selected coupling's 0-based index and editable local X/Y coordinate fields below the native controls.
Select a coupling pin, edit X or Y and press Enter to move it to that body-local position; dragging a coupling pin now persists through leaving/re-entering COUPLINGS and saving.
The **ADD COUPLING** button creates a blank coupling at the part origin (local `0, 0`) with all 12 type bits off and master/slave both enabled (the vanilla wildcard state); enable type bits with the existing `1..12`, `M` and `S` buttons afterwards.

## Plug-n-play part modules

Part module merging is performed by the separate `hf_media_loader` DLL; keep it active for modules to be merged.
Drop a `.seria` file under `Modloader/assets/modules/` (subfolders are scanned) containing a `Body` cut-out from `parts.seria` and/or a `Stats` cut-out from `OL.seria`; full library exports work too.
At the next launch the module blocks are written into the on-disk `Libraries/parts.seria` and `Libraries/OL.seria` files (not a runtime-only overlay) before the game loads them.
Existing OIDs always win; invalid/unterminated module files and blocks without `m_oid` are logged and skipped, duplicate module OIDs are ignored, and every merge backs up both libraries to `.exted_modules.bak` before the atomic write.
Injected OIDs are tracked in `Modloader/assets/.exted_modules_manifest.tsv`; deleting a module file and launching again removes its injected entries, and relaunching unchanged is a no-op with no duplicates.
Check the Modloader log for the merged/removed/skipped OID list.

## Credits

Built on logdot's [Highfleet-Modloader](https://github.com/logdot/Highfleet-Modloader),
[patchy-rs](https://github.com/logdot/patchy-rs), and
[highfleet-rs](https://github.com/logdot/highfleet-rs).
Manual GUI code is adapted from `hf_manual` (MIT, Copyright (c) 2026 Duumvir-hf); see `LICENSE.hf_manual`.
Multi-joint fixes are merged from `hf_multi_joint` v1.1.0 (MIT, Copyright (c) 2026 Duumvir-hf).


## Simulated battle

The new **SIMULATE BATTLE** button in MAIN TOOLS starts the native extended-editor ESC town flow on the real Profile 1 save while loaded ships remain in the editor world.
Before triggering, `Saves/Profile_1/profile.seria` is backed up to `Saves/Profile_1/profile.seria.hf_exted_bak`; the backup is restored and removed when you leave the town, return to the title menu, or on the next launch if the game was closed during the battle.
Loaded ships can fall into the first town scene and be driven by the normal physics/AI; note that the town scene camera still uses the game's native ground-height behaviour.
