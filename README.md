# HighFleet Extended Editor Fix

Adds an **Extended Editor** button to the main menu, returns to title via
**Back to Menu** or **Escape**, and uses the game's native clone path for
Shift-click copying. Credits and ordinary Shipworks keep their own buttons.

**HighFleet Steam 1.163 only · Requires [Modloader v4.2.0-preview.1](https://github.com/logdot/Highfleet-Modloader/releases/tag/v4.2.0-preview.1)**

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/mxtrnhf/highfleet-ext-edit-fix/issues)

## Install

1. Close the game and install Modloader.
2. Copy `hf_extended_editor` into `Modloader/mods/` under a versioned name. Keep only one
   version active.
3. Install the separate `hf_media_loader` DLL into `Modloader/mods/` (from its own
   `hf_media_loader` repository) so the shared `Modloader/assets/` `.res` files are
   included in `Media/media.res`.
4. Copy the `Modloader/assets/` folder (locale files, artwork and `.res` manifests) into
   the game's `Modloader/assets/`. If upgrading from the old layout, remove
   `Modloader/ext_ed/` and any old `Include Modloader/ext_ed/...` line from `Media/media.res`.
5. On the first launch after adding or changing any `.res` file under `Modloader/assets/`,
   `hf_media_loader` appends the missing `Include` lines to `Media/media.res` and intentionally
   freezes the game until you close it. Launch again to play with the new media.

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

The COUPLINGS tab now shows the selected coupling's 0-based index (`Coupling: index / count-1`, the same convention as GEOMETRY) and editable local X/Y coordinate fields below the native controls.
Select a coupling pin, edit X or Y and press Enter to move the coupling to that body-local position.
Dragging a coupling pin now persists its position too: the drag release is written back into the runtime `Slot` record before leaving or re-entering the COUPLINGS tab.
The **ADD COUPLING** button creates a blank coupling at the part origin (local `0, 0`) with all 12 type bits off and master/slave both enabled (the vanilla wildcard state).
Turn its type bits on with the existing `1..12`, `M` and `S` buttons after creating it.

## Plug-n-play part modules

Part module merging is handled by the separate `hf_media_loader` DLL (installed for the shared assets anyway); keep it active for modules to be processed.
Drop a `.seria` file under `Modloader/assets/modules/` (subfolders are scanned too) and its Body/Stats blocks are written into the on-disk `Libraries/parts.seria` and/or `Libraries/OL.seria` files at the next game launch, before the game loads its part libraries (it is not a runtime-only overlay).
A module file is just the cut-out of the part: copy a `Body` block from `parts.seria` (including its `m_children=15` line) and the matching `Stats` block from `OL.seria` (including its `m_stats=2051` line) into one `.seria` file; a full `parts.seria` or `OL.seria` export works too.
Every module file is validated first: bad braces, non-UTF-8 files and `Body`/`Stats` blocks without `m_oid` are logged and skipped without touching the libraries.
Existing OIDs always win, so vanilla parts and your earlier edits are never overwritten; duplicate module parts are ignored with a log warning.
The first merge backs up the previous library to `Libraries/parts.seria.exted_modules.bak` / `Libraries/OL.seria.exted_modules.bak` and writes through a synced temp file plus rename.
Injected OIDs are recorded in `Modloader/assets/.exted_modules_manifest.tsv`; delete the module file and launch again to remove exactly those injected entries (entries you added yourself are left alone).
Re-launching without changing modules is a no-op with no duplicate OIDs; the Modloader log lists every merged/removed/skipped OID.
Module merge happens at media-loader startup, even if the media loader also freezes for a `media.res` update.

## Development

```sh
cargo test --locked
cargo build --release --locked
```

This builds `target/x86_64-pc-windows-msvc/release/hf_extended_editor.dll`.
The shared `Modloader/assets` media loader lives in the separate `hf_media_loader` repository.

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
