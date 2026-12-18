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
