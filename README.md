# HighFleet Extended Editor Fix

Adds an **Extended Editor** button to the main menu, returns to title via
**Back to Menu** or **Escape**, and uses the game's native clone path for
Shift-click copying. Credits and ordinary Shipworks keep their own buttons.

**HighFleet Steam 1.163 only · Requires [Modloader v4.2.0-preview.1](https://github.com/logdot/Highfleet-Modloader/releases/tag/v4.2.0-preview.1)**

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/mxtrnhf/highfleet-ext-edit-fix/issues)

## Install

1. Close the game and install Modloader.
2. Build the DLL and copy it into `Modloader/mods/` under a versioned name
   such as `hf_extended_editor_v0.2.1.dll`. Keep only one version active.

In Extended Editor, select one part and edit **OL Price** in its properties.
Press **Enter** to save to `Libraries/OL.seria`, or **Escape** to cancel.
This price applies to the entire part type. If a save fails, check the
Modloader log.

## Development

```sh
cargo xwin build --locked --release --target x86_64-pc-windows-msvc
```

The build outputs `target/x86_64-pc-windows-msvc/release/hf_extended_editor.dll`.

## Credits

Built on logdot's [Highfleet-Modloader](https://github.com/logdot/Highfleet-Modloader),
[patchy-rs](https://github.com/logdot/patchy-rs), and
[highfleet-rs](https://github.com/logdot/highfleet-rs).
Manual GUI and media-include code is adapted from `hf_manual` (MIT, Copyright (c) 2026 Duumvir-hf); see `LICENSE.hf_manual`.
