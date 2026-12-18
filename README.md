# HighFleet Extended Editor Fix

Adds an **Extended Editor** button to the main menu, returns to title via
**Back to Menu** or **Escape**, and uses the game's native clone path for
Shift-click copying. Credits and ordinary Shipworks keep their own buttons.

**HighFleet Steam 1.163 only · Requires [Modloader v4.2.0-preview.1](https://github.com/logdot/Highfleet-Modloader/releases/tag/v4.2.0-preview.1)**

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/mxtrnhf/highfleet-ext-edit-fix/issues)

## Install

1. Close the game and install Modloader.
2. Copy both DLLs into `Modloader/mods/` under versioned names: `hf_extended_editor`
   and `hf_media_loader`. Keep only one version of the editor active.
3. Copy the `Modloader/assets/` folder (locale files, artwork and `.res` manifests) into
   the game's `Modloader/assets/`. If upgrading from the old layout, remove
   `Modloader/ext_ed/` and any old `Include Modloader/ext_ed/...` line from `Media/media.res`.
4. On the first launch after adding or changing any `.res` file under `Modloader/assets/`,
   `hf_media_loader` appends the missing `Include` lines to `Media/media.res` and intentionally
   freezes the game until you close it. Launch again to play with the new media.

In Extended Editor, select one part and edit **OL Price** in its properties.
Press **Enter** to save to `Libraries/OL.seria`, or **Escape** to cancel.
This price applies to the entire part type. If a save fails, check the
Modloader log.

## Development

```sh
cargo test --locked --workspace
cargo build --release --locked --workspace
```

This builds two DLLs under `target/x86_64-pc-windows-msvc/release/`:
`hf_extended_editor.dll` (the editor mod) and `hf_media_loader.dll` (the shared
`Modloader/assets` media loader crate in `hf_media_loader/`).

## Credits

Built on logdot's [Highfleet-Modloader](https://github.com/logdot/Highfleet-Modloader),
[patchy-rs](https://github.com/logdot/patchy-rs), and
[highfleet-rs](https://github.com/logdot/highfleet-rs).
Manual GUI and media-include code is adapted from `hf_manual` (MIT, Copyright (c) 2026 Duumvir-hf); see `LICENSE.hf_manual`.
