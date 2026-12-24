# Extended Editor internals (HighFleet 1.163) — living LLM notes

Purpose: dense notes for future LLM sessions working on the Extended Editor
(`SCR_EDITOR_EXTENDED`) and on `hf_extended_editor` (`mxtrnhf/highfleet-ext-edit-fix`).
Write for agent comprehension, not for humans. Append findings as they are verified;
do not delete older entries unless plainly wrong (append a correction instead).

> **Coupling types `ED_SLOTS_TYPE1..12` — research done 2026-12-15.** See
> "Coupling types resolved" at the end of this file for the bit semantics,
> preset mapping, vanilla `parts.seria` mask inventory and the functions that
> test each bit. Short version: 12 bits are compatibility tokens; T1/T2/T3/T7/
> T8/T9/T10/T11 additionally trigger engine behaviour (breakup graph, rigid
> frame vs joint, side faces, motor/hinge joints, snap classes); T4/T5/T6/T12
> are only compatibility keys so far. Open sub-questions (bit-exact proof for
> T4/T5/T6/T12, in-game probes) are listed there.

Image addresses are base `0x140000000` (1.163 steamless/unpacked image
`163 Highfleet/Highfleetcracked.exe`, verified against the running game's
detours). Check bytes before patching; same version guard as every mod.

## Repo / mod facts

- Repo: `mxtrnhf/highfleet-ext-edit-fix` (private). Local clone:
  `AI funnies/hf_extended_editor/`.
- Permissions of `Duumvir-hf`: `push=true`, `pull=true`, `triage=true`;
  `admin=false`, `maintain=false`. Direct push to `main` works without PR
  (test commit `7ca14df` added a comment to `.gitignore`).
- Mod DLL observed in the real install:
  `Modloader/mods/hf_extended_editor_v0.1.2.dll`.
- Crate: `hf-extended-editor` / lib `hf_extended_editor`, v0.2.2 (single package). The separate
  asset loader lives in its own repo `AI funnies/hf_media_loader/` (`hf-media-loader` / lib
  `hf_media_loader`, v0.1.0) producing `hf_media_loader.dll`. Shared assets live under
  `Modloader/assets/` (moved from `Modloader/ext_ed/` in probe57); the loader scans only
  `Modloader/assets` for `*.res` and maintains `Media/media.res` (backup
  `media.res.before-assets`) for the whole Modloader assets folder.
- Depends on `highfleet-rs` rev `05c62078c6f896c141713a68b3991663e121b7bf`,
  `Highfleet-Modloader` tag `v4.2.0-preview.1` (`highfleet-mod-api`,
  `highfleet-patchy-client` as `patchy`).
- `version()` returns true only for `"Steam 1.163"`.
- No config file: all mod behaviour is hardcoded.

## What the extended editor is

- A separate level shell: `Data/Levels/EditorExtended.seria` has
  `LVL_SCRIPT=SCR_EDITOR_EXTENDED`. It is the old pre-release object/part-library
  editor, left in the exe (`Editor.cpp`), not a separate program.
- Vanilla 1.163 **`Data/Levels/Credits.seria` also has
  `LVL_SCRIPT=SCR_EDITOR_EXTENDED`** (151 has `SCR_CREDITS`). The mod rewrites
  this to `SCR_CREDITS` in memory only for `Credits.seria` +
  `SCR_EDITOR_EXTENDED`, so the title Credits button works normally.
- Regular editor (`SCR_EDITOR`) and extended editor share the same Editor.cpp
  code, same object model, same GUI widget system, many of the same globals.

## Dispatcher / entry flow (1.163)

- Level-script dispatcher `SomethingWithLevelSerias` `0x1402ac970`.
  - `SCR_EDITOR` string `0x140375168`, ref at `0x1402b36ec`.
    Branch calls `0x1400beea0(cl=1, dl=0, r8b=1)` at `0x1402b373e`
    (inMenu=1, reset_view=0, constructor=1).
  - `SCR_EDITOR_EXTENDED` string `0x140375178`, ref at `0x1402b38b0`.
    - Case state 0: calls `0x1402eca20`, `0x1402eeb90`, etc.
    - Case state 1: calls `0x1400beea0(cl=1, dl=0, r8b=0)` at `0x1402b3911`
      (inMenu=1, reset_view=0, constructor=0).
    - Case state 2: calls `0x1400d2260` (cleanup) at `0x1402b38ef`, then queues
      `City.seria` at `0x1402b3900` (the mod intercepts this to return to Title).
- Editor entry: `0x1400beea0(inMenu=cl, reset_view=dl, constructor=r8b)`.
  - Sets `0x1403ef369 = inMenu`, `0x1403ef36a = constructor`,
    `0x1403ef368 = 1` at end.
  - `constructor=1` (SCR_EDITOR): calls `0x1400d09a0` (library load),
    `0x1400d0ac0` (palette), `0x1400c3f70` (modern `EDC_*` panels:
    SAVE/LOAD OBJECTS + TESTING GROUND) at `0x1400beff5..befff`; plays `"STOP"`
    at `0x1400bf2c7` (`0x1402daf20`) and jumps to common tail.
  - `constructor=0, inMenu=1` (SCR_EDITOR_EXTENDED): calls `0x1400d25e0`
    (extended-only pre-setup, string vector/sort), `0x1400d09a0`, `0x1400d0ac0`,
    `0x1400c7400` (legacy `ED_*` panels) at `0x1400bf2e5..bf2f4`.
  - In-campaign ship editor (`constructor=0, inMenu=0, dl=1`, called from
    `0x140210b7c`): defines all parts via `0x14021b190`, then `0x1400d0ac0` +
    `0x1400c2550` (modern `ED_SHPWRK_*` panel).
  - Common tail at `0x1400bfc33..bfc4f` sets `0x143a11964 = 2` if
    `inMenu && !constructor` (extended-from-menu) else `1`.
  - Audio branch at `0x1400bfd68`: if `constructor_mode == 0` builds
    `"env_construction_01"` (`0x14035bcf8`) and calls `0x1402da7e0`; else builds
    inline `"STOP"` (`0x504f5453`) and calls `0x1402da7e0`.
    (Regular SCR_EDITOR also has the earlier `0x1402daf20("STOP")` call.)

### Key globals

| Global | Meaning |
|---|---|
| `0x1403ef36a` | constructor mode byte: 1 = regular SCR_EDITOR/shipworks constructor, 0 = extended editor. Many branches read this. |
| `0x1403ef369` | inMenu / opened from menu byte. |
| `0x1403ef368` | IsInEditor byte (set at end of `0x1400beea0`). |
| `0x143a11964` | editor renderer mode: 2 = extended-from-menu, 1 = otherwise. Used by `0x14004c7f0`, `0x14024b810` and readout gating. |
| `0x1403ef4f0` / `0x1403ef4f8` | smart-ptr/slot and raw pointer to the editor library object loaded by `0x1400d09a0`. |
| `0x1403c11d0` | set 4 vs 1 by entry; unknown. |
| `0x143a119a4` | set 0 vs 1 by entry; unknown. |
| `0x147fc6fe4` | zeroed by entry; unknown. |
| `0x1403ef390`, `0x1403ef378` | editor state reset in entry; `0x1403ef3b8` string vector filled by `0x1400d25e0`. |

## Library lifecycle and corruption bugs

- `0x1400d09a0` (called in all editor modes):
  - allocates library object (size `0x128`, ctor `0x14027f200`), stores in
    `0x1403ef4f0/8`.
  - chooses filename by `0x1403ef36a`:
    - constructor mode != 0 -> `Libraries/constructor.seria`
      (`0x14035c0a8`), name `"CONSTRUCTOR_LIBRARY"`.
    - constructor mode == 0 -> `Libraries/parts.seria` (`0x14035c0c8`),
      name `"EDITOR_LIBRARY"`.
  - loads via `0x140225930(library, path)` at `0x1400d09f0`; on failure destroys
    the library.
- Cleanup `0x1400d2260`:
  - at `0x1400d22f2..0x1400d231a`: if library ptr non-null and
    `constructor_mode == 0` (extended only), calls
    `0x14024e3e0(library, "Libraries/parts.seria")` at `0x1400d230e`.
  - `0x14024e3e0` is a whole-file `.seria` serializer (error string
    `0x14036baa0`: `"ERR: Serialisation of %s failed, file %s can't be open."`);
    plain write, no temp file, no atomic rename, no backup -> crash/abnormal
    state during save truncates/corrupts live `Libraries/parts.seria`.
  - Regular editor never writes `constructor.seria` here; it only destroys the
    library.
- Mod `serialize_parts` (`0x1400d230e` patch): calls original only when
  `session_active() == false` (no transient profile). So when launched via the
  mod, extended-editor edits to the parts library are NOT written on exit;
  this protects `parts.seria` but also drops edits unless another explicit save
  path exists.
- Observed in play: exiting the extended editor without the mod irreparably
  corrupts the campaign profile save (only recover by deleting save or restoring
  the backup the game makes when capturing fleet HQ cities). Need to find the
  exact native path that mutates the campaign profile in extended mode; the mod
  currently avoids it with a transient `Profile` + skipping fleet collection /
  fuel payout at `0x1400d22bd` and routing exit to Title.

## UI architecture

### Regular editor (`SCR_EDITOR`) / shipworks UI

- `0x1400c3f70` (size `0x3482`): `EDC_SAVELOAD_PANEL` "SAVE/LOAD OBJECTS",
  `EDC_TEST_PANEL` "TESTING GROUND"; identifiers `EDC_*`
  (`EDC_SAVELOAD`, `EDC_RESET`, `EDC_TEST`, `EDC_TEST_DIF`,
  `EDC_TEST_SMALL/MID/LARGE/CARRIER`, `EDC_TEST_FIGHT`, `EDC_TEST_LAND`...).
- `0x1400c2550` (size `0x1a1b`): `ED_SHPWRK_*` shipworks panel.
- `0x1400d0ac0` (size `0x1799`): shared palette/category builder
  (`EDITOR_LIBRARY_*` + hardcoded vanilla `MDL_*` groups).
- Style: `gui_mil`, `gui_mil_focus`, `gui_mil_click`, `gui_mil_blue`,
  `gui_mil2`; fonts `dinpro_30_black`, `dinpro_18_black_shadow`,
  `dinpro_14_reg`, `myriad_40`, `pollock_80`, `nixies_30`; text is mostly
  localised keys (`EDITOR_LIBRARY_*`, `ED_SHPWRK_*`, `EDC_*`).
- Click dispatch: `ClickFunc` `0x14012f120` (~`0xf340` bytes), matches `EDC_*`
  / `ED_*` identifiers.

### Extended editor UI

- `0x1400c7400` (size `0x9591` = ~38 KB) is ONE function that constructs the
  whole legacy UI: 124 `GUI_2` constructor calls (`0x14012a910`), 145 string
  allocations (`0x140334094`), uses helpers `0x14021ae20` (128x), `0x14015c340`
  (51x), `0x1400056e0` (85x), etc.
- Identifier namespaces in this function (all `ED_*`):
  - Panels: `ED_MAIN_PANEL`, `ED_LIBRARY_PANEL`, `ED_OBJECT_PANEL`,
    `ED_SAVELOAD_PANEL`, `ED_PROP_PANEL`, `ED_IMAGE_PANEL`, `ED_SUB_PANEL`,
    `ED_MESH_PANEL`, `ED_SLOTS_PANEL`.
  - Main tools: `ED_CREATE` ("CREATE"), `ED_OBJECT` ("EDIT"),
    `ED_SAVELOAD` ("SAVE/LOAD"), `ED_LIBRARY_INV` (LIBRARY section).
  - Save/load: `ED_SAVELOAD_NAME` "FILENAME", `ED_SAVELOAD_LIST`,
    `ED_SAVELOAD_SAVE`, `ED_SAVELOAD_LOAD`, strings "Ship"/"Ships".
  - Object properties: `ED_OBJ_PROP`, `ED_PROP_LAYER1..12`, `ED_PROP_LEFTTHRUST`,
    `ED_PROP_RIGHTTHRUST`, `ED_PROP_LEG`, `ED_PROP_CANNON_01`,
    `ED_PROP_CANNON_02`, `ED_PROP_MISSILE`, `ED_PROP_EVAC`,
    `ED_PROP_NAME`, `ED_PROP_OID`, `ED_PROP_SHIPNAME`, `ED_PROP_COUNT`,
    `ED_PROP_DESC`, `ED_PROP_ICON`, `ED_PROP_PRICE`, `ED_PROP_RESOURCES`,
    `ED_PROP_RESOURCE`, `ED_PROP_DENSITY`, `ED_PROP_BRIGHTNESS`,
    `ED_PROP_HP`, `ED_PROP_HP_LOCK`, `ED_PROP_EXPLOSIVE`,
    `ED_PROP_EXPLOSIVE_R`, `ED_PROP_WEAPON_AMMO`, `ED_PROP_WEAPON_TYPE`,
    `ED_PROP_WEAPON_LOAD`, `ED_PROP_WEAPON_RELOAD`, `ED_PROP_ARMOR`,
    `ED_PROP_WEAPON_RATE`, `ED_PROP_POWER`, `ED_PROP_POWER_NEED`,
    `ED_PROP_POWER_PRIORITY`, `ED_PROP_AMMOBOX`, `ED_PROP_AMMOBOX_NEED`,
    `ED_PROP_AMMOBOX_PRI`, `ED_PROP_FUEL`, `ED_PROP_FUEL_NEED`,
    `ED_PROP_BURN_HP`, `ED_PROP_BURN_TEMP`, `ED_PROP_BURN_GEN`,
    `ED_PROP_THRUST`, `ED_PROP_AT`, `ED_PROP_LEGFORCE`, `ED_PROP_ROTATION`,
    `ED_PROP_GLOGIC`, `ED_PROP_GLOGIC_ON`, `ED_PROP_ELOGICS`,
    `ED_PROP_ELOGIC`, `ED_PROP_ROTAT`, `ED_PROP_STAGE`, `ED_PROP_Z`,
    `ED_PROP_SCALE_X`, `ED_PROP_SCALE_Y`, `ED_PROP_FLOOR`,
    `ED_PROP_FLOOR_ON`, `ED_PROP_FLOOR_AUX`, `ED_PROP_FLOOR_SUP`,
    `ED_PROP_FLOOR_EXTRA`, `ED_PROP_TILEGROUP`, `ED_PROP_TILESCRIPT`,
    `ED_PROP_HPLOCK` (some keys appear in other funcs too).
  - Image: `ED_OBJ_IMAGE`, `ED_IMAGE_PANEL`, `ED_IMAGE_MASK`,
    `ED_IMAGE_MASK_MESH`, `ED_IMAGE_MASK_CLEAR`, `ED_IMAGE_SPRITES`,
    `ED_IMAGE_STAGE`, `ED_IMAGE_AMBI`, `ED_IMAGE_Z`, `ED_IMAGE_SHIFTX`,
    `ED_IMAGE_SHIFTY`, `ED_IMAGE_ANGLE`, `ED_IMAGE_SCALEX`,
    `ED_IMAGE_SCALEY`, `ED_IMAGE_OPACITY`, `ED_IMAGE_BACKGROUND`,
    `ED_IMAGE_MIDGROUND`, `ED_IMAGE_TILE`, `ED_IMAGE_ADJUST`,
    `ED_IMAGE_ANISPEED`, `ED_IMAGE_RENDERMESH`, `ED_IMAGE_IMAGES`,
    `ED_IMAGE_PIN`.
  - Sub-objects: `ED_OBJ_SUB`, `ED_SUB_PANEL`, `ED_SUB_ADD`, `ED_SUB_LIST`,
    `ED_SUB_PIN`.
  - Mesh: `ED_OBJ_MESH`, `ED_MESH_PANEL`, `ED_MESH_MODUL_WIDTH/HEIGHT`,
    `ED_MESH_MODUL`, `ED_MESH_BOX_WIDTH/HEIGHT`, `ED_MESH_BOX`,
    `ED_MESH_CIRCLE_RADIUS/POINTS`, `ED_MESH_CIRCLE`, `ED_MESH_PIN`.
  - Slots/couplings: `ED_OBJ_SLOTS`, `ED_SLOTS_PANEL`,
    `ED_SLOTS_MODUL_WIDTH/HEIGHT`, `ED_SLOTS_FERMA`, `ED_SLOTS_MODUL`,
    `ED_SLOTS_ROTOR`, `ED_SLOTS_ROTATION`, `ED_SLOTS_BUILDING`,
    `ED_SLOTS_TYPE1..12`, `ED_SLOTS_TYPE_M`, `ED_SLOTS_TYPE_S`,
    `ED_SLOT_PIN`.
- Style: `gui_std`, `gui_std_focus`, `gui_std_click` (old distortion/texture
  button family), `gui_std_text` for text fields, font `flash_large_shadow`;
  labels are **hardcoded English literals in the exe** (e.g. "MAIN TOOLS",
  "LIBRARY", "EDIT OBJECT", "SAVE/LOAD OBJECTS", "CREATE", "PROPERTIES",
  "EDIT PROPERTIES", "L. THRUST", "TILE TYPE", "COUPLINGS", "GEOMETRY", ...),
  not localised keys. Identifiers `ED_*` are used for clicks; captions are raw
  text.
- Same `GUI_2` class and renderer as the modern editor (size `0xe70`,
  identifier at `+0xa40`); all widgets can be found/restyled by identifier.
- Extended-only pre-setup `0x1400d25e0` walks a list at `[0x143a119e8+0x50]`
  copying strings into a sorted vector at `0x1403ef3b8`. Unknown purpose
  (probably saved-object/ship list for the legacy SAVE/LOAD panel).
- Label pass: `0x1400d4380` (size `0x2be4`) and `0x1400d6f70` (second label
  function), both branch on `0x1403ef36a` / `0x1403ef369` / `0x1403ef368`.
  They draw editor text/pins (`ED_*_PIN`), `HLP_EDITOR_01/02`,
  `EDITOR_TOTAL_REPAIR_*`, `ED_OBJ`, and the top-centre `"%i %i"` coordinate
  readout (format string at `0x14035bdec`, object pointer `0x1403c0d40`;
  gated by `0x1403ef369` and `0x143a11964`). Native label calls:
  `0x14016f290` (printf -> font, x, y, align) and `0x14016eb40`
  (`displayLableRotation_`), font restyle `0x14016f120`.
- Input: `0x14018dbf0` (`SomethingInputTask`) reads editor state and held part
  global `0x1403c0d88`; `0x1400bbbf0` is editor mouse/click handling;
  branch on constructor flag at `0x1400bc0a2` (6 bytes) and `0x1400bc13d`
  (7 bytes) controls whether Shift-click clone is allowed. `ClickFunc`
  `0x14012f120` handles all `ED_*` button actions.

### `ITEM_UNDEF`

- Literal string `"ITEM_UNDEF"` at `0x140373ee0`; referenced at `0x140292e60`
  inside `UndefAmmo` `0x140292e50` (template builder `CreateUndefAmmo?` `0x140289190`),
  which fills one **Ammo** record (stride `0x188`, `item_name` at `+8`) with
  `item_name = "ITEM_UNDEF"`, `shell_kind`/`shell_kind2 = "@"`, reticle 0,
  logic id 0, caliber index 0, speed/ap_drag/explosive/penetration 0,
  incendiary 100.0, ttl 10.0, fire_delay 0.5, salvo 10, shop fields 0.
- It is **ammo table entry 0**: `DefineAmmos` (`0x140256f10`) pushes this template
  first into `AmmoDefList` (`AMMO_LIST_BEGIN` `0x143a13be0`); real entries get
  their `item_name` via `Gui_LookupStringByKey`, the sentinel keeps the raw
  literal. `FindAmmoIndex` returns 0 on a lookup miss, and `FireShell` has no
  case for index 0 (undefined ammo = no projectile; see
  `hf_notes/docs/findings/ai/ai-tick-patch-sites.md` section 3 and
  `hf_notes/docs/findings/combat/ammo-1151-vs-1163.md`).
- Which draw path prints it: `Editor_DrawShipInfoOverlay` (`0x1400d4380`), block
  `0x1400d4850..0x1400d48f5`. It loads DWORD index `[0x1403ef394]`, computes
  `AMMO_LIST_BEGIN + index*0x188 + 8`, and draws the `EscadraName` with
  `Text_DrawSingleLineFormat` `0x14016f290` at x = `float([0x143a158fc]) * 0.5`
  (screen centre), y = `150.0f` (`0x140354870`), align 2, font `pollock_52`.
- Gate (all true): GUI list `[0x1439e9388..0x1439e9390]` non-empty,
  cursor-body pointer `[0x1403c0d40]` non-null, inMenu `0x1403ef369 != 0`,
  renderer mode `0x143a11964 != 0`, constructor byte `0x1403ef36a == 0`.
  That is **only SCR_EDITOR_EXTENDED from the menu**: regular SCR_EDITOR has
  constructor=1 and the campaign editor has inMenu=0.
- `0x1403ef394` has exactly one xref in 1.163 (`0x1400d48a3`, this read), is
  never written, reset or memset (BSS, stays 0). Hence the label always prints
  Ammo[0].item_name = `ITEM_UNDEF`; it could never show a real ammo name without
  a writer. The presumed original purpose is the old pre-release editor's
  top-centre "current selected item/ammo name" readout; its index setter is not
  present in 1.163 (removed/unimplemented). Translations of the drawn literal
  are the only vanilla-compatible change; hiding the draw or supplying an index
  are the alternatives.

## Mod `hf_extended_editor` source map (v0.1.2)

`src/lib.rs` hooks (all verified in game log "hooks installed"):

| Site | Kind | Handler / effect |
|---|---|---|
| `0x1401fc71d` | detour 7B | `finish_title_menu`: releases transient Profile if any, calls `menu::add_title_button()`. Runs during title construction. |
| `0x14012f1e3` | detour 7B | `handle_click`: `TITLE_EXTEDITOR` -> `enter_editor()` on button==1; `ED_EXTEDITOR_EXIT` -> `exit_editor()` on button==1; also any `ED_SHPWRK_EXIT`/`EDITOR_EXIT_YES`/`SCR_ED_RUN` click during session -> `exit_editor()`. |
| `0x140211220` | detour 5B | `exit_editor`: if not returning, queue `Title.seria` and return true; otherwise false. |
| `0x140292ab0` | detour 6B | `transient_profile`: returns stored transient `Profile*` instead of real profile pointer. |
| `0x1402b39b9` | detour 5B | if session active jump to `0x1402c755c`, else original call `0x140292a90`. |
| `0x1402b38ef` | detour 5B | `close_phase_three`: if session active, `exit_editor` and return; else call original `0x1400d2260` cleanup. |
| `0x1400d22bd` | detour 5B | if session active, jump to `0x1400d22e8` (skip `0x140292a90` fleet collection + fuel payout) but still let cleanup release GUI/libs after `0x1400d22a2`. |
| `0x1400d230e` | patch_call 5B | `serialize_parts`: skip `0x14024e3e0(library, "Libraries/parts.seria")` when session active; else original. |
| `0x1402b3911` | patch_call 5B | `initialize_editor`: call original `0x1400beea0(menu_mode, reset_view, constructor_mode)`; if session active call `menu::add_exit_button()`. |
| `0x140240f04` | patch_call 5B | `load_level`: if pending level is `Credits.seria` and `LEVEL_SCRIPT` is `SCR_EDITOR_EXTENDED`, assign `"SCR_CREDITS"`; call original `0x1402d4270`. |
| `0x1400bc0a2` | patch_call 6B | `should_clone_held_item`: true if session active or `CONSTRUCTOR_MODE != 0`; following `JZ` keeps native Shift/category/placement guards. |
| `0x1400bc13d` | patch_call 7B | same clone predicate for second constructor-mode check in `Editor_MouseButtonHandler`. |

Other constants:
- `EDITOR_SHELL = "EditorExtended.seria"`, `TITLE_SHELL = "Title.seria"`.
- Transient profile: size `0x5e8`, allocated `0x140334094`, ctor `0x140289530`;
  stored in `EDITOR_PROFILE` (atomic ptr); released by virtual deleting
  destructor `vtable[0](profile, 1)` in `finish_title_menu`.
- `queue_level` `0x14025afd0(name, 0, 0)`.
- `CURRENT_LEVEL 0x1403c13b0`, `PENDING_LEVEL 0x1403c1390`,
  `LEVEL_SCRIPT 0x1403c2b80`, `CONSTRUCTOR_MODE 0x1403ef36a`.
- `enter_editor` requires current level `Title.seria`, pending level empty,
  session inactive, and `Data/Levels/EditorExtended.seria` exists.

`src/menu.rs`:
- Adds native `Gui` buttons via `0x140334094` alloc + `0x14012a910` ctor,
  root `0x147fc6f88`, root vtable `+0x50` attach, gui vtable `+0x2c0` init,
  `+0x88` load; native string assign `0x1400056e0`.
- `Gui` size `0xe70`, `IDENTIFIER` offset `0xa40`.
- Title button: id `TITLE_EXTEDITOR`, text `"EXTENDED EDITOR"`, x=0, y=355,
  w=416, h=42; backgrounds `hud_flat_green` / `thin_white` / `editor_yellow`;
  text color `0xffa8fc00`; font `dinpro_20_black`, scale 1.0; align=2,
  clickable=1, focusable=1, dragable=0, blendenable/`font_blend`=0.
- Exit button: id `ED_EXTEDITOR_EXIT`, text `"BACK TO MENU"`, x=0, y=470,
  w=212, h=42; backgrounds `gui_std` / `gui_std_focus` / `gui_std_click`
  (old style); text color white; font `dinpro_20_black`.
  (Notice title button uses modern-ish flat/green/yellow style, exit button
  uses old `gui_std` style — likely one visible inconsistency.)

## Play observations so far (screenshots + user statements)

Chronological; screenshots were sent in chat, not stored in repo unless added.

1. First entry screen:
   - Grey/blue background (`env_construction_01` audio), empty world.
   - Top-left `MAIN TOOLS` panel (`ED_MAIN_PANEL`, old `gui_std` look):
     `CREATE` (leftmost, browse all items), `EDIT` (greyed/disabled until a
     body is selected), `SAVE/LOAD` (rightmost, save/load designs).
   - Centre huge `ITEM_UNDEF` label; top-centre `0 0` (native `%i %i` readout);
     top-right `ELEVATION U up P down Backslash auto holding: -` is QoL's
     editor hint, NOT part of extended editor.
2. CREATE / library:
   - Clicking `CREATE` opens `LIBRARY` panel under main tools: old
     cargo/inventory-style grid of part icons with `999` counts; names are
     Russian (e.g. "БОЛЬШОЙ БРОНЕЭЛЕМЕНТ", "УК-225", "АК-100", etc.), many
     rows/columns. It is the entire `parts.seria` library dumped into one flat
     scrollable grid (scroll bar on the right side).
   - Contents are a chaotic mix: hull/corridor/bridge/armor parts, cannons,
     engines, landing legs, cranes, radio/tower parts, city-only stuff (Khiva
     reactor core, unused mountain/city parts), etc. Everything from
     `Libraries/parts.seria` is in one list, no sub-menus.
   - With `MDL_AMMO_02` held on cursor (top-right QoL line
     `holding: MDL_AMMO_02 floor=0 type=0x0 (manual)`), the item renders at the
     cursor, yet `ITEM_UNDEF` remains unchanged.

### Library menu split (desired UI change, not built yet)

- Long-term: split the one giant `LIBRARY` palette into sub-menus/categories.
  Mixing city parts (Khiva reactor core, unused mountain parts, cranes) with
  hull parts and cannons is bad UX for players/non-seasoned modders, even if
  one flat list is convenient for experienced modders.
- Possible grouping keys discussed:
  - `m_category`: unlikely to be sufficient.
  - explicit `m_oid` lists: likely the reliable route, but every part must not
    have to be hand-written into a text config.
- Desired authoring flow: configure the sub-menu membership from inside the
  editor itself (or an editor-assisted export), rather than painstakingly
  editing a text file/config for every `m_oid`. Keep vanilla-editor
  compatibility/generality in mind (parts added by ShipworksExtended etc.).
- TODO: inspect how `Libraries/parts.seria` stores `m_category`/part groups and
  how the legacy `0x1400d0ac0` palette / hardcoded `EDITOR_LIBRARY_*` lists
  relate to the flat library grid; decide where the split metadata should live
  (mod config vs level/editor data) and how `ED_LIBRARY_INV`/palette building
  is driven.
3. EDIT / selection:
   - `EDIT` is greyed/grayed out until a valid target body is selected.
   - Selecting: hold LMB and drag a selection box, OR Shift+LMB.
   - Selection box over a static non-joint block selects the whole connected
     static block group.
   - Selecting EDIT opens the `EDIT OBJECT` tab strip with five tabs:
     `PROPERTIES`, `IMAGE`, `SUB`, `GEOMETRY`, `COUPLINGS`.
     (Correspond to `ED_OBJ_PROP`/`ED_PROP_PANEL`, `ED_OBJ_IMAGE`/
     `ED_IMAGE_PANEL`, `ED_OBJ_SUB`/`ED_SUB_PANEL`, `ED_OBJ_MESH`/
     `ED_MESH_PANEL`, `ED_OBJ_SLOTS`/`ED_SLOTS_PANEL`.)
   - All tool windows/tabs can be dragged around the screen, including
     `MAIN TOOLS` and all tool tabs (`CREATE`, `EDIT`, `SAVE/LOAD`).
   - `EDIT PROPERTIES` panel details (screenshot):
     - Top row: 12 numbered buttons `1..12` = collision layers. Semantics: if a
       block has collision layers 5 and 6, it collides with blocks that have
       layer 5, OR 6, OR both. Button 2 shown highlighted/selected in
       screenshot. Needs a localisable explanation string/tooltip, preferably
       using the game's glossary logic.
     - Row of toggles: `L. THRUST`, `R. THRUST`, `LEG`, `CANNON #1`,
       `CANNON #2`, `MISSILE`, `EVAC`. Verified 2026-12-22 in Ghidra 1.163
       (full detail in hf_notes `hf_graphics/editor-prop-buttons.md`):
       - `L. THRUST` (`ED_PROP_LEFTTHRUST`): toggles spasm codes `{100, 102}`
         (bank 1). `R. THRUST` (`ED_PROP_RIGHTTHRUST`): `{101, 103}` (bank 2).
         Per selected Body: if either code is present, removes both; otherwise
         appends both. Checked iff a selected Body has both codes.
       - `LEG` (`ED_PROP_LEG`): toggles spasm codes `{400, 410}` plus
         `is_leg` (`+0x7b0`) 1/0, `m_logic` (`+0x3c4`) 400/0 and
         `m_logic_active` (`+0x3c8`) 1/0. Decision is on code 400 alone;
         checked requires 400 + 410 + logic 400 + `is_leg != 0`.
       - `CANNON #1` and `CANNON #2` (`ED_PROP_CANNON_01/02`): **identical
         duplicates** in 1.163. Both toggle spasm codes `{200, 210}` and set
         `m_meta` (`+0x1c0`) bits `0x1801` (OR on add; XOR-cleared on remove only
         when all three bits were set). They do NOT touch `m_logic`. Checked iff
         a selected Body has both 200 and 210.
       - `MISSILE` (`ED_PROP_MISSILE`) and `EVAC` (`ED_PROP_EVAC`) are **dead
         buttons**: the panel builder creates them, but `GUI_ClickFunc` has no
         branch for either identifier and `setupPropsSecondaryMapModes` has no
         checked-state branch for them. Clicking does nothing; no fields are
         written.
       - Checked-state refresh is `setupPropsSecondaryMapModes 0x140146840`:
         it compares the GUI element's own name, tests the selected Bodies
         (class `0xf`) and swaps the element background between `backname`
         (`+0xab8`, off) and `backnameChecked` (`+0xb18`, on).
     - Identity fields: `NAME` (unused; only appears in `parts.seria`, ship
       `.seria` blueprints, and here in ext-ed), `ID` = `m_oid`,
       `SHIPNAME` (likely derelict from when ext-ed was the devs' main tool),
       `DESC` (likely likewise derelict), `COUNT` (current stack amount; reset
       to `999` after exiting editor), `ICON`, `PRICE`.
     - Physics/appearance: `DENSITY` (kg/m3), `RESOURCE` (resource type id,
       40 in screenshot; see clarification below), `BRIGHTNESS` (amount of
       light the part emits; high brightness bleeds to nearby blocks),
       `HEALTH`, `LOCK` toggle, `EXPLOSIVE` (explosive power of explosion
       created when the part dies), `RADIUS`.
     - `STAGE` = visual lightness; higher stage = brighter part; higher-stage
       parts are drawn above lower-stage parts.
     - `ROTATION` = unknown (probably rotation speed of engines/guns).
     - `ROT. ANGLE` = angle part rotates when rotated via mouse wheel;
       `1` = 90 deg, `4` = 360 deg = no rotation.
     - Third section (starts at `AMMO`/`TYPE`/`LOAD`/`TIME`):
       `AMMO` = `m_weapon_caliber`, `TYPE`, `LOAD`, `TIME`, `ARMOR`, `RATE`,
       `POWER`, `NEED`, `PRI`, `AMMOBOX`, `NEED`, `PRI`, `FUEL`, `NEED`,
       `BURN HP`, `IGNITE`, `HEAT`, `THRUST`, `AT`, `LEGFORCE`, `ROTATION`.
       Mostly unmodifiable from ext-ed because most values live in `OL.seria`
       (ext-ed cannot edit `OL.seria` at all, only `parts.seria`; PROPERTIES
       shows OL.seria info but cannot edit it).
     - Lower section: `GAME LOGIC` numeric + `ON` toggle; `ROT. ANGLE`;
       `STAGE`; `ED.LOGIC` field; `Z`; `SCALE X`, `SCALE Y`; `FLOOR` numeric
       + `ON`/`AUX`/`SUP`/`EXT` buttons; `TILE TYPE`; `SCRIPT`.
       (The vertical green bars in the panel are pane scroll sliders — drag
       up/down scrolls that window — not value sliders. One sits beside
       RESOURCE/PRICE, the other beside the GAME LOGIC/ED.LOGIC rows.)
     - Layout bug: bottom fields (`FLOOR`, `TILE TYPE`, `SCRIPT`) spill out of
       the bottom edge of `EDIT PROPERTIES` panel because the panel is too
       short for all rows; needs resizing/re-organising (likely split into
       sections/collapsible groups/tabs). Several labels are cramped/overlap
       buttons (`L. THRUST` etc. run together).
     - Mouse hover over the selected part also shows the stock part info card
       bottom-left ("NO IMAGE" placeholder, Russian name `АЗ-174 БОЕУКЛАДКА`,
       power/crew/strength/mass, description, cost 500, yellow "module not
       attached to ship" warning). This card is the game's normal part-info
       display, not the extended-editor panel itself.
     - Canvas part shows a small numeric tag (`107`) next to the body; top
       right cropped `EF` text visible behind panels in screenshot; top centre
       `-89 18` readout.
     - Clarifications from user (PROPERTIES):
       - `PRICE` = price in gold. `RESOURCE` numeric = resource type id
         (10 = hull, 20 = armor, ...; see hf_notes resource bar/part-menu
         notes). Repeating `m_resources` lines encode consumption count:
         FERMA2X1 has `m_resources=10` listed twice -> consumes 2 units of
         resource type 10 (hull).
       - Grayed-out/unmodifiable fields simply do nothing: OL.seria-sourced
         fields (ext-ed cannot edit OL.seria, only parts.seria) and
         non-existent fields (e.g. explosion radius) let you type a value and
         "apply", then instantly revert to the original value.
       - `GAME LOGIC` = `m_logic`; `ON` = `m_logic_active` (byte; per-part
         gating for creature-logic dispatch, see hf_notes
         `docs/findings/engine/creature-logic-id-map.md` and
         `hull-stabiliser-engine-logic.md`). `ED.LOGIC` = editor logic
         (legacy logic entries; `ED_PROP_ELOGICS` list mini-dispatch removes
         entries from editor array `+0x4f0`, hf_notes
         `hf_graphics/click-func-analysis.md`).
       - In 1.163 flares and KAZ have logic 3000: makes them sink into
         `MDL_FERMA1X1_04` (1x1 triangular hull) when placed on it AND aligned
         with its facing (aligned with the long side of the triangle).
         Placed in a corner (e.g. `MDL_FERMA1X1_01`, all 90-degree corners;
         rounded corners do not pop them out), they pop out slightly.
       - Spasmcodes = `m_spasmcode`, saved `CVec<int>` at `part+0x370`
         (serializer key `0x140353410`, written one `m_spasmcode=<int>` line per
         element by `Log_WriteIntVector 0x140051420`): the list of command codes
         a part accepts. `Part_HandleCommand` `0x1400533f0` runs a handler only
         when `cmd.code` is in this list (exact match); cmd = `{code +0, value +4,
         ? +8, count +0xc, angle +0x10}`, returns false if count < 1, ignores
         the part if `Node_IsStateActive` (vtable +0x78) false. Known codes:
         100/0x65(101) -> `Engine_ServoUpdate 0x140053690`; 0x66(102)/0x67(103)
         -> `Engine_ApplyThrustForce 0x140028360`; 200 -> gun traverse
         `Part_HandleRotateCommand 0x140053870` (aim servo + optional parallax;
         removing `m_spasmcode=200` stops guns traversing); 0xd2(210) has **no
         handler** in 1.163 (only compares command value to `part+0x84c`
         `m_weapon_type`, then returns with no effect); 400 -> leg joint motor
         loop (`Link_UpdateDistance` on struts, `Joint_SetMotor` on revolute
         joints at speed*1.5, torque `Stats.m_mdl_leg_force`); 0x19a(410) ->
         gear switch on logic 400 parts (`<0` toggles state, `1` retract,
         `3` deploy; sent by `Creature_BroadcastCommand19A 0x140079b20`).
         Editor button behaviour (verified; see hf_notes
         `hf_graphics/editor-prop-buttons.md`):
         - `ED_PROP_LEFTTHRUST` `{100,0x66}`, `ED_PROP_RIGHTTHRUST` `{0x65,0x67}`
           (remove both if either is present, else append both).
         - `ED_PROP_LEG` `{400,0x19a}`; also writes `+0x7b0` (`is_leg`) 1/0,
           `+0x3c4` (`m_logic`) 400/0, `+0x3c8` (`m_logic_active`) 1/0.
         - `ED_PROP_CANNON_01` and `ED_PROP_CANNON_02` are identical: both toggle
           `{200,0xd2}` and OR/XOR `qword[+0x1c0]` (`m_meta`) with `0x1801`; the
           only full-mask reader of `0x1801` is `Body_DieExplode` (selects the
           `GUN_MSG` death message). Vanilla cannons carry `m_meta=6145` (0x1801).
           Caveat: bit 0 of `0x1801` is shared with `0xd` (rupture-debris skip
           in `Body_SpawnRuptureDebris`) and `0x40d` (1/100-ish force scale
           instead of body radius in `Body_ApplyBlastForce` /
           `Body_ApplyInverseSquareForce`), so replacing it with module meta
           `0x20000000000` changes those too, not only the death text.
         - `ED_PROP_MISSILE` / `ED_PROP_EVAC`: no ClickFunc branch and no refresh
           branch in 1.163 -> dead buttons, click is a no-op.
         Bank1 = `{100,102}`, bank2 = `{101,103}`. Serialization notes: `m_logic`
         key `0x1403530d8` (omitted if 0), `m_logic_active` key `0x1403530e0`
         (writes `true` only when nonzero), `is_leg` key `0x14035313c` (writes
         `true` only when nonzero), `m_meta` key `0x140352fec` (unsigned decimal,
         omitted if 0). In vanilla parts.seria: engines `m_logic=200`,
         `m_logic_active=true`, codes 1,3,100,102; legs `m_logic=400`,
         `m_logic_active=true`, `is_leg=true`, codes 27,400,410; guns
         `m_meta=6145`, codes 6,5,15,26,200,210 (no `m_logic`). Ship designs
         (`Objects/Designs/*.seria`) carry the same fields per part block.
       - `TILE TYPE` = `m_tile_group` (`Body+0x9bc`) and `SCRIPT` =
         `m_tile_script` (`Body+0x9c0`). Tile group drives sprite autotiling:
         neighbours with the same group choose the sprite frame (e.g.
         `MDL_FERMA2X2_01`/`MDL_FERMA4X4_01` trusses, adjacent large fuel
         tanks — user example MDL_FUEL_03 — switch sprites to reflect
         adjacency). hf_notes `hf_graphics/part-autotile.md`: `m_tile_script`
         has no gameplay reader in 1.163, only serializer and Shipworks
         property editor touch it; the fuel rectangle pass is hard-coded to
         `MDL_FUEL_02` there. TODO: verify user's MDL_FUEL_03 example against
         that note.
3b. IMAGE tab (`EDIT IMAGE`, screenshot + code research):
   - Screenshot shows: top-left buttons `SET MASK`, `MESH MASK`, `CLEAR MASK`;
     top-right current-animation list (`ED_IMAGE_SPRITES`) with entries
     `ferma2x1_01_back`, `ferma2x1_01_front`, `large_cargo_2x4_01` and green
     scrollbar; capsule fields `STAGE 0`, `SHIFT X 0`, `SHIFT Y 0`, `SCALE X 1`,
     `SCALE Y 1`, `AMBI 0`, `Z 1`, `ANGLE 0`, `OPACITY 1`, `ANISPEED 0`;
     buttons `BACK`, `ADJUST`, `TILE`, `MESH OFF`; bottom alphabetical full
     animation list (`AIRBORNE_C` ... `ITEM_INJURED_04`) with scrollbar.
   - User observations (inexperienced with this tab, has scarcely used it):
     - Top section = current animation list; half-bugged: cannot switch existing
       animations; you create a new one, set an animation, and it becomes
       locked (the first animation chosen for an entry is also the last for that
       entry). To switch animations again you must delete that entry and create
       a new empty one.
     - Bottom section = full game animation list, alphabetical, scrollable;
       would greatly benefit from a search function.
     - Some circular/capsule buttons do nothing; others not tried yet.
   - Code findings (Ghidra loaded 1.163 `Highfleet.exe.unpacked.exe`):
     - Panel identifiers/captions in builder `0x1400c7400`: `SET MASK` =
       `ED_IMAGE_MASK`; `MESH MASK` = `ED_IMAGE_MASK_MESH`; `CLEAR MASK` =
       `ED_IMAGE_MASK_CLEAR`; `BACK` = `ED_IMAGE_BACKGROUND`; `MID` =
       `ED_IMAGE_MIDGROUND`; `TILE` = `ED_IMAGE_TILE`; `ADJUST` =
       `ED_IMAGE_ADJUST`; `MESH`/`MESH OFF` = `ED_IMAGE_RENDERMESH`; list ids
       `ED_IMAGE_SPRITES` (current) and `ED_IMAGE_IMAGES` (full list).
     - Refresh/sync function `0x140146840` (Ghidra misname
       `setupPropsSecondaryMapModes`; not yet renamed): updates widget values
       from current editor Body. Populates `ED_IMAGE_SPRITES` rows from Body
       sprite vector `+0x8c0..+0x8c8` using `sprite+0x90` animation name
       (`0x14014c4b8..c540`, list-add helper `0x14015c540`). `ED_IMAGE_MASK`
       caption = mask sprite's animation name if `Body+0x8b8 != 0` else
       `"SET MASK"`. `ED_IMAGE_MASK_MESH` caption = `"MESH MASK ON"` /
       `"MESH MASK OFF"` from `Body+0x8f4`. `ED_IMAGE_RENDERMESH` caption =
       `"UNSET"` / `"MESH ON"` / `"MESH OFF"` from `Body+0x8ec`.
     - Commit function `0x14015a600` (Ghidra `Shipworks_CommitPropertyEdit`):
       capsule field edits write to selected sprite (index from
       `ED_IMAGE_SPRITES` list `+0xee8`) OR, if `ED_IMAGE_MASK` button
       `isChecked` (`+0xc7d`) is nonzero, to the mask sprite `Body+0x8b8`.
       Mapped writes seen: `STAGE` -> `sprite+0x114` (int);
       `SHIFTX/SHIFTY` -> `sprite+0x58/+0x5c` (float); `ANGLE` ->
       `sprite+0x60` (radians, degrees * 0.017453292); `SCALEX/SCALEY` ->
       `sprite+0x68/+0x6c`; `OPACITY` -> `sprite+0x128`;
       `ANISPEED` -> `sprite+0xdc` and sets `sprite+0xd8 = 2`; also handles
       `AMBI`, `Z`.
     - ClickFunc `0x14012f120` image branches:
       - `ED_IMAGE_SPRITES` `0x14013c290` -> calls `0x1400db8e0` (select sprite
         / update pin).
       - `ED_IMAGE_BACKGROUND` `0x14013c2b5` -> `xor qword [sprite+0x50], 1`
         (toggle sprite flag bit 0; background flag).
       - `ED_IMAGE_MIDGROUND` `0x14013c321` -> `xor qword [sprite+0x50], 2`
         (bit 1; midground flag).
       - `ED_IMAGE_TILE` `0x14013c38d` -> toggle `byte [sprite+0x70]`
         (`m_tile`).
       - `ED_IMAGE_ADJUST` `0x14013c3fe` -> toggle `byte [sprite+0x71]`
         (`m_adjust`).
       - `ED_IMAGE_RENDERMESH` `0x14013c46f` -> toggle `Body+0x8ec`
         (render-mesh preview).
       - `ED_IMAGE_MASK_MESH` `0x14013abea` -> toggle `Body+0x8f4`,
         set `Body+0x8f0 = 0xff00ffff`.
       - `ED_IMAGE_MASK_CLEAR` `0x14013ac2a` -> `Body_SetCreatureSprite(body,
         NULL, 0.0f)` deletes/clears `Body+0x8b8`.
       - `ED_IMAGE_IMAGES` `0x14013ac5d` (click in full list):
         if `ED_IMAGE_MASK` is checked: gets clicked row's animation name and
         calls `Body_SetCreatureSprite(body, name, 0.0f)` (assigns mask);
         else: takes selected sprite from `ED_IMAGE_SPRITES` index `+0xee8`,
         gets clicked row name from list data (`[r12+0xe70] + index*0x20`),
         assigns it into `sprite+0x90` via `0x140017e20`, then `GUI::Load`.
         The code path for switching an existing sprite's animation exists, so
         the user-observed "locked after first choice" bug is in this
         selection/index/refresh path -- needs live probe or further reading.
       - `ED_IMAGE_MASK` itself has no ClickFunc compare; it is a toggle button
         whose `isChecked` (`+0xc7d`) is read by CommitPropertyEdit, moveMapPin,
         and the Images-click branch. `ED_IMAGE_MASK_MESH` text toggle proves
         caption updates happen in `0x140146840`.
     - `0x1400d3660` (moveMapPin): dragging `ED_IMAGE_PIN` on canvas moves the
       active sprite (selected sprite, or mask sprite when `ED_IMAGE_MASK`
       checked), converts pin screen pos through body transform, divides by
       0.142857, writes `+0x58/+0x5c` and updates `ED_IMAGE_SHIFTX/SHIFTY`.
   - What masks are (answer from code):
     - `Body+0x8b8` is the Body's single "creature/mask" sprite slot (one
       Sprite*, not a list). `Body_SetCreatureSprite 0x140051f90(body, name,
       id)` deletes the old one, allocates a fresh `0x1a8` Sprite, sets its
       animation name at `+0x90`, and stores it at `+0x8b8`; passing a null
       name clears it. Engine renders bodies with `+0x8b8 != 0` or maskMesh
       `+0x8f4 != 0` through the special list `0x143a51280`: P1 pass
       `0x14030b9c0` draws `Hud_DrawSpriteAt(body+0x8b8)` if present, else the
       body mesh (vtable `+0x248`) if `+0x8f4` set. (`hf_notes/
       docs/findings/gui-render/native/n5-cursor-landing.md`.)
     - In IMAGE tab: `SET MASK` toggles mask-edit mode; then choosing an
       animation in the full list creates/assigns the single mask sprite, and
       all capsule fields (stage/shift/scale/angle/opacity/etc.) apply to that
       mask sprite instead of the selected normal sprite. `CLEAR MASK` destroys
       it. `MESH MASK` toggles `Body+0x8f4` (`maskMesh`) and sets `Body+0x8f0`
       to cyan `0xff00ffff`; when set and no mask sprite, the special pass
       draws the body's mesh instead of a sprite (debug/preview mask mode).
       `parts.seria` Sprite key `m_mask=0` (seen 253x) is a different Sprite
       field, not this Body slot.
     - Persistence: Body serialization keys include `m_mask` (string at
       `0x140352e54`, refs in Body_SerializeHeader `0x14004f01a` at
       `0x14004f291`) and `m_mask_mesh` (string at `0x140352f10`, ref at
       `0x14004f6b9`). `bodySecondaryInit 0x140025240` parses `m_mask` at
       `0x1400254fd..0x14002552e` into `Body+0x8b8` (sprite from animation name
       via `0x140192250`) and `m_mask_mesh` at `0x1400259ac..` into `Body+0x8f4`
       (bool, value `"true"` = dword `0x65757274`). So masks are real persisted
       Body fields (`Body.m_mask` = single creature/mask sprite animation,
       `Body.m_mask_mesh` = bool), NOT debug-only fields; normal vanilla parts
       leave them unset, so in the extended editor they look like a preview
       helper for authoring the single-sprite render path. `MESH MASK` is the
       preview-style toggle (mesh drawn through the special pass instead of a
       sprite).

3c. SUB tab (`EDIT SUB`, screenshot + user notes):
   - Panel shows `ADD` button (`ED_SUB_ADD`) on the left and a vertical list of
     saved child-part rows (`ED_SUB_LIST`) with a scrollbar on the right
     (`ED_SUB_LIST` handled by ClickFunc_ListMiniDispatch `0x1401404b0` for row
     removal; `ED_SUB_ADD` in ClickFunc `0x14013ad9e` calls `0x1400dc300(9)` to
     enter the "pick a part" state).
   - Workflow: click `ADD`, then double-click any other part in the world; that
     part is saved as a child/attached part of the current object.
   - Coordinate bug/fix (probe58 2026-12-18): the child's position used to be saved relative
     to the editor's world origin because `Editor_HandleClickMode9` never released the held-part
     link after `Body::Add` parented the child; later mouse moves moved the child via
     `Body_PlaceAtScreenPoint` with world cursor coordinates. `src/sub_add.rs` hooks success-only
     `0x1400bbbc9` (`MOV ECX,4`) and calls `DtorGlobal_LinkRegistry(0,0)` after `Body::Add`
     (`Body_Add` itself already converts world position/angle to parent-local via `+0xf8`/`+0xf0`).
     The mode-9 `cursor_add` animation (same cursor plus a top-right plus sign) marks child-add mode.
   - User verdict: the tab works fine functionally; manual docs should explain the child workflow.

3d. GEOMETRY tab (`EDIT GEOMETRY` = `ED_OBJ_MESH`/`ED_MESH_PANEL`):
   - Controls the selected block's polygon mesh. Screenshot panel: slider rows
     `WIDTH`/`HEIGHT` (`1. blocks`) + `CREATE MODUL`
     (`ED_MESH_MODUL_WIDTH/HEIGHT`, `ED_MESH_MODUL`); text fields `WIDTH`/`HEIGHT`
     (`px`) + `CREATE BOX` (`ED_MESH_BOX_WIDTH/HEIGHT`, `ED_MESH_BOX`); `RADIUS`
     (`px`) + `POINTS` slider + `CREATE CIRCLE`
     (`ED_MESH_CIRCLE_RADIUS/POINTS`, `ED_MESH_CIRCLE`). All left-side controls
     work fine. (Known edge case: for planes, width and height are swapped;
     bizarre/esoteric enough to ignore.)
   - Direct mesh editing: left-clicking any empty canvas space adds a new mesh
     point, up to 8. Existing mesh points are tiny orange crosshair squares;
     thin red lines connect them along the polygon outline (screenshot shows a
     trapezoid with one dragged point and corner points). Mesh points can be
     dragged.
   - Concavity: a mesh point being "concave" relative to neighbouring points is
     fine (outer angle > 180 deg), but concave mesh points are impossible
     (inner angle > 180 deg). Fixing this would likely need rewriting critical
     functions; user does not advocate it for such a minor fix.
   - Tab is generally comprehensible; needs extra explanation in the planned
     extended-editor manual.
   - >8 points weirdness (half-supported):
     - Empty-space LMB cannot add above 8 mesh points.
     - But `CREATE CIRCLE` with `POINTS = 16` creates a 16-point circle mesh
       (`RADIUS 100 px`, 16 orange points around the block; screenshot).
     - Exiting the GEOMETRY tab back to normal view shows only half the mesh
       (white outline renders only part of the 16-point polygon); however when
       grabbing the body into the cursor, a blue mesh outline shows the full 16
       points (weirdly, that blue outline was apparently never visible in the
       regular editor).
     - The game still treats the mesh as having 8 mesh points.
   - Code refs: `Editor_GenerateMesh 0x1402016d0` (hf_notes
     `click-func-analysis.md`): MODUL `a*0.707*3.571425-0.05`, BOX
     `a*0.707/7`, CIRCLE `a*0.5/7` with `(int)b` vertices, then
     `handleBodyMesh_`. TODO: find the 8-point limit / truncation site and why
     the cursor blue outline holds all 16 points while normal render/gameplay
     treats it as 8.

3e. COUPLINGS tab (`EDIT COUPLINGS`, user hates this tab; screenshot + notes):
   - Controls the part's slots (couplings). Panel: `WIDTH`/`HEIGHT` sliders
     (`1. blocks`, `ED_SLOTS_MODUL_WIDTH/HEIGHT`); five preset buttons
     `FERMA-TYPE`, `MODUL-TYPE`, `ROTOR-TYPE`, `ROTATION-TYPE`,
     `BUILDING-TYPE` (`ED_SLOTS_FERMA`, `ED_SLOTS_MODUL`, `ED_SLOTS_ROTOR`,
     `ED_SLOTS_ROTATION`, `ED_SLOTS_BUILDING`); row of circular type buttons
     `1..12`, `M`, `S` (`ED_SLOTS_TYPE1..12`, `ED_SLOTS_TYPE_M`,
     `ED_SLOTS_TYPE_S`).
   - `WIDTH`/`HEIGHT` set the width/height of the 5 presets. User has only ever
     seen the first two (`FERMA-TYPE`, `MODUL-TYPE`) used; wants to know what
     the other three (`ROTOR-TYPE`, `ROTATION-TYPE`, `BUILDING-TYPE`) actually
     do.
   - Slot creation/deletion: couplings cannot be created from scratch like mesh
     points; you must place them using a preset. You can select a coupling and
     press `DEL` to delete it; deletion persists.
   - Moving couplings: you can move a coupling in the world (for some reason),
     but its moved position does NOT save. Only preset positions work.
   - World markers on the part (screenshot: grid of small yellow/orange rings
     and dots): hollow circles = this part is master; inner solid circles =
     slave; both circles = both master and slave. Maps to slot bitmask
     `0x200000` = M, `0x400000` = S (`hf_notes/hf_graphics/
     click-func-analysis.md`).
   - Quirk: slots that are neither slave nor master (neither bit set) render
     in the world as BOTH slave+master (both circles) rather than empty.
     User verdict: `slave=yes + master=yes` seems equivalent to
     `slave=no + master=no` (add to coupling-type research: how the engine
     treats 00 vs 11 M/S bits).
   - Coupling type buttons 1..12: completely incomprehensible/left to
     speculation. Only known rule: the game checks whether a master slot has
     ALL coupling types a slave slot has (master type bitmask must be a
     superset of slave type bitmask). Example: slave with types `1+2+4`
     (+slave) is NOT taken by master `1+4+5+6+12` (+master), but IS taken by
     master `1+2+3+4+5+6+...` (+master). Type semantics themselves are
     unknown -> see the high-priority research task at top and the section
     "Open research: coupling types".

4. SAVE/LOAD:
   - Menu lists all designs. Saves only the bodies currently selected (makes
     saving feel useless for full ships; it is a partial-body save).
   - To save a design you must select the whole ship with the hold-LMB
     selection box. Without a selection-box-selected ship, the game probably
     saves nothing or outright crashes (user never tried it).
   - Loading designs from `Objects/Designs` crashes the game.
   - Loading designs from `Ships` works correctly.
   - Design availability: **SPECULATION (not confirmed)** — the theory is that
     design availability is decided by the `profile_1` save slot: if
     `profile_1` has not unlocked a design, that design does not appear in the
     list. This is a viable theory because closing the extended editor in
     vanilla irreparably corrupts the `profile_1` save slot, which is
     presumably what the extended editor is using for whatever it needs
     (profile data / active profile). Do not state as fact until verified.
5. Ship loaded screen:
   - A small walker-like craft (legs visible) spawns around world origin;
     Russian ship stats panel appears to its left (ТЯГА/ВЕС, СКОРОСТЬ,
     ДАЛЬНОСТЬ, РАСХОД, СГН.МОЩЬ, РАЗМЕР, МАССА with breakdown, ТЯГА, ВРЕМЯ
     БОЯ, ГЕНЕРАЦИЯ, БЕСКОМПЛЕКТ, ИК-ЗАМЕТН., РАД-ЗАМЕТН., КОМАНДА, СТОИМОСТЬ,
     COMBAT VALUE) — this is the regular editor's GUI/stat card.
   - `ITEM_UNDEF` is still shown above.
   - `0 0` readout changes (e.g. `-1 0`, `-25 0` as cursor moves).
6. GUI layering issue (user clarification):
   - Extended editor's OWN widgets (MAIN TOOLS, LIBRARY, etc.) are screen-locked
     and move with the camera like the regular editor's HUD.
   - The regular editor's GUI also exists/spawns in extended editor, BUT it is
     placed at world coordinates `(0, 0)` (the ship-load location), stays there
     instead of following the screen, and only spawns when a ship is loaded.
     So panning/zooming drifts it away — this is the visible jank.
7. Audio:
   - Extended editor does NOT stop the Onirya background music when loaded;
     regular editor does stop it (`"STOP"` path in `0x1400beea0`).
   - Extended editor constantly plays `env_construction_01` (built in
     `0x1400beea0` at `0x1400bfd68` because constructor_mode == 0).
   - That construction ambience was in regular editor in very old HighFleet
     versions, removed around 1.12/1.13/1.14.
8. Save corruption:
   - Exiting extended editor (vanilla / without mod) irreparably corrupts the
     campaign profile save; recovery only delete save or restore a backup
     (game's intended backup is created when capturing fleet HQ cities).
   - Mod's transient `Profile` + skipping fleet collection/fuel payout +
     returning to Title avoids this in the modded path.
   - Separately, `Libraries/parts.seria` is rewritten on exit in extended mode
     (see above); the mod suppresses that while the transient session is active.

### EDIT tool / PROPERTIES observations

- `EDIT` is greyed out when no valid body/block is selected. With a valid
  selection it opens the `EDIT OBJECT` tool window with tabs:
  `PROPERTIES`, `IMAGE`, `SUB`, `GEOMETRY`, `COUPLINGS`
  (identifiers `ED_OBJ_PROP`, `ED_OBJ_IMAGE`, `ED_OBJ_SUB`, `ED_OBJ_MESH`,
  `ED_OBJ_SLOTS`).
- All tool windows/tabs can be moved around by dragging: `MAIN TOOLS`, the
  `EDIT OBJECT` tab row, `CREATE`, `EDIT`, `SAVE/LOAD`, and the per-tool tabs.
- `PROPERTIES` window (`EDIT PROPERTIES` / `ED_PROP_PANEL`) layout seen:
  - Top row: 12 collision-layer buttons `1..12` (`ED_PROP_LAYER1..12`).
    Collision semantics: a block with layers 5+6 collides with blocks that
    have layer 5 OR 6 OR both (bitmask-style overlap). Needs a localisable
    label/string with glossary logic support (currently bare "1".."12").
  - Buttons: `L. THRUST`, `R. THRUST`, `LEG`, `CANNON #1`, `CANNON #2`,
    `MISSILE`, `EVAC` (keys `ED_PROP_LEFTTHRUST`, `ED_PROP_RIGHTTHRUST`,
    `ED_PROP_LEG`, `ED_PROP_CANNON_01`, `ED_PROP_CANNON_02`,
    `ED_PROP_MISSILE`, `ED_PROP_EVAC`). Verified 2026-12-22: the first five
    are native spasm-code toggles (CANNON #1/#2 identical; LEG also sets
    logic 400/active/is_leg; CANNON also sets `m_meta` 0x1801); `MISSILE` and
    `EVAC` are dead buttons with no native click or refresh branch. See the
    "EDIT tool / PROPERTIES observations" section above and hf_notes
    `hf_graphics/editor-prop-buttons.md`.
  - Text/number fields seen on `MDL_AMMO`:
    `NAME` = "AMMO" (key `ED_PROP_NAME`), `ID` = `MDL_AMMO` (`ED_PROP_OID`,
    equals `m_oid`), `SHIPNAME` empty, `COUNT` = 1 (current stack amount; gets
    set to 999 after exiting editor), `DESC.` empty, `ICON` = `MDL_AMMO`.
    `PRICE` = 500, `DENSITY` = 2300 kg/m3, `BRIGHTNESS` = 0,
    `RESOURCE` = 40, `HEALTH` = 20, `LOCK` button, `EXPLOSIVE` = 75,
    `RADIUS` blank. `AMMO` 0, `TYPE` 0, `LOAD` 0, `TIME` 0, `ARMOR` 1,
    `RATE` 0, `POWER` 0, `NEED` 800, `PRI` 0, `AMMOBOX` 1, `NEED` 0,
    `PRI` 0, `FUEL` 0, `NEED` 0, `BURN HP` 10, `IGNITE` 300, `HEAT` 3,
    `THRUST` 0, `AT` 0, `LEGFORCE` 0, `ROTATION` 3, `GAME LOGIC` 0 + `ON`
    button, `ROT. ANGLE` 1, `STAGE` 5, `ED.LOGIC` blank, `Z` 1,
    `SCALE X` 1, `SCALE Y` 1, `FLOOR` 0 + `ON`/`AUX`/`SUP`/`EXT`,
    `TILE TYPE` 0, `SCRIPT` 0.
- **OL.seria vs parts.seria:** extended editor cannot edit `OL.seria` at all;
  it can only edit `parts.seria`. `PROPERTIES` displays OL.seria-derived stats
  (price, resource, weapon/armor/power/etc. fields) but edits to them cannot be
  written back / do not affect OL.seria. Need to map exactly which fields in
  the panel belong to parts.seria (Body) and which belong to OL.seria (part
  stats) before building a UI that claims to edit them.
- Semantics/legacy fields:
  - `NAME` is unused in gameplay; it appears only in `parts.seria`, ship
    `.seria` blueprints, and in extended editor.
  - `SHIPNAME` and `DESC.` are likely derelict functions from when the extended
    editor was the main developer tool for making the game.
  - `ID` is `m_oid`; `COUNT` is current stack amount (reset to 999 on exit).
- UI defects visible in the PROPERTIES tab:
  - Some stats spill out of the bottom of the panel (panel too short for all
    rows; e.g. `TILE TYPE`/`SCRIPT` sit outside the frame).
  - Labels/buttons overlap or clip (`L. THRUST`, `R. THRUST`, `LEG`,
    `CANNON #1`), text inputs are tiny; needs re-organising/regrouping rather
    than just stretching.
  - A separate regular-editor-style part card appears at bottom-left in the
    same screenshot (NO IMAGE, Russian part title/description/price, warning
    "МОДУЛЬ НЕ ПРИСОЕДИНЕН К КОРАБЛЮ."), while the legacy PROPERTIES window
    shows `MDL_AMMO` values; likely another piece of regular editor GUI
    leaking into extended editor.

## Direction already discussed (UI refit, not rewrite)

- Recommendation: keep legacy editing backend (ClickFunc/ED_* handlers, Body
  editing, library load/save), replace/restyle the UI shell. Do not rewrite the
  editor from scratch unless aiming at a new editor product.
- Because ALL extended controls have stable `ED_*` identifiers and use the same
  `GUI_2` widget system as the modern editor:
  - Option A: after `0x1400beea0` / `0x1400c7400` builds legacy panels, walk the
    GUI registry and restyle/relayout controls by `ED_*` identifier, or hide
    old panels and create replacement modern controls with the same
    identifiers (so `ClickFunc` handlers still work unchanged).
  - Option B: replace the 38 KB `0x1400c7400` builder with a new layout
    builder that creates modern widgets/identifiers. More work but cleaner.
- Native GUI cookbook: `hf_notes/hf_graphics/native-gui.md`,
  `highfleet-allies/ally/src/shipworks.rs`, `.../precombat.rs`. Known `Gui`
  fields: `identifier` `+0xa40`, `backname`/`backname_focus`/`backname_use`,
  `font`, `font_scale`, `text`, `text_color`, `clickable`, `focusable`,
  `dragable`, `align`, `gui_i1`, `font_blend`, active/state, position
  `Body.position_x/y`, hitbox `+0x218/+0x21c`; vtable `+0x50` attach, `+0x88`
  load, `+0x2c0` init (12 args). Never rebuild lists under hover; check
  registry membership before dereference; avoid Patchy stack-arg calls to
  `+0x2c0` (stack layout trap — use direct field writes/recipe).
- Known concrete fixes/improvements to plan:
  - Stop Onirya music on extended load and suppress `env_construction_01` to
    match modern editor (`"STOP"` path).
  - Make regular-editor GUI spawned in extended mode screen-locked / parented
    correctly instead of world `(0,0)`; or hide/replace it.
  - Modern style/font/localisation swap (`gui_std*` -> `gui_mil*`,
    `flash_large_shadow` -> `dinpro_*`, localised keys), clean up disabled
    EDIT state styling, add missing tooltips.
  - Safe save pipeline for parts/library (explicit save, temp+rename, backup);
    fix or guard SAVE/LOAD of `Objects/Designs` (CTD) and partial-body save
    semantics; investigate why exit corrupts profile without mod.
  - Identify/fix or hide `ITEM_UNDEF`; maybe real selected-object name label.

## Open questions / TODO for next sessions

- Catalogue the remaining extended panels from play screenshots: EDIT object
  panels (Properties, Image, Sub, Mesh, Slots) and SAVE/LOAD object screen.
  Record which controls/fields are actually used, which are confusing/broken.
- Find callers of `0x140292e50` (ITEM_UNDEF struct ctor) and the code that
  draws it; see what field should name the current object/ship.
- Find the function drawing the regular editor's stat card in extended mode and
  why it is placed at world `(0,0)`; identify a fix hook.
- Pinpoint exact extended-mode path that corrupts the campaign profile on exit
  (beyond `Libraries/parts.seria` auto-save).
- Map every `ED_*` identifier to its click handler in `ClickFunc 0x14012f120`
  (especially which panels are functional vs dead).
- Determine how `0x1400d25e0`'s sorted string vector is used by SAVE/LOAD.
- Decide whether to extend mxtrnhf's `hf_extended_editor` crate in place
  (likely yes; it is clean, small, push access confirmed) and where to add
  hooks/UI code.

## Open research: coupling types (`ED_SLOTS_TYPE1..12`) — HIGH PRIORITY

User request: do proper research on what all the coupling kinds actually do.
Only the master/slave superset rule is known; the 12 kinds are an untapped
goldmine for understanding ship assembly/part compatibility.

Known facts:
- Slot objects live in the Body slot vector (`m_slots` -> `Body+0x350`;
  `bodySecondaryInit 0x140027387` loads it; entries are 8-byte pointers; live
  occupant body at `slot+0x58`).
- Slot type bitmask is at slot `+0xc00`: bits 0..11 = `ED_SLOTS_TYPE1..12`
  (buttons `1..12`), `+0x200000` = `M` (`ED_SLOTS_TYPE_M` master),
  `+0x400000` = `S` (`ED_SLOTS_TYPE_S` slave). `hf_notes/
  hf_graphics/click-func-analysis.md` editor flag bits table.
- Compatibility rule (user observed): a master slot accepts a slave only if
  its type set is a superset of the slave's types; e.g. slave `{1,2,4}+S` is
  rejected by master `{1,4,5,6,12}+M` but accepted by
  master `{1,2,3,4,5,6,...}+M`. Find the exact comparison in code (probably
  `(master_types & slave_types) == slave_types`, maybe with M/S bits masked).
- `parts.seria` Slot nodes serialize keys: `m_classname=Slot`, `m_type=<int
  bitmask>`, `is_master=true/false`, `m_position.x/y` (maybe rotation). All
  417 Slot blocks in vanilla `parts.seria` have `is_master=false`; observed
  `m_type` values: `146 (0x92)x13, 162x2, 266x1, 274x8, 282x1, 529x1, 593x2,
  1097 (0x449)x25, 1105 (0x451)x19, 1121x1`. These match some constants in
  the slot preset generator (`Editor_GenerateSlots 0x14020c010`: category 0
  FERMA / 1 ROTOR / 2 MODUL (sets `part+0x1c0 |= 0x20000000000`) /
  3 ROTATION / 4 BUILDING; unit 3.571425 (25/7); slot ids `5, 0x8a, 0x92,
  0x18a, 0x19a, 0x449, 0x451, 1105`; see hf_notes `click-func-analysis.md`).
- Editor slot type buttons modify these bits; ClickFunc slot handlers around
  `ED_SLOTS_TYPE1` start at `0x14013c4a5`; `ED_SLOTS_PANEL` builder strings in
  `0x1400c7400` (`0x1400ced55..0x1400d0389`).

Research leads / task list:
1. Decompile/read `Editor_GenerateSlots 0x14020c010` fully: map each of the 5
   preset buttons (`FERMA/MODUL/ROTOR/ROTATION/BUILDING`) to exact generated
   slot type bitmask constants, positions, master/slave flags, grid WIDTH/
   HEIGHT effects. Explain what ROTOR, ROTATION, BUILDING presets are for
   (user has only seen first two used).
2. Find all readers of the slot type bitmask (`slot+0xc00` / serialized
   `m_type`) outside the editor: ship assembly/connection validity when
   placing a held part, disassembly/breakup, rotor joints, docking/boarding,
   planes/crafts, repair/crew/fuel/power links, launches, etc. Search for
   bit tests on 0x1,0x2,0x4,...,0x800 and the M/S bits 0x200000/0x400000.
3. Determine semantics of each type 1..12 (what parts/orientations/roles it
   permits or forbids). Verify by in-game probes with extended editor pairs
   (two 1x1 blocks with single type bit + M/S) and/or by correlating vanilla
   part slots/OIDs/types.
4. Check whether M/S bits are stored in `+0xc00` but separate in seria
   (`is_master`), and what a "both master and slave" slot means at runtime.
5. Write results into this section (and optionally hf_notes if it is general
   engine knowledge).

## Coupling types resolved (2026-12-15, static analysis + vanilla data)

Correction to offsets above: the **runtime `Slot` record** (`0xc0` bytes, allocated by
`Editor_CreateSlotEntry 0x14001bca0`, ctor `NamedLinkRecord_Construct 0x1402db9f0`) stores
`m_type` at **`slot+0xb8`** (qword). `slot+0x80` is `m_bind` (uint = intersection of both
endpoint masks cached at pair time), `+0x84` = `is_master` byte, `+0x85` = `is_slave` byte,
`+0x48/+0x4c` = local pos, `+0x58/+0x60` = `m_block` link (node/id), `+0x70/+0x78` =
`m_master` link (node/id = owning Body), craftOid name string at `+0x90` (written by
`Body_AssignAircraftSlots 0x140051580`), aircraft direction byte at `+0xb0`.
The `+0xc00` bitmask is the **editor GUI pin's** `guiI1` (`GUI::guiI1`), i.e. `m_type |
(M?0x200000:0) | (S?0x400000:0)`; `Editor_CreateSlotPinElements 0x1400dbf60` copies
`[slot+0xb8]` (32-bit) into `guiI1 [+0xc00]` and ORs `0x200000` if `+0x84`, `0x400000` if
`+0x85`; `Editor_RebuildSlotPins 0x1400d3dd0` reverses it (`id = guiI1 & 0xfffff`,
`master = bit21`, `slave = bit22`). `ClickFunc` `ED_SLOTS_TYPE1..12` branches at
`0x14013c4a5..0x14013cd43` XOR bit `1<<(n-1)` of `[pin+0xc00]`; `ED_SLOTS_TYPE_M`/`_S`
at `0x14013cc30`/`0x14013ccd0` XOR `0x200000`/`0x400000`; then `Editor_RebuildSlotPins`.
`Editor_CreateSlotEntry` also ORs the type mask into `Body+0x368` (OR of all its slots'
`m_type`; cleared in `Body_ClearSlots 0x140049f30`). `Body_DeepCopyFields 0x140017e70`
copies slots and `Body+0x368` (`0x140018629/669/6c6`).

### Bit meanings (bit n of `m_type` = `ED_SLOTS_TYPE(n+1)`, value `1<<n`)

| Button | Value | Observed role / dedicated readers |
|---|---|---|
| TYPE1 | `0x1` | **Structural / breakable-weld token.** Present in every ferma/hull/module structural mask; absent from rotating mounts/legs/craft. `BreakUpFrame 0x14011d3e0` follows slot occupants in its break-up connectivity flood fill only through `slot.m_type & 1` (and if `&2` also set, requires `slot.m_bind & 0x40`). `Frame_DrawRuptureSprites 0x14011be00` scans slots with occupant and `m_type & 1` to build rupture links. `CreateFrameFragments 0x14011c1a0` / `Frame_BreakingRemove 0x14011c690` detach sibling links when `slot.m_bind & 1`. |
| TYPE2 | `0x2` | **Joint (non-rigid) token.** In `Body_TryAttachBodies 0x1402dbb20`: if BOTH touching slots have `m_type & 2`, bodies stay separate and get a physics `Joint` (see T8/T9); if either lacks `&2`, bodies are welded into/under a `Frame` (rigid hull group). `BreakUpFrame` excludes T2 links from structural groups unless `m_bind & 0x40` (T7 in both). `CreateFrameFragments 0x14011c1a0`: when a group is a single part, any occupant on a slot with `m_bind & 2` is detached and re-added to world. `Body_PickUpForDrag 0x140185ff0` (`0x1401863f1`): for each occupied slot, detaches occupant if `m_type & 2` OR `Part_IsFuelOrAmmoContainer(occupant)`; otherwise leaves it. |
| TYPE3 | `0x4` | **Side / outward-face edge connector.** Present on generated border half-slots `id 5` (all sides of FERMA/ROTOR/MODUL presets, all BUILDING perimeter) and vanilla `0x805` craft/deck slots. Used by side-adjacency/elevation code: `Body_CollectNeighbourParts 0x140053df0`, `Body_FindSideNeighbourAtStep 0x140054040`, `Frame_CollectEdgeBodies 0x1400475a0`, `Ship_UpdatePartElevation 0x140256acb` (4 sites), `Part_ApplySideBackdrops 0x140269fe0`. Also one of `Frame_ClassifyPartMix` groups (class 1-3). |
| TYPE4 | `0x8` | **Compatibility token only** (no dedicated reader found). Present in `0x449`/`0x649`/`0x18a`/`0x19a`/`0x8a`/`0x10a`/`0x11a`/`0xca`/`0x49` etc. Distinguishes mount/footprint families together with T5/T6 (`Editor_GenerateSlots` swaps T4↔T5 for 1x1 vs multi-cell ROTATION and adds T5 on odd/4th grid corners). |
| TYPE5 | `0x10` | **Compatibility token only.** Alternative to T4/T6 (`0x451`, `0x92`, `0x19a`, `0x112`, `0x11a`, `0x211`, `0x251`, `0x7d3`, `0xd4`). |
| TYPE6 | `0x20` | **Compatibility token only.** Alternative to T4/T5 (`0xa2` engine_01/cannon_305, `0x461` engine_02, `0x7e3` ferma 4x4). |
| TYPE7 | `0x40` | Mostly compatibility token (on `0x449`, `0x451`, `0x461`, `0x49`, `0xca`, `0x649`, `0x7d3`, `0x7e3`, `0x251`) **plus** special in break-up: `BreakUpFrame` accepts a T2 occupant into the connected group if `slot.m_bind & 0x40` (`0x14011d6a4`; `m_bind` = intersection computed at bind time in `Body_TryPairWith 0x1402dca50` / `Body_TryAttachBodies 0x1402dc244`). So T7+T2 on both endpoints = "joint that still counts as structurally connected" for frame breakup. |
| TYPE8 | `0x80` | **Motor / rotating-mount token.** Both endpoints T2: if both have T8 (and not both T9) `Body_TryAttachBodies` creates a motorised revolute `Joint` (`Joint_ConstructorWithNodes 0x140192c10` then sets `joint+0x104=1` motorEnable, `joint+0x108=100.0f` motorTorque, motorSpeed 0; attached via `Body_AttachJoint 0x14027fb50`). Vanilla uses it on cannons/engines/protector/RSZO (`0x92`, `0xa2`) and generic multi-mount slots on 2x2/4x4 hull (`0x7d3`, `0x7e3`). `Creature_ResetToDesign 0x14020ec4a` uses first occupied slot with T8 as pivot offset when resetting a part's angle/position. `Frame_ClassifyPartMix 0x140047e90`: T8 present → class 5 (or 3 with T3); `Frame_BuildLinkList 0x1400458c0` class 5 snap path filters candidates by T8. `Editor_RebuildGlobalLinkLists 0x14018c320` picks link-builder by class. |
| TYPE9 | `0x100` | **Hinge / angle-limited rotor token.** Both endpoints T2 AND both have T9 (`bt rcx,8`/`bt rdx,8` at `0x1402dbc4a/55`): `Body_TryAttachBodies` creates a revolute `Joint` and sets `angleEnable=1`, `cw`, `angleReference = angle2-angle1`, `angleMin/angleMax` from wrapped relative angle, then a second distance `Joint` (`length=lengthMax=distance`). T9 takes precedence over T8 (checked first). Vanilla legs (`0x10a=LEG_01`, `0x112=LEG_02..04/walkers`, `0x11a` master leg slots) use T9 without T8. `Frame_ClassifyPartMix`: `(m_type & 0x100) && !(m_type & 0x80)` → class 6 (checked before all others; vanilla legs); `Frame_BuildLinkList` class 6 snap path filters by T9. |
| TYPE10 | `0x200` | **Compatibility token + snap-class 4 marker.** `Frame_ClassifyPartMix` treats `m_type & 0x600` (T10 or T11) as `bVar5`; if no T3/T8 → class 4 (if T3 → class 2). `Frame_BuildLinkList` class 4 (`bt 9` / `bt 0xa` at `0x140045a0b/0a12`) filters both held and candidate slots to T10|T11 and requires candidate mask ⊇ held mask. Vanilla: `0x7d3`/`0x7e3` (multi-mount hull slot), `0x649` (2x2 hull grid), `0x251`/`0x211` (generator/quarters/TEST_RADAR). |
| TYPE11 | `0x400` | Compatibility token + snap-class 4 marker (same `0x600` group); in `0x449`, `0x451`, `0x461`, `0x649`, `0x7d3`, `0x7e3` (not in `0xca`, `0x49`, `0x251`). |
| TYPE12 | `0x800` | **Compatibility token only** (no dedicated bit test found). Only in vanilla `0x805` (`2053`) = T1,T3,T12 on `CRAFT_LA29/MB110/MB111/T7` and `MDL_DECK_01` — separates aircraft/deck couplings from normal hull couplings. Editor presets never generate it. |

Each of T4/T5/T6/T12 is set/cleared by the type buttons and participates only in the
generic matching rules below; no `test/and/bt` on those bits was found in the unpacked
1.163 image (checked by taint-tracking every `[reg+0xb8]` load across all 5.7k functions).
Treat "compatibility token only" as static-analysis fact, not yet play-probed.

### Generic matching rules (three different tests in three contexts)

1. **Intersection** (runtime attach): `Body_TryAttachBodies 0x1402dbb20` requires
   `(slotA.m_type & slotB.m_type) != 0` (`test rdx,rcx` at `0x1402dbbaa`), else rejects.
   `Body_LinkAdjacentParts 0x140053110` (Body vtable +0x220 free-slot linker) same test
   (`0x140053248/24f`) plus flags, then `Body_TryPairWith 0x1402dca50` re-tests intersection
   and stores `(uint)(A.m_type & B.m_type)` into both `slot+0x80` (`m_bind`).
   `Body_TryPairWith` also requires both slot's owning bodies (`slot+0x70`) non-null.
2. **Superset** (editor snapping / drag merge): `Editor_MergeBodiesAtCursor 0x1400c12a0`
   (`0x1400c1667..679`): target/world slot `r12` must satisfy
   `(r12.m_type & r14.m_type) == r14.m_type` (target ⊇ selected/moved slot). Same pattern
   in `Body_CheckAllPartsWithinRange 0x1400c0e50` (`0x1400c10f0..101`), `Frame_BuildLinkList`
   (`0x140045ca0`, `0x140045e2c`, `0x140046250`, `0x140046426`), `Frame_FindSnapCandidates
   0x1400465d0` (`0x1400467b2`), and `Hud_DrawSlotPinsForChildren 0x14004e0d0`
   (`0x14004e184`: pin highlighted if its `m_type` is superset of a collected required mask;
   `Editor_MergeBodiesAtCursor` fills the unique required-mask vector at `0x1403ef450` from
   selected frames'/bodies' non-master-only slots' `m_type` at `0x1400c13f2..14aa`).
3. **M/S flag incompatibility** (all pair matchers: `Body_LinkAdjacentParts`,
   `Editor_MergeBodiesAtCursor`, `Frame_FindSnapCandidates`, `Frame_BuildLinkList`): with
   `M=is_master(+0x84)`, `S=is_slave(+0x85)`:
   - `11` or `00`: accepts any partner (wildcard);
   - `10` (master-only): partner must have `S=1`;
   - `01` (slave-only): partner must have `M=1`.
   This is why `00` behaves like `11` in play; `Editor_CreateSlotPinElements` displays both
   `00` and `11` as `"slot_pin"` (both circles) — `00` is intentional wildcard, not a bug
   (but it makes the UI misleading). Serializer note: `Slot_SerializeToStream 0x1402dd440`
   writes `is_master`/`is_slave` only when the byte != 1, writing `false` when 0; so an
   **omitted key means true**, not false! Vanilla 1.163 `Libraries/parts.seria` has 417
   slots: `(M,S)` = 242×(1,1) [keys omitted], 102×(1,0) [`is_slave=false`], 73×(0,1)
   [`is_master=false`]; no `(0,0)` slots in vanilla.

### `Body_TryAttachBodies 0x1402dbb20` exact decision tree (Slot* args, not Body*)

Confirmed operands are two `Slot*` (`+0x58` occupant link must be null, `Body_IsMountedOrPaired
0x1402dd230` false, `+0xb8` masks intersect, owners `slot+0x70` non-null, owner bodies'
`+0xb8` owner pointers not both set → reject if both set):
- `m1 & 2` and `m2 & 2` both set:
  - both `& 0x100` (T9): hinge joint (angle-limited) + distance joint pair; else
  - both `& 0x80` (T8): motor joint (motorEnable=1, torque=100, speed=0); else
  - no joint created (falls through to pairing/bind only);
  - then if both slots free/unpaired/masks intersect/master non-null: `SetLink`+copy
    intersection into `m_bind (+0x80)` on both slots (`0x1402dc219..269`).
- either lacks `m1 & 2` / `m2 & 2`: create/reuse a `Frame` (`New(0xa58)`,
  `Frame_Constructor`, vtable `&vftable_Frame`, class code `0x1f`), reparent the two bodies
  under it (via `Body+0x88` master frame if already one; the `Editor_AttachPartToBody`
  caller special-cases `MDL_FERMA2X2_01` + `MDL_FIGHTER_01` setting `+0x38` flag `0x6801`),
  then same pairing/bind block.
- Joint setup addresses: `Joint_ConstructorWithNodes 0x140192c10`,
  `Body_AttachJoint 0x14027fb50`, motor fields `joint+0x104` (byte/flag) / `+0x108` (float).
- Callers (`get_function_callers`): `Creature_CreateAndAttachBody 0x1401b5140`,
  `Creature_FinalizeNewCreature 0x1401b5e60`, `Editor_AttachPartToBody 0x1400c0b40`,
  `PartGroup_AttachMatchingUnlinkedBody 0x140061bb0`, `Shipworks_BuildAutoRepairSteps 0x14021cf40`
  (calls at `0x14021d887`). So this single function is the part-attach path for design load,
  campaign ship create/repair, shipworks auto-repair and editor placement.

`Body_PickUpForDrag 0x140185ff0` also reads `m_type & 2` (byte bit1) at `0x1401863f1`
to decide which occupants detach with the dragged body.

### `Editor_GenerateSlots 0x14020c010` — presets (`category`, ClickFunc mapping)

ClickFunc mapping at `0x14013b01d` (shared call): FERMA=0, ROTOR=1, MODUL=2, ROTATION=3,
BUILDING=4 (`0x14013b00e` xor edx=0; `0x14013b0a6` edx=1; `0x14013b122` edx=2;
`0x14013b19e` edx=3; BUILDING at `0x14013b1a8`..). WIDTH/HEIGHT read from
`ED_SLOTS_MODUL_WIDTH/HEIGHT` via `0x1401a9170` (`cvttss2si` int), grid unit
`U = 3.571425` (=25/7), half `U/2 = 1.7857125`, `2U = 7.14285`, corner offset `3U = 5.3571377`.
It first `Body_ClearSlots`; categories 2 (MODUL) sets `body.meta |= 0x20000000000`, all
other categories clear that bit. Calls `Editor_CreateSlotEntry(body,x,y,id,master,slave)`
(19 call sites). Categories:

- **FERMA (0)** — width×height grid, cell center `((i+0.5)*U - W*U/2, (j+0.5)*U - H*U/2)`:
  - each cell: `id=0x449` (T1,T4,T7,T11) `(M=1,S=0)`;
  - outer border per cell side: `id=5` (T1,T3) `(M=1,S=1)` at `x∓U/2` / `y∓U/2`;
  - cells with x odd AND y odd (`(x%2)==1 && (y%2)==1` tracking capped counters): extra
    `id=0x451` (T1,T5,T7,T11) `(M=1,S=0)` at `(cx-U/2, cy-U/2)`;
  - cells where `x%4==3 && y%4==3`: extra `id=0x451` `(M=1,S=0)` at `(cx-3U/2, cy-3U/2)`.
- **ROTOR (1)** — same grid/positions/flags as FERMA but cell `id=0x18a`
  (T2,T4,T8,T9) and corner `id=0x19a` (T2,T4,T5,T8,T9); border `id=5` `(1,1)`.
- **MODUL (2)** — same grid/positions as FERMA but every grid/corner slot is **slave-only**:
  cell `id=0x449` `(M=0,S=1)`, odd corner `id=0x451` `(M=0,S=1)`; border `id=5` `(1,1)`;
  sets `body.meta |= 0x20000000000`.
- **ROTATION (3)** — one slave-only slot at body center: `id=0x8a` (T2,T4,T8) if
  `width<=1 && height<=1`, else `id=0x92` (T2,T5,T8); flags `(M=0,S=1)`. No border slots.
- **BUILDING (4)** — perimeter only, `id=5` (T1,T3) `(M=1,S=1)`: top/bottom at
  `(cx, cy∓H*U)`; left/right at `(cx∓W*U, cy-H*U/2 + 2*i*U)` for `i=0..height-1`.
  No center/grid slots.

After generate, ClickFunc calls `0x1400ddbd0` then `Editor_CreateSlotPinElements 0x1400dbf60`
to rebuild `ED_SLOT_PIN` GUI elements (skinned `gui_std`, `slot_pin` / `slot_pin_master` /
`slot_pin_slave` sprite backgrounds, stored in vector `0x1403ef3e8`).

### Vanilla 1.163 `Libraries/parts.seria` slot mask inventory (corrected)

Actual type-mask values (decimal = hex = bit list; flags `(M,S)` default true/true if key
omitted):
- `1`=0x1 T1; `5`=0x5 T1,T3; `73`=0x49 T1,T4,T7; `146`=0x92 T2,T5,T8; `162`=0xa2
  T2,T6,T8; `202`=0xca T2,T4,T7,T8; `212`=0xd4 T3,T5,T7,T8; `266`=0x10a T2,T4,T9;
  `274`=0x112 T2,T5,T9; `282`=0x11a T2,T4,T5,T9; `529`=0x211 T1,T5,T10; `593`=0x251
  T1,T5,T7,T10; `1097`=0x449 T1,T4,T7,T11; `1105`=0x451 T1,T5,T7,T11; `1121`=0x461
  T1,T6,T7,T11; `1609`=0x649 T1,T4,T7,T10,T11; `2003`=0x7d3 T1,T2,T5,T7,T8,T9,T10,T11;
  `2019`=0x7e3 T1,T2,T6,T7,T8,T9,T10,T11; `2053`=0x805 T1,T3,T12.
- Role correlation:
  - FERMA/HARD 1x1/2x1 hull: master-only `0x449` grid + border `5`; FERMA/HARD 2x2:
    master-only `0x649` ×3-4 + one `0x7d3` + border `5`; FERMA 4x4: one `0x7e3` + 16×`5`.
    `0x7d3`/`0x7e3` are the universal multi-mount slots that accept engines/cannons/legs.
  - Cannons/engines 01,03,04, PROTECTOR, RSZO: slave `0x92`; cannon 305/engine 01: `0xa2`.
    Engine_02: `0x461`; engine_05: `0x451` (both slave-only).
  - Most modules (ammo, missiles, fuel, FSS, crew, jammer, EVAC, TORPEDO, KAZ, flares):
    slave-only `0x449` or `0x451` (fuel_03, ammo_02, nukes use `0x451`); fuel_02 & decks
    use border `5` `(1,1)` only; generator/quarters uses `0x251`; `0x449` also master on
    small ferma/hard; `0x1105` also master on `MDL_LCARGO_01`.
  - Legs: LEG_01 has 2× master `0x10a` (M=1,S=0) + 1× slave `0x10a` (M=0,S=1);
    LEG_02-04/walkers have 2× master `0x11a` + 1× slave `0x112`; `MDL_WHEEL_01` has
    1× slave `0x11a`.
  - `MDL_BLOCK2X1` mixes `1`, `0xca`, `0xd4`; `MDL_DESTILLER_01` `0x49` slave; craft
    `CRAFT_LA29/MB110/MB111/T7` and `MDL_DECK_01` use `0x805` both; `MDL_RAILING_*` `1` both.
- Full per-OID dump is reproducible: parse `Libraries/parts.seria` Bodies -> `m_oid` and
  child Slot blocks (`m_type`, `is_master`/`is_slave` with omitted=true). Scripts used
  in chat were throwaways in `%TEMP%`.

### Notes / remaining open sub-questions

- The 12 "types" are not 12 independent named features; they are 12 compatibility bits.
  Engine-specialised ones: T1 structural/breakup, T2 joint-vs-frame, T3 side/edge face,
  T7 keep-connected-on-breakup (via `m_bind`), T8 motor joint, T9 hinge joint, T10/T11
  snap class 4 grouping. T4/T5/T6/T12 only gate compatibility (so far).
- `m_bind (+0x80)` is written to both slots by `Body_TryPairWith`/`Body_TryAttachBodies`
  as `(uint)(A.m_type & B.m_type)`; serialized as `m_bind` when nonzero. Readers found:
  `BreakUpFrame` (`&0x40`, and T1 path), `CreateFrameFragments` (`&2`),
  `Frame_BreakingRemove` (`&1`).
- `Body_TryAttachBodies` reject check at `0x1402dbbd7`: if BOTH owning Bodies have
  `Body+0xb8 != 0` it rejects; `Body+0xb8` is listed in hf_notes as owner pointer, check
  what it really means before relying on that branch (is it an "already owned by another
  entity" guard?).
- Not yet verified in play: single-bit ext-ed probes (two 1x1 blocks, each type bit alone
  and paired with M/S) to confirm static findings: expected `T2 alone` no joint (falls
  through), `T2+T8` motor joint, `T2+T9` hinge, no T2 on either -> rigid Frame weld,
  T3 side behaviour, T7 breakup effect. Also confirm whether `00` M/S saves/loads as
  `is_master=false,is_slave=false` and behaves identically to `11`.
- Whether T4/T5/T6/T12 have indirect readers via table/data (e.g. editor highlight filters
  or save-backed compatibility somewhere) was searched with taint + bit tests and not
  found; if a player-visible effect of toggling only T4/T5/T6/T12 appears, probe before
  changing this doc.
- Related vanilla fact: `Slot_SerializeToStream` omits `is_master`/`is_slave` when equal
  to 1 (true); old note in "Open research" that all vanilla slots are `is_master=false`
  was wrong (it came from a buggy regex that counted defaults; actual 417 slots =
  242 both, 102 master-only, 73 slave-only).


## v0.2.0 manual + localization facts (2026-12-15)

- Extended-editor legacy panels (`ED_*_PANEL`, `ED_EXTEDITOR_EXIT`) have stage `60`; ordinary `ED_*` controls have stage `0`. The native cursor body is stage `0x45` (see `hf_notes/hf_graphics/strategic-map-gui.md`). Place mod overlays that must be above editor UI but below the cursor at stage `0x41..0x44` (current manual uses `0x41` panel / `0x42` controls).
- `hf_extended_editor` hooks the **entry** of `Editor_DrawShipInfoOverlay` (`0x1400d4380`, first 7 bytes `48 8b c4 48 89 58 08`) for per-frame manual slide/dynamic captions. Do not patch the call at `0x140303fb4`: highfleet-qol's elevation feature patches that exact call site. qol's wrapper still reaches the `0x1400d4380` entry hook.
- `Text_DrawSingleLineFormat` (`0x14016f290`, first 8 bytes = `PUSH RBX; PUSH RSI; PUSH RDI; SUB RSP,0x70`) and `Text_DrawRotatedLabel` (`0x14016eb40`, first 8 bytes = `MOV RAX,RSP; MOVSS [RAX+0x18],XMM2`) both take their text/format C-string pointer as the fifth argument at `[entry RSP+0x28]`. Entry trampolines can save volatile GPRs/XMM0..5, call a Rust callback with `lea rcx,[rsp+0xE0]` (7 pushes + 0x80 save frame + 0x28 arg offset), then replay the stolen prologue and resume. Used to translate hardcoded editor literals.
- Hardcoded literals seen in editor label pass / ship card: `ITEM_UNDEF` is `Ammo.item_name` (offset +8 in the `0x188`-byte Ammo records at `0x143a13be0`, selected by DWORD index `0x1403ef394`, drawn via `Text_DrawSingleLineFormat` at `0x1400d48f5`); `COMBAT VALUE` is the direct format pointer at `0x14035c088` (`Text_DrawSingleLineFormat` call `0x1400da57d`); `DOCK A/B/C` are copied into a local string in `0x1400d6f70` (`0x14035be80/88/90`) and drawn by `Text_DrawRotatedLabel` (`0x1400d6de3`).
- Rich-label `{glossary=DISPLAY,KEY}` handling lives in the rich-label layout code around `0x140164180`..`0x14016548f` (referenced after `Gui_LayoutText 0x1401636d0`): it splits the directive on `,`, allocates a child `Gui` named `GL_GLOSSARY` (`0x14035ab18`) attached to the parent, puts `DISPLAY` in its `text`, copies parent `gui_s1` (`+0xc10`) and `gui_s3` (`+0xc50`), and stores `KEY` in `gui_s2` (`+0xc30`); text colour `0xff5eb8e5`. Hover-enter (`Gui_OnHoverEnter 0x14012da30` -> `0x140140630`) for `GL_GLOSSARY` looks up `KEY` with `Gui_DisplayStringOnUI 0x1401ae060` and builds the definition tooltip; `GUI_ClickFunc` handles `GL_GLOSSARY` at `0x140135f8f`. So any rich-label element laid out with `Gui_LayoutText` gets vanilla glossary markup automatically. The mod hooks `Gui_LookupStringByKey` post-prologue (`0x1401ae096`, 6 stolen bytes `PUSH R15; SUB RSP,0x50`) with a RAX-returning callback so manual-file `#GLOSS_<key><TAB>definition` entries override `GLOSS_*` lookups while `session_active()`; misses replay `PUSH R15; SUB RSP,0x50`, while handled lookups pop the four entry pushes (`RBX`, `RBP`, `RDI`, `R13`) and return dst in RAX. Hooking at `+6` keeps the span disjoint from `hf_events`' entry detour at `0x1401ae090` (6 stolen bytes), which resumes at `+6` after replaying its prologue. The override writes a fresh EscadraName (`<16` bytes inline SSO len/max=0xf, `>=16` heap via `0x1400056e0` after zeroing length/max).
- Localization lookup `Gui_LookupStringByKey 0x1401ae090(dst EscadraName*, key C-string)` returns raw single-byte glyph bytes (CP1251 in Russian) on hit and an empty SSO name on miss; release `dst` with `String_Tidy 0x140006d70` after copying. Write captions/notes with native `0x1400056e0(dest EscadraString*, ptr, len)` to keep raw bytes end-to-end.
- Engine refresh `0x140146840` rewrites `ED_IMAGE_MASK` (`SET MASK` or mask animation name), `ED_IMAGE_MASK_MESH` (`MESH MASK ON/OFF`) and `ED_IMAGE_RENDERMESH` (`UNSET`/`MESH ON`/`MESH OFF`) captions every frame via `0x140017e50`; translate them in the per-frame editor pass before drawing rather than once at build.
- Extended-editor manual is standalone: pages come from plain-text locale files in `Modloader/assets/` (`exted_english.seria` / `exted_russian.seria` recursive): `#PAGE_<n><TAB>rich-label markup` / `#EXED_MANUAL_PAGE_<n>`, optional `#TITLE` / `#EXED_MANUAL_TITLE`, UTF-8 converted to CP1251 or legacy single-byte read as-is, panel background animation `ext_ed_background`, button icon animation `ext_ed_manual_button`. No module page scanning is used. Custom texture `.res` files are discovered only in `Modloader/assets/` (recursive, depth 16) by the separate `hf_media_loader` DLL; missing `Include <path>` lines are appended to `Media/media.res` (backup `media.res.before-assets`) and the first launch intentionally freezes every other thread until the game is closed; relaunch to load the media. Manual element identifiers are `EXED_MANUAL_*` (hf_manual's HandleClick hook `0x14012d050` intercepts any element named `MANUAL_*` even when hf_manual is not showing its own elements).
- Localization key list and English defaults for all editor captions: `docs/LOCALIZATION_KEYS.md` and `docs/english_localization_additions.txt`.

- **Manual `{glossary=...}` links were invisible while their hover tooltip worked.** `Gui_LayoutText` creates each `GL_GLOSSARY` child with the default stage 0; the manual panel is raised to stage 0x41 (above editor panels at 60, below cursor at 0x45), so the panel's own body/label draw covers the child even though input hover still hits it. Fix: after laying out the panel markup, walk the panel's Node children (`+0x100` sentinel list) and for `GL_GLOSSARY` children set `+0x8d8` stage = panel stage + 1 and opacity/computedOpacity = 1.0, then `show`. Do not touch vanilla dialogue glossary children.

- **Stale glossary links after page turns.** Re-laying out the panel rich label with `Gui_LayoutText` does not destroy the previous layout's `GL_GLOSSARY` children; their blue `text` stayed visible on later pages. Before laying out a new page, walk the panel's direct children and call each live `GL_GLOSSARY` child's vtable `+0x48` (`Body_Kill`, `0x140049ea0` path) so `KillAndQueueDead` unlinks and queues it for the next `CollectDeadNodes`; then lay out and raise only the new (state != 0) children.

- **Gibberish suffix after page turns.** `engine::layout_markup` expects the markup slice to be NUL-terminated (`EscadraName_AssignFromCStr` uses `strlen`); Rust byte slices such as `pages::Page.markup` are raw bytes without NUL. `engine::layout_markup` now enforces the terminator itself on a private copy when the slice is not already NUL-terminated, so callers cannot trigger that overread again.

## OL.seria (`Stats`) editing from PROPERTIES (probe19, 2026-12-16; pending play check)

- Why Stats fields reverted: the extended editor shares the native property commit with Shipworks. `Shipworks_CommitAndResetEdit` (`0x14012ec60`) has one code caller of `Shipworks_CommitPropertyEdit` (`0x14015a600`) at `0x14012ec8b` (`CALL 0x14015a600`; 5 bytes). `0x14015a600` is a nested identifier check on the edited GUI name (`gui+0xa40`, `engine::name_of`) and only writes `Body` fields plus image/sprite fields. Its recognised names: `ED_SHPWRK_NAME/TYPE`, `ED_PROP_ELOGIC/ELOGICS`, `ED_IMAGE_STAGE/SHIFTX/SHIFTY/ANGLE/SCALEX/SCALEY/OPACITY/ANISPEED/AMBI/Z` (+ `ED_IMAGE_MASK`, `ED_IMAGE_SPRITES` lookups), `ED_PROP_NAME/SHIPNAME/OID/GLOGIC/DENSITY/STAGE/FLOOR/TILEGROUP/TILESCRIPT/ROTAT/Z/SCALE_X/SCALE_Y/BRIGHTNESS/COUNT/HP/HPLOCK/BURN_HP/EXPLOSIVE`. It has **no** branch for `PRICE`, `ARMOR`, `POWER*`, `AMMOBOX*`, `THRUST`, `AT`, `LEGFORCE`, `ROTATION`, `BURN_TEMP/GEN`, `FUEL_NEED`, `WEAPON_*`, `RESOURCE`; those typed edits do nothing and the next `setupPropsSecondaryMapModes` (`0x140146840`) refresh restores the displayed Stats value.
- Display mapping (from `setupPropsSecondaryMapModes` branches + getters, 1.163): display body = `0x1400db0b0` (`Gui_GetTopElementA`, last selected Body `element+8`); selection vector = `0x1400db090` -> `[ptr]` begin, `[ptr+8]` end, stride `0x18`, `Body*` at `+8`. Stats record = `GetStats(*(i32*)(body+0x188))` (`0x140281e00`); `-1`/out-of-range returns 0. Table globals: `ObjectsLibrarySingleton` `0x143a1c428`, `StatListBase/End` `0x143a33bf0/0x143a33bf8`.
  | GUI id (panel caption) | Stats offset | Type | Getter / notes |
  |---|---|---|---|
  | `ED_PROP_PRICE` | `+0x88` `m_price` | i32 | `GetValue 0x140048b80` reads via `GetStats`; returns 0 if `Profile.endwar` or `category & 0x40` (blocks/bridges). Writes still go to `m_price`. |
  | `ED_PROP_RESOURCE` | `+0x98` vector element | i32 | vector begin `+0x98`, end `+0xa0`; row index = `[FindGuiElement("ED_PROP_RESOURCES") + 0xee8]`; `ED_PROP_RESOURCES` display itself only lists the ints via `0x14015c650`. |
  | `ED_PROP_BURN_TEMP` (IGNITE) | `+0xbc` burn_ignite | f32 | getter `0x14015f750` `MOVSS`; native `0x14015a600` does not handle it. |
  | `ED_PROP_BURN_GEN` (HEAT) | `+0xc0` burn_heat | f32 | getter `0x14015f720` `MOVSS`. |
  | `ED_PROP_ARMOR` | `+0xc4` `m_mdl_armor` | f32 | getter `0x14015f810`. |
  | `ED_PROP_FUEL_NEED` | `+0xd0` | f32 | getter `0x140048750`. |
  | `ED_PROP_POWER` | `+0xdc` | f32 | getter `0x14015f840`. |
  | `ED_PROP_POWER_NEED` | `+0xe0` | f32 | getter `0x1400487b0`. |
  | `ED_PROP_POWER_PRIORITY` | `+0xe4` | i32 | getter `0x14015f870` returns int (`CVTDQ2PS` in getter). |
  | `ED_PROP_AMMOBOX` | `+0xe8` | f32 | getter `0x14015f7b0`. |
  | `ED_PROP_AMMOBOX_NEED` | `+0xec` | f32 | getter `0x1400486f0`. |
  | `ED_PROP_AMMOBOX_PRI` | `+0xf0` | i32 | getter `0x14015f7e0` returns int; display does `CVTDQ2PS`. |
  | `ED_PROP_THRUST` | `+0xf8` | f32 | getter `0x1400487e0`. |
  | `ED_PROP_AT` | `+0x100` | f32 | getter `0x140048720`. |
  | `ED_PROP_LEGFORCE` | `+0x104` | f32 | getter `0x140048780`. |
  | `ED_PROP_ROTATION` | `+0x108` | f32 | getter `0x14015f8a0`. |
  | `ED_PROP_WEAPON_TYPE` (caption TYPE) | `+0x140` `m_weapon_priority` | i32 | getter `0x14015fa30`; legacy caption mismatch: TYPE shows weapon priority. |
  | `ED_PROP_WEAPON_AMMO` (caption AMMO) | `+0x144` `m_weapon_caliber` | i32 | getter `0x14015f9a0`. |
  | `ED_PROP_WEAPON_LOAD` | `+0x148` `m_weapon_load_amount` | i32 | getter `0x14015f9d0`. |
  | `ED_PROP_WEAPON_RELOAD` | `+0x14c` `m_weapon_load_time` | f32 | getter `0x14015fa00`. |
  | `ED_PROP_WEAPON_RATE` | `+0x150` `m_weapon_rate` | f32 | getter `0x1400490a0`. |
- Not Stats-backed (not part of this hook): `ED_PROP_FUEL` displays `Body+0x7f8` current fuel (double); `ED_PROP_EXPLOSIVE` writes `Body+0x2dc`; `ED_PROP_BURN_HP` writes `Body+0x334`; `ED_PROP_DENSITY` calls `Body_SetDensity`; `ED_PROP_HP` calls `Body_SetHealth`; `ED_PROP_STAGE/FLOOR/TILEGROUP/TILESCRIPT/ROTAT/Z/SCALE/COUNT/HPLOCK/BRIGHTNESS/NAME/OID/SHIPNAME/GLOGIC/ELOGIC` write Body fields. `ED_PROP_EXPLOSIVE_R`, `ED_PROP_HP_LOCK`, `ED_PROP_MISSILE`, `ED_PROP_EVAC`, `ED_PROP_DESC` have no `setupProps` display branch.
- Mod hook: `src/stats.rs` replaces the call at `0x14012ec8b` (`patch_call(..., 5, aligned_call(commit_property_edit))`). Callback calls native `0x14015a600(owner, gui)` first, then on `session_active()` checks the GUI code mask `([gui+0x28] & 0x4000f) == 0x4000f`, reads the identifier, reads the typed value with the GUI virtual `vtable[+0x2f8](gui) -> f32` (the same `GetNormValue` the native commit uses), iterates selected Bodies from `0x1400db090`, resolves `GetStats(body+0x188)` and writes the mapped field (float `MOVSS` fields as f32; int display fields truncated `as i32`; resource vector element with bounds check). Only changed values mark the session dirty and log `hf_extended_editor: OL.seria edit <id> = <value> applied to N record(s)`.
- Save-on-exit (user chose "save on exit only"; memory is mutated live because the panel reads the shared Stats table): `stats::save_on_exit()` runs in `exit_editor()` after `RETURNING=true` and again as a fallback in `finish_title_menu`; it is a no-op unless dirty. It calls `ISerializable_SerializeToFile 0x14024e3e0(ObjectsLibrarySingleton, "Libraries/OL.seria.exted_tmp")` (mode-2 `fopen`, returns bool; same writer the game uses at quit `0x140211e10` / `0x1401ecb10` / `0x140240b90`), rejects an empty/missing temp, `sync_all`s it, copies the existing `Libraries/OL.seria` to `Libraries/OL.seria.exted.bak`, then `fs::rename`s the temp over `Libraries/OL.seria` (`MoveFileExW` replace on Windows). On any failure the original file is untouched, the temp may remain, an error is logged; `parts.seria` write suppression is unchanged.
- Play check to run: open editor, select a part with `Stats` fields (e.g. ammo/cannon), edit PRICE/ARMOR/POWER/THRUST/etc, press Enter/blur: field must keep the new value; log shows the `OL.seria edit` line; leave editor -> log `saved Libraries/OL.seria`; verify backup exists, diff `OL.seria`, restart and confirm field persists in editor and price/stat changes in campaign/shipworks. Also test RESOURCE row edit and confirm `ED_PROP_EXPLOSIVE` still behaves via native Body write.
- 2026-12-17 probe24-27 corrections/findings:
  - `write_ol_seria` originally passed a non-NUL-terminated `&str` (`OL_TMP_PATH.as_ptr()`) to
    `ISerializable_SerializeToFile`; `client.log` showed `... OL.seria.exted_tmp<garbage> can't be
    open.` Use `c"Libraries/OL.seria.exted_tmp"`. Probe27 verified: log `saved Libraries/OL.seria`,
    edit persists on disk.
  - Selection was never cleared by the accordion headers: probe24/25 logs show count=1 valid body
    during header clicks and edits. `0x1400db090` returns `&DAT_1403ef3d0` (or `0x1403ef3a0`
    when `DAT_1403ef370` pin modes 3-6 are active); `DAT_1403ef3a8/3d8` are begin/end.
  - Native text-field value caching quirk: Backspace (`Gui_HandleTextInputKey 0x14012d830`)
    edits the displayed string at `GUI+0xa60` only; printable keys (`Gui_AppendTextCharacter
    0x14015c410` -> `Gui_SetTextAndValue` `vtable+0x2e8` = `0x14016bea0`) reparse with `atof`
    into `GUI+0xa80`. Numeric commits read `GetNormValue` (`vtable+0x2f8` = `0x14015f8d0`,
    returns `+0xa80`), so Backspace-only edits committed the old value. String fields (OID/NAME)
    read `GetText` (`vtable+0x300` = `0x14015f930`) = `+0xa60`, so they worked. Probe27 fixes
    numeric fields by calling `vtable+0x2e8` on the current `+0xa60` text before native commit.
  - `ED_PROP_OID` native branch writes `Body+0x190` oid, sets `Body+0x188` (`part_index`) = `-1`,
    then `GetPartIndex 0x140281cc0` looks up the new oid in name tree `DAT_143a33c08` (built by
    `BuildStatsNameIndexMap 0x140281fa0` from `StatListBase 0x143a33bf0`/`StatListMax 0x143a33bf8`).
    Unknown oid -> `part_index=-1`; Stats edits then skip that body. No new Stats entry is created.
  - Accordion UI is in `src/prop_ui.rs` (probe22/23; user approved). `FindGuiElement` only returns
    active elements (state != 0), so cache native handles at editor entry; hidden sections use
    `NODE_STATE=0`, shown `NODE_STATE=2`.
  - Text input hooks: `Gui_SetActiveElement 0x14025f1f0` commits previous active (+0x330) and
    loads new (+0x328 = `Shipworks_LoadValueIntoEditField 0x14012ebe0`); `Input_HandleKeyDown`
    sends key-down to active `vtable+0x308`; key-up goes through `SomethingInputTask` to
    `vtable+0x310` (`Gui_HandleTextInputCommit 0x14012d920`), Enter/Esc -> `Gui_ClearActiveElement`
    -> active `vtable+0x330` (`Shipworks_CommitAndResetEdit 0x14012ec60`). Esc restores text from
    `+0xcc8` edit buffer before committing.
- 2026-12-17 probe36 recovery + probe37 (library tabs / ctrl+LMB / full locale):
  - **Ctrl+LMB full-stack deletion.** `GUI_ClickFunc` extended-editor branch at `0x14012ffc6`
    (`45 8b 86 a8 07 00 00` = `mov r8d,[r14+0x7a8]`) loads the clicked body's `m_count=999` as
    the count passed to `ObjectList_BuyPart 0x140163000` -> `Shop_BuyPart 0x140221400`.
    `Shop_BuyPart` removes the clicked prototype when `part->count <= count` (0x140221613); in
    `ALL PARTS` (live root) that deleted `MDL_ARMOR2X1_01`/`_02` from `EDITOR_LIBRARY`, and
    the next `EditorExtended` load crashed (`client.log` ends after relink errors; the CANNON
    HARPOON / CRAFT_MB110 relink errors also exist in the pre-damage backup - 3 stale
    `m_master_id`s). Probe37 overwrites the 7-byte load with `mov r8d,1; nop`, so ctrl+LMB acts
    as a normal single click. Do NOT patch `0x14016301f`: hf_cargo owns that site through
    Modloader (overlap rejected at install).
  - **Library tabs** no longer build temp clone nodes: `ED_LIBRARY_INV` stays bound to the live
    `EDITOR_LIBRARY` root; `filter_layout_scratch` compacts the native scratch array from a
    cached sorted `FILTER_MATCH` pointer list (rebuilt on tab/category/search changes, so per
    frame cost is only scratch array bounds + binary search, no VirtualQuery per body).
    `filter_layout_scratch` / `handle_click` / `set_list_source` / cleanup are catch_unwind
    wrapped; invalid/unreadable bodies are skipped; missing category oids are logged separately.
  - **Locale files** (`Modloader/assets/exted_english.seria` / `exted_russian.seria`, UTF-8 LF):
    `pages.rs` loads `#KEY<TAB>value`; `locale.rs` tries explicit semantic key
    (`localized_caption_keyed`) -> caption-derived semantic key -> legacy `EXED_*` key. 315 keys
    per file cover all native `ED_*` captions (semantic + legacy), dynamic/drawn literals, unit
    suffixes, library tabs/categories/search, properties headers/extra labels/field overrides,
    manual PREV/NEXT/X, `BACK TO MENU`, and glossary definitions. PROPERTIES headers/extra labels
    and manual panel raise `GL_GLOSSARY` children; library buttons are rich labels without
    glossary raising; text-entry field captions stay plain text.
  - Test install recovery facts: `parts.seria` restored from `parts.seria.exted.bak` (172
    bodies); `OL.seria` has only `Stats[74]` `MDL_ARMOR2X1_01` price 400 vs its `.bak`; duplicate
    `Stats` records (x15 generators/quarters, x4 armor) pre-date probe29 (its log created
    `Stats[244]` when 244 records already existed). Evidence copies in
    `%TEMP%/opencode/exted_recovery_evidence`.
- 2026-12-17 probe38 correction (probe37 ctrl+LMB was too broad):
  - Probe37's global `mov r8d,1` overwrite at `0x14012ffc6` disabled the native full-stack pickup
    in ALL PARTS too. Probe38 uses a `detour_trampoline` (7B) at `0x14012ffc6` with a raw prelude
    calling `library_ui::full_stack_count` (`RCX = r14`, result -> `R8D`, jump to `0x14012ffd6`).
    `FULL_STACK_ALLOWED` is true whenever `active_tab != 0`; PART MENUS returns 1, all other tabs
    (and search, which uses ALL PARTS) return the whole stack count.
  - `full_stack_count` avoids `Shop_BuyPart` detaching the prototype (`part->count <= count`) by
    temporarily setting `m_count = count * 2` (`+0x7a8`, only when `+0x7ad == 0` / count > 0). The
    clone branch creates a clone with `m_count = original` and its own `sub [rdi+0x7a8], ebp`
    restores the prototype to `original`. This assumes the extended editor decrement path
    (`[0x1403ef368] != 0`, `[0x1403ef36a] == 0`) is active, which the ctrl branch already requires.
  - Probe38 build `hf_extended_editor_v0.2.0_probe38.dll`, SHA-256 `870BD913...7D5B5B6B64`;
    probe37 disabled in the test install.
- 2026-12-17 probe39: top-centre `ITEM_UNDEF` banner hidden at the existing text-draw hook.
  - `locale::translate_text_slot` now swaps `*slot` to `b"\0".as_ptr()` when the drawn text is
    `ITEM_UNDEF` (the `Ammo[0]` sentinel pulled from dead BSS index global `0x1403ef394`; see
    earlier `### ITEM_UNDEF` facts). Entry removed from `DRAWN_STRINGS`; locale files/docs/tsv
    entries for `ITEM_UNDEF`/`EXED_ITEM_UNDEF` removed. `COMBAT VALUE` / `DOCK A/B/C` untouched.
  - Build `hf_extended_editor_v0.2.0_probe39.dll`, SHA-256 `5EB726697E1C4EE01C41624300D82DF0939A2A80494EB76E9890E842088E523B`.
- 2026-12-17 probe40: ctrl+LMB take-whole-stack (ctrl+x) only in ALL PARTS (tab 3 + search).
  - `full_stack_count` now reads `FULL_STACK_MODE` set in `update_filter_snapshot`: tab 0 => 1
    (single pick), tabs 1/2 => clone with prototype kept (probe38 doubling trick), tab 3 => native
    count unchanged so `Shop_BuyPart` detaches the prototype from the live `EDITOR_LIBRARY`
    (vanilla ctrl+x: take whole stack, edit, put back). Probe40 build
    `hf_extended_editor_v0.2.0_probe40.dll`, SHA-256 `B8832DC15BE787B88C2FF4D56923D366EFC058850E755BEB3822A6EDF45216A0`.
- 2026-12-17 probe41: PART MENUS categories follow `Shipworks.json` (like regular Shipworks).
  - Regular editor palette flyouts come from ShipworksExtended: it replaces the constructor-path
    `DefineEditorParts`, reads `Modloader/config/Shipworks.json`, adds vanilla `DefinePart` lists
    when `LoadVanilla`/`LoadVanilla<Category>` is true, then adds each string in `Hulls`/`Armors`/
    `Fuels`/`Ammos`/`Legs`/`Engines`/`Guns`/`Sensors`/`Expendables`/`Crafts`/`Defences`/
    `Generators`/`Quarters`/`Emergency`. Extended editor (`constructor=0`) uses the untouched
    vanilla flag-0 copy of `DefineEditorParts`, so its native `EDITOR_LIBRARY_*` nodes never get
    config entries; `library_ui.rs` had copied the vanilla oid lists hardcoded.
  - Probe41 adds `config_key`/`vanilla_flag` to each `Category`, reloads the config in
    `reload_category_members()` at `restyle` (per editor entry), and stores resolved oids in
    `CATEGORY_MEMBERS`. Effective list = vanilla oids if `LoadVanilla` or category flag, plus
    configured oids (deduped); missing/invalid JSON or absent file falls back to vanilla lists.
    `body_matches_mode` category filter and `log_filter_status` use `effective_category_oids`.
    Parser is a tiny built-in JSON reader (escapes/BOM/nested objects skipped), tests cover it.
    Test install `Shipworks.json` Crafts (7 oids: CRAFT_MB110/111 + 5 walker oids) gives CRAFTS
    9/9 (2 vanilla + 7 configured); `CRAFT_UNREADY` is not configured, not shown there. Probe41
    build `hf_extended_editor_v0.2.0_probe41.dll`, SHA-256
    `F5F21172A1F103FEA5F017FAABC53F813917B350BBC7DE8B9D3F32B1994AA5ED`; probe40 `.disabled`.
  - User verified probe41 in play ("works good").
- 2026-12-18 probe42: SAVE/LOAD panel imitates the regular Shipworks menu.
  - Source `DrawShipworksScreen 0x1400c3f70`: `EDC_SAVELOAD_PANEL` Panel `380x840` at
    `(-750,-30)` (1920x1080), title `dinpro_30_black` scale 1 color `0xff656857`, body
    backname/focus/use `gui_mil`, `m_backname_hat +0xe70 = gui_mil_click`. Board frames:
    `ED_SAVELOAD_BOARD1` `340x190` local `(0,-255)`, `BOARD2` `340x540` local `(0,130)`,
    background `editor_yellow` (beige outline), focus `gui_std_focus`, pressed `gui_std_click`,
    text `" "`, font `flash_large_shadow`. Caps labels (`SHIPDESC_CAPS`) in each board at
    `(-90,-90)` / `(-90,-265)`, base `90x20`, `resetGuiStrings`, meshRender=1, meshColor
    `0xff656857`, rich markup `{font=dinpro_18_black_shadow}{color=4293056435}SAVE SHIP` /
    `LOAD SHIP`, then `Gui_DrawScaledShape(label, textWidth+10, 20, -1)`.
    `ED_SAVELOAD_NAME` field `300x50` at `(0,-285)`: backname `gui_mil`, focus `gui_mil_focus`,
    use `gui_mil_click`, font `dinpro_18_black_shadow`, color `0xffe2d7b3`, textable, text empty,
    value via vtable `+0x2e8`. `ED_SAVELOAD_SAVE` `120x50` at `(-90,-215)` (from field extents;
    `Gfx_PositionWithExtents(field,120,50,0,20)`), style gui_mil/gui_mil_focus/gui_mil, text
    `SAVE`, color `0xffe2d7b3`. `ED_SAVELOAD_LIST` `300x420` at `(0,100)` (from SAVE extents
    with `300,420,0,80`), List vtable `+0x358` init font `dinpro_14_reg` scale 1.2? (const
    `0x3ff...` ignored here) then `ShipDesign_EnumerateDesignFiles`. `ED_SAVELOAD_LOAD` `120x50`
    at `(-90,355)` (from list extents with `120,50,0,20`), same button style.
  - Probe42 `src/saveload_ui.rs` (called from `initialize_editor` after `library_ui`) restyles
    the legacy `ED_SAVELOAD_PANEL/NAME/SAVE/LOAD/LIST` in place and builds child boards/caps with
    names `EXED_SAVELOAD_BOARD_SAVE/LOAD` + `EXED_SAVELOAD_SAVE/LOAD_CAPS`; no native handler or
    identifier changed. Field caption `FILENAME` cleared. Locale keys `SAVE_SHIP`/`LOAD_SHIP`
    plus `EXED_*` aliases added to exted_english/russian and docs. Build
    `hf_extended_editor_v0.2.0_probe42.dll`, SHA-256
    `33E1D83684E779CE7AA27CD9D987C459F7DC5567BFD44FFEC5C5F2F4901E922E`; probe41 `.disabled`.
  - User feedback on probe42: "significantly better", but list selection cramped/misaligned
    (legacy `List_BuildScrollList` args were width 250, height 500, rowCount 50, font
    `flash_large_shadow`; resizing only the List left 50 rows at 230x10 and old alignment).
- 2026-12-18 probe43: regular list geometry/font via `List_BuildScrollList` entry hook.
  - Hook `0x14016a5c0` (7-byte stolen prologue MOV RAX,RSP + PUSH RBX/RBP/RSI/RDI), raw prelude
    saves RAX/RCX/RDX and XMM0..5, calls `override_list_build_args(original_rsp, this, guid)`,
    restores, replays prologue. For `session_active()` + `guid == "ED_SAVELOAD_LIST"` rewrites
    [entry_rsp+0x28] width=300.0, +0x30 height=420.0, +0x38 rowCount=20, +0x40 withMinis=0,
    +0x48 font="dinpro_14_reg" static, +0x50 scale=1.0. Native `List_BuildScrollList` then creates
    20 `GL_LIST_BUTTON` rows (280 wide, height 420/20=21, centers -199.5+21*i) and
    `GL_LIST_SLIDER` with modern geometry. `restyle` finds rows by name (20 expected), calls
    `resize_gui(row,280,20)` (spacing 21 -> 1px gaps). Row backnames are set per layout by
    `List_SetupSliderRows` to `slider_std` (solid RGB 130,130,130) / current `slider_green`.
    Row font color/align stays from native row init; regular builder uses the same
    `List_BuildScrollList` path. Probe43 build `hf_extended_editor_v0.2.0_probe43.dll`, SHA-256
    `167E552924990DD1AC42CB75BDC4CF310F4F2DF0CA0CCEDF09BCB9027B5A4945`; probe42 `.disabled`.
    User verified probe43 in play: "beautiful work".
- 2026-12-18 probe44: MAIN TOOLS title 0.8x, left-shifted buttons, placeholder right column.
  - `src/menu_ui.rs`: title `GUI_FONT_SCALE=0.8` before manual `layout_markup` (layout uses
    GUI_FONT_SCALE; draw uses BODY_SCALE_X*GUI_FONT_SCALE with BODY_SCALE_X=1.0). Existing
    buttons moved to x=-60; new visual-only children of `ED_MAIN_PANEL` at x=+60, 104x26,
    y=-19/11/41: `EXED_NEW_SHIP` / `EXED_CLEAR_SHIPS` / `EXED_NEW_PART` using `gui_std` /
    `gui_std_focus` / `gui_std_click`, font `dinpro_14_reg`, `BUTTON_STYLE` rich label. No click
    handlers wired. Locale keys `NEW_SHIP`, `CLEAR_SHIPS`, `NEW_PART` + `EXED_*` aliases added to
    exted_english/russian and docs. Build `hf_extended_editor_v0.2.0_probe44.dll`, SHA-256
    `FD1A6E2ABB0CE217FC6C0D042D66EF75EFA8EB613ED58346C28EA3BA5A22181B`; probe43 `.disabled`.
  - Next tasks for those buttons (NEW SHIP / CLEAR SHIPS / NEW PART) are recorded in workspace
    `NEXTCHATMESSAGE.md` (written per user request 2026-12-18).
- 2026-12-18 probe45: MAIN TOOLS action buttons wired (`src/actions.rs`, routed first in
  `lib.rs::handle_click` for `session_active()`).
  - **Regular-editor greeting / RESET**: modern `RESET` dialog confirm `EDITOR_RESET_YES`
    (`GUI_ClickFunc` `0x14013e145`) plays `snd_editor_click?` and calls `Editor_CreateNewProfile`
    (`0x1400da620`). That routine destroys non-GUI bodies in `somethingBodyArray_`
    (`0x143a33c90`, count dword `0x143a51150`), allocates `0x1a50`, `Creature_Constructor`
    (`0x14005d390`), sets alignment `+0xad4 = -1.0`, name at `+0xc8` = 11-byte
    `PROFILE@\xe2\x84\x96` (bytes at `0x14035dd80`) + `Text_RightPadInteger` (`0x1402692d0`)
    random `0..1000` appended via `rightPadEscadraWithParam` (`0x14001c250`), bio snapshot
    `+0x1948 = "no_photo"`, Creature `Load` virtual (`vtable+0x88`), `Creature_AddCombridePart`
    (`0x1401b10e0`, copies `MDL_COMBRIDGE_01` from `ALL_PARTS` at `0x143a139f0` via
    vtable+0xc8, names it `COMBRIDGE`, attaches bridge to `Level_m_world` `0x147fc6f88` and
    creature under bridge), re-attaches bridge to `Level_m_world` vtable+0x50, sets bridge
    position `(0,0)` via `setXposYpos` `0x1400520b0`, clears `_TARGET_SCREEN_X_` `0x148075ce8`,
    `Creature_CalculateStats` `0x14007fcf0`. It never registers the creature in the world
    creature list, which is why the regular-editor greeting bridge has no ship stats overlay.
    Xrefs to `Editor_CreateNewProfile`: `0x14013e164` (RESET yes) and `0x1400deca8`
    (`Tutorial_UpdateEditorSteps`).
  - **"GUI at 0,0"** = `Shipworks_DrawStatsOverlay` (`0x1400d6f70`), called from
    `Editor_DrawShipInfoOverlay` (`0x1400d4380` at `0x1400d6eb5`). It reads
    `node = *(Node**)(*(u64*)0x143faa5d8 + 8)` = first entry of the global `CVec<Link>` creature
    list at `0x143faa5d8` (end `0x143faa5e0`, stride `0x18`, node at `+8`; filled by
    `Creature_RegisterInWorldLists` `0x14006bf60`). If `constructor_mode == 0` (extended
    editor) it calls `Vec2_WorldToScreen` on `(-121.714165, -38.285675)`, so in extended mode
    the card drifts with the camera near world origin; in regular editor it is pinned to screen
    `(20,100)`. Removing/killing the creature nulls its Links (`Body::KillAndQueueDead`
    `0x1402805e0` walks `node->linkList` and `SetLink(link, NULL)`), and clearing the global
    `CVec<Link>` via `Link_ClearVector` (`0x1400c2400`) makes the overlay return immediately.
    The reported bug (stats overlay persists after attaching a normally-unattachable part then
    Shift+LMB -> DEL) matches a live/orphan creature still in `0x143faa5d8`; RESET clears it by
    killing all non-GUI bodies.
  - **Ground**: extended-editor world starts with `generateCityLandscape` (`0x1402eeb90`,
    called from `SCR_EDITOR_EXTENDED` state 0 at `0x1402b39b4` with `CL=1, EDX=0,
    XMM2=[0x1403547c4]`). It copies `Objects/Land` bodies (`LIB_GROUND` global `0x143a13a28`,
    `lnd_close_01..06`), attaches each to `Level_m_world`, renames `m_name` (`+0xc8`) to
    `lnd_brick` (`0x140377680`) while keeping `m_oid` `lnd_close_0N`, sets layer `+0x1f0=0x1f`,
    stage `+0x8d8=0x2a`, density 0, and appends every body to the vector at `0x14801dd18`.
    `somethingBodyArray_` is rebuilt every pre-task frame by `Creature_RecalcStatsPass`
    (`0x1402875b6`) from `Level_m_world` children with `(code&0xf)==0xf` and `vtable+0x70>=2`
    (see `BodyArray_RebuildFromGlobalNode` `0x140286d00`).
  - **CLEAR SHIPS** (`actions::clear_world_bodies`): drops the held-part registry first via
    `DtorGlobal_LinkRegistry` (`0x140185e60`, native held-part cancel path, clears held pointer
    `0x1403c0d88`), snapshots `somethingBodyArray_[0..count)`, skips GUI elements
    (`(code & 0x4000f) == 0x4000f`), skips ground bodies whose `m_oid` or `m_name` starts with
    `lnd_` or name `lnd_brick`, kills the rest via their vtable `+0x48` (same as native
    `Editor_CreateNewProfile`), then calls `Link_ClearVector` on global creature CVec
    `0x143faa5d8` and AI CVec `0x143faa608`, sets side-list ends (`0x143faa5f8`, `0x143faa640`,
    `0x143faa658`) back to their begins, and zeroes `_TARGET_SCREEN_X_`.
  - **NEW SHIP** (outcome 1 chosen): runs the same clear (preserving ground/UI), then replicates
    `Editor_CreateNewProfile` without registering the creature in the world list, so a fresh
    `PROFILE@...` creature with `MDL_COMBRIDGE_01` at `(0,0)` appears with no stats overlay.
  - **NEW PART**: looks up prototype `MDL_FERMA1X1_01` (fallbacks `MDL_ARMOR1X1_01`,
    `MDL_FERMA2X2_01`) from `ALL_PARTS` (`0x143a139f0`, vtable+0xc8), `CopyObject`
    (`0x1401bfd00`), `Body_Relink(copy, 0)` (vtable+0x80), `AssignRandomId(copy, 1)`
    (`0x140280840`), `Bodies_RefreshEach(copy)` (`0x140027f90`), `Load` (vtable+0x88),
    `m_count=1`, `Body_SetAngle(copy, 0)` (`0x140051850`), `is_blueprint=0`, sets `m_oid` and
    `m_name` to `DUMMYPART_01`, `part_index (+0x188) = -1` (unknown Stats link; a later
    property commit makes `stats.rs::ensure_stats_records` clone/create an `OL.seria` record),
    attaches to `Level_m_world` and places at world `(24,0)` so it is visible beside a new
    bridge at `(0,0)`. Gyro/visual shape comes from the cloned FERMA prototype until the user
    supplies real stats/art.
  - Build `hf_extended_editor_v0.2.0_probe45.dll`, SHA-256
    `3E493C737273E0014C9433BAFA61AE34305FF8FDA4710D1902440A0B08C1080C`; 15 unit tests pass;
    probe44 `.disabled`. Awaiting play check (NEW SHIP, CLEAR SHIPS incl. stale stats overlay,
    NEW PART, ground preserved on exit).
- 2026-12-18 probe46 fix: probe45's NEW SHIP/CLEAR SHIPS killed the mouse cursor body.
  - **Cursor body**: `Gui_ShowCursor` (old name `Gui_ShowCursorTooltip`) (`0x1401c5b40`, called in the common entry tail at
    `0x1400bfd18`) creates a Body named `"cursor"` (stage `0x45`, `gui=1`) attached to
    `Level_m_world` and sets the global Link at `0x1403c0d38` so the cursor body is
    `*(u64*)0x1403c0d40` (Ghidra label `g_pHoveredGuiElement` is misleading). Its class code does
    NOT match `0x4000f`, so the GUI skip in `clear_world_bodies` did not protect it. Native
    `Editor_CreateNewProfile` explicitly skips `body == g_pHoveredGuiElement`
    (`0x1403c0d40`) in its kill loop; probe45 missed that check. Killing the cursor body removed the
    cursor, locked/removed the mouse pointer and hid the top-centre `%i %i` coordinate readout
    (readout gate requires `[0x1403c0d40]` live). Probe46 records `CURSOR_BODY_GLOBAL = 0x1_403c_0d40`
    before clearing and skips that exact body in `clear_world_bodies` (reported as
    `skipped_cursor`). Note regular-editor entry also loads `Objects/Designs/Test/<g_projectNameString>.seria`
    when `[0x147fc6fb6]` is set (`TestProject.seria` exists in the test install), which is the
    regular-editor greeting source; the extended editor still uses `Editor_CreateNewProfile`'s
    body semantics for NEW SHIP.
  - Build `hf_extended_editor_v0.2.0_probe46.dll`, SHA-256
    `241E4EBD89E4418D2179C288E70BF3082C1F917B23C3A06B73FAEB28DD1A5D97`; 15 unit tests pass;
    probe45 `.disabled`.
- 2026-12-18 probe47: PROPERTIES glossary links + field-name rich captions.
  - **Why mod-created glossary links did not hover**: `Gui_LayoutText` (`0x1401636d0`) creates
    `GL_GLOSSARY` child GUIs (`0x140165214` in `Text_ProcessAtDirectives`/`0x140164180`) after the
    parent element was already initialised. `Body_UpdateHudMarkers` (`0x14002d7b0`) sets
    `hudInitialized (+0x910)=1` only in its `initialise=1` pass; the per-frame `initialise=0` pass
    (from `Creature_RecalcStatsPass`) skips any node with `+0x910==0` and therefore never adds it
    to the per-stage focus table `DAT_143a531c0`/`DAT_143faa4c0` that
    `Scene_PickNodeAtScreenPoint` (`0x14021b240`) scans for hover/click. Our
    `raise_glossary_children` only wrote stage/opacity/state, never ran the marker pass. Fix:
    in `prop_ui`, `menu_ui` and `manual_ui`, after showing a `GL_GLOSSARY` child set
    `meta |= 5`, `focusable=1`, `clickable=1` and call `engine::update_hud_markers(child, 1)`
    (`Body_UpdateHudMarkers(child,1)`).
  - **Native PROPERTIES field names**: `ED_PROP_*` fields are `textable=1` GUIs; `Gui_Draw`
    (`0x140166420`) draws `GUI_TEXT` via plain `Text_DrawRotatedLabel` (no rich-label markup
    parsing) left of the field, and draws `valueStr+note` inside. `locale::on_editor_entry` and
    `prop_ui` captions were written straight into `GUI_TEXT`, so `{glossary=...}` in a field
    caption never parsed. Probe47: `prop_ui::build_field_caption` reads each field's localized
    `GUI_TEXT`, copies its font/scale/blend/color into a new child rich label
    `EXED_PROP_CAP_<i>` (built like EXTRA_LABELS, `layout_markup`, `raise_glossary_children`),
    clears the native field `GUI_TEXT` (value/note unaffected), and `apply_layout_state` places
    the caption centered so its right edge is 7 px left of the field box (`CAPTION_GAP`).
  - Note locale resolution order: semantic caption key (`#ARMOR`) wins before the `EXED_*` alias
    (`#EXED_PROP_ARMOR`), so glossary markup must go in the key that actually resolves (or both
    lines consistently).
  - Build `hf_extended_editor_v0.2.0_probe47.dll`, SHA-256
    `35154835169EA927A9A16648AADE736D2B985C032C6F3B3B530D7B86B334A114`; 15 unit tests pass;
    probe46 `.disabled`. Awaiting play check (hover PROPERTIES header OL.SERIA/PARTS.SERIA links
    and a field caption glossary link; captions still align next to their fields).
- 2026-12-18 probe48: GL glossary children of nested rich labels misplaced.
  - Probe47 play result: PROPERTIES glossary words still invisible; headers show a gap where the
    link should be (`[+] 3A.        - ОБЩИЕ ХАРАКТЕРИСТИКИ ДЕТАЛИ`). Field captions untested.
  - **Why**: `Text_ProcessTildeDirectives` `~0e` at `0x140162431` calls
    `safeSetBodyPosition(child, unproject(cursor) - parent.positionX/Y)`; subtracting only the
    label's own local position is correct only when the label's ancestors are at the origin.
    Labels built as children of native `ED_PROP_PANEL` (`(-690, 97.5)`) get their `GL_GLOSSARY`
    children shifted by the panel position, i.e. off-screen. Markers/focus were fine.
  - Fix: `lib.rs` installs a detour on `0x140162431` (5-byte `call 0x1400521f0`, byte-checked)
    with `glossary_position_prelude`: saves `RCX`/`XMM1`/`XMM2`, passes `(child, parent, &x, &y)`
    to `engine::correct_glossary_position`, restores adjusted floats and calls native
    `safeSetBodyPosition`. For `GL_GLOSSARY` children (`+0xe04 != 0`) it subtracts
    `engine::ancestor_offset(parent)` = sum of Body master-chain local positions above the label.
    Root-level labels (manual panel, MAIN TOOLS title) have offset 0 and are unaffected.
    `prop_ui::raise_glossary_children` now logs the found child, stage change and ancestor offset.
  - Build `hf_extended_editor_v0.2.0_probe48.dll`, SHA-256
    `C119034AFD308CFC29BD1ED17775009653635EE454A6A3FA94B43C940715CC1F`; 16 unit tests pass;
    probe47 `.disabled`. Verified in play 2026-12-18: PROPERTIES header glossary links appear and
    hover.
- 2026-12-18 probe49: rich markup in all editor captions, not only PROPERTIES fields.
  - `captions.rs`: `convert_all` runs after `localize_editor_ui`; only native `ED_*` values
    containing `{` are touched. Dispatch on vtable+0x238 draw virtual:
    `Gui_Draw 0x140166420` textable=0 -> in-place rich label (`str`) and cleared `GUI_TEXT`;
    textable=1 (skip `ED_PROP_*`, prop_ui handles) -> generated child rich caption on owner's
    parent, left gap 7, synced state/position/size per frame;
    `Panel_Draw 0x140167310` -> child rich title at panel-left+30/top+25, retracked on resize;
    `Slider_Draw 0x140167cc0` -> child caption left of slider, text cleared, note kept.
    Dynamic `ED_IMAGE_MASK*` captions converted through `apply_dynamic` only when markup changes.
    `ED_MAIN_PANEL`/`ED_CREATE`/`ED_OBJECT`/`ED_SAVELOAD` left to menu_ui; `ED_SAVELOAD_*`
    converted after saveload_ui's restyle; unknown draw classes logged.
  - `engine`: shared `clear_glossary_children`, `raise_glossary_children` (returns count),
    `relayout_markup_with_glossary`, `set_visible_with_glossary`. All modules (prop, menu extra
    buttons, manual page/status/buttons, library captions, save/load caps/buttons) use them; GL
    children are hidden/shown with their owners.
  - Build `hf_extended_editor_v0.2.0_probe49.dll`, SHA-256
    `76B7789644B212D6E74AC948C2C084A8E6A0358C298B5DD59E25A96F1047A8D7`; 16 unit tests pass;
    probe48 `.disabled`. Awaiting play check (glossary markup in NAME/ID/COUNT captions, a
    PROPERTIES button, a panel title, and another editor caption).

## IMAGE tab animation menu audit + overhaul (2026-12-18)

- **Stuck-animation root cause (fixed):** native ED_IMAGE_IMAGES normal branch at
   x14013ad88 called String_AssignCopy ( x140017e20) into sprite+0x90 only; it never
  cleared the resolved animation pointer sprite+0x78. Body::Load ( x14004a040) calls
  Sprite_Load ( x1402dfef0), which immediately returns when sprite+0x78 != 0, so the first
  animation for a sprite stuck forever (a fresh/empty sprite worked because its animation was
  null; mask assignment used Body_SetCreatureSprite, allocating a fresh Sprite each time).
  Hook  x14013ad88 (5-byte CALL, ligned_call bridge) -> image_ui::native_assign_animation,
  which calls Sprite_SetAnimationName ( x1402e2030, releases/clears old animation) and lets
  the native Body::Load resolve the new name. Custom picker assigns normal sprites with
  Gui_SetSpriteAnimation ( x140052a10 = Sprite_SetAnimationName + Sprite_Load), masks by
  reusing the existing mask Sprite with Sprite_SetAnimationName + Sprite_Load (preserves
  mask transform fields), or creates one with Body_SetCreatureSprite ( x140051f90) + Sprite_Load.
- **Native sprite add/delete:** clicking the legacy list mini control (GL_LIST_MINI, negative
  value) under ED_IMAGE_SPRITES calls Body_AddSprite(body,0,"empty",-1.0,false,-1)
  ( x14001be50); non-negative value calls ClickFunc_ListMiniDispatch ( x1401404b0) ->
  VectorPointer_EraseAt ( x14004be50, destroys the Sprite and compacts
  Body+0x8c0..+0x8c8). New UI exposes explicit ADD/DEL buttons calling the same natives.
- **Control semantics / reader audit:**
  - ED_IMAGE_STAGE -> Sprite+0x114 (m_stage): added to body/inherited stage in
    Body_UpdateHudMarkers  x14002d7b0 and GuiMapMap_GuiMapSky_RegisterHudMarkers; affects
    HUD/draw layering (real).
  - ED_IMAGE_SHIFTX/Y +0x58/+0x5c, ANGLE +0x60 rad, SCALEX/Y +0x68/+0x6c,
    OPACITY +0x128, AMBI +0x12c: all consumed by Sprite_PrepareRenderQuad  x1402e02c0
    (ambient only in deferred lighting via quad +0x16c; opacity also gates HUD markers).
  - ED_IMAGE_Z -> Sprite+0x64 (m_z): parallax divisor around frame centre in
    Sprite_PrepareRenderQuad (not depth; Body+0x90c is depth). 6 vanilla sprites use m_z=1.2.
  - ED_IMAGE_ANISPEED -> Sprite+0xdc (m_animation_speed) and +0xd8=2 (m_animation_mode);
    Sprite_UpdateAnimation  x1402e2200 reads both.
  - ED_IMAGE_BACKGROUND toggles Sprite+0x50 (m_type) bit 0: read in
    Body_UpdateHudMarkers and GuiMapMap_GuiMapSky_RegisterHudMarkers (background layer range).
  - ED_IMAGE_MIDGROUND toggles m_type bit 1: **no reader in 1.163** other than its own
    checked-state display in setupPropsSecondaryMapModes -> defunct; hidden from new UI. Vanilla
    parts.seria has 6 m_type=1 sprites and 4 legacy m_type=2 sprites.
  - ED_IMAGE_TILE -> Sprite+0x70 (m_tile): read by Sprite_ApplyAutotileFrame  x140252dc0
    (5 vanilla sprites); real autotile-layer flag.
  - ED_IMAGE_ADJUST -> Sprite+0x71 (m_adjust): Gui_SetShipPreviewDesign skips it when
    collecting preview parts; Body_ApplyEditorLogicCommands sets opacity 1.0, Body_PickUpForDrag
     x140185ff0 calls Body_ZeroAdjustSpriteOpacity to hide it on pickup (10 vanilla sprites).
  - ED_IMAGE_RENDERMESH toggles Body+0x8ec: Body_Draw draws Body_DrawMeshPolygon in
    Body+0x8f0 colour (preview/utility).
  - ED_IMAGE_MASK_MESH toggles Body+0x8f4 (m_mask_mesh) and writes cyan  xff00ffff to
    Body+0x8f0; P1 pass  x14030b9c0 falls back to body mesh when Body+0x8b8 mask is absent.
  - ED_IMAGE_MASK_CLEAR calls Body_SetCreatureSprite(body,NULL,0) (clears mask Body+0x8b8).
  - ED_IMAGE_MASK is the mask-edit mode checkbox (+0xc7d), refreshed caption shows current mask
    animation name or "SET MASK"; fields/commit route to mask sprite when checked.
  - ED_IMAGE_PIN is dynamic: Editor_UpdateImagePin  x1400db8e0 creates/moves a pin Sprite
    GUI; moveMapPin  x1400d3660 (called from Sound_UpdateMapInstruments  x14013f4f0) reads
    ED_IMAGE_PIN/ED_IMAGE_SPRITES/ED_IMAGE_MASK, writes selected sprite +0x58/+0x5c and
    native SHIFT fields. Hidden ED_IMAGE_SPRITES/ED_IMAGE_MASK stay active off-panel so pin and
    native commit work.
- Unit tests: `cargo test --locked`.
- **IMAGE tab ADVANCED sub-menu (probe56, 2026-12-18):**
  - Seven action buttons `EXED_IMAGE_BG_BTN`, `_TILE_BTN`, `_ADJ_BTN`, `_MESH_BTN` (row1) and
    `_EMASK_BTN`, `_CMASK_BTN`, `_MMESH_BTN` (row2) are wrapped under a clickable header
    `EXED_IMAGE_ADV_HIT` + label `EXED_IMAGE_ADV_HDR` at y=-187 (h=22, w=460) in `image_ui.rs`.
    Header markup is `{font=dinpro_14_reg}{align=0}{max=452}{color=0xffffd54f}[+] ADVANCED` or
    `[-] ADVANCED`, localized via `EXED_IMAGE_ADVANCED` (`ADVANCED` / `ДОПОЛНИТЕЛЬНО`), default
    collapsed (`State.advanced_open=false`; reset on every editor entry). Clicking the hitbox
    toggles `advanced_open` and calls `apply_layout`; all seven buttons are hidden with
    `set_visible_with_glossary(false)` when collapsed and ignored in `handle_click_inner`.
  - Fixed 500x845 panel layout after the top block (unchanged sprites header/5 rows/target):
    header y=-187 (top -198, bottom -176), expanded button rows h=24 at y=-160 (top -172..-148)
    and y=-132 (-144..-120) with columns 4/3 unchanged; `fields_top` moves between
    `FIELDS_TOP_COLLAPSED=-168` and `FIELDS_TOP_EXPANDED=-114`. Relative to `fields_top`:
    field row centers = `fields_top + 12 + row*28`, anim header center = +154, search row center
    = +180, anim first row center = +206, anim row height=22, row step=23, footer center = +508
    (`anim_prev/next` x=+-150, page label x=0). Expanded footer bottom = +406 (16.5 margin to
    panel edge +422.5); collapsed +352. `apply_layout` repositions all custom elements +
    native field handles + captions on every toggle; unit test
    `advanced_layout_fits_the_fixed_image_panel` asserts ordering/gaps/fit.
  - Manual pages: `#PAGE_1`/`#PAGE_2` in both release and test-install `exted_*.seria` now carry
    English/Russian `IMAGE - ADVANCED` / `IMAGE - ADVANCED (MASK)` documentation of BACKGROUND,
    AUTOTILE, ADJUST, SHOW MESH, EDIT MASK, CLEAR MASK, MASK MESH; `#EXED_IMAGE_ADVANCED` added to
    both locale files, additions docs and `docs/localization_keys.tsv`.
- **New src/image_ui.rs:** keeps native numeric ED_IMAGE_* fields (sync/commit native),
  relayouts them in a 2-column grid with rich captions, parks native lists offscreen/hidden,
  hides defunct/redundant native buttons, and builds custom sprite rows (5 + pager + ADD/DEL),
  mask target controls, flag toggles, a live SEARCH field and 13-row paged animation picker.
  Animation names come from the global sorted vector  x1403ef3b8..0x1403ef3c0 populated by
  Media_CollectAndSortNames  x1400d25e0 (same source as legacy ED_IMAGE_IMAGES). New
  EXED_IMAGE_* captions added to both locale files + additions/tsv. `menu_ui.rs` restores the
  translucent MAIN TOOLS mesh fill (`BODY_MESH_RENDER=1`, `0x30ffffff`) and clears the title
  element's constructor-default `gui_std*` background strings/sprites before laying out its rich
  `{glossary=...}` caption (the default backgrounds drew the gray capsule behind MAIN TOOLS;
  the glossary markup itself is kept).

## Warnings / disclaimer modal dialogs (2026-12-18, probe54)

- **Native warning lookup (Ghidra + user data):** regular editor warning messages are localizable
  strings (`english.seria`/`russian.seria` in `dialogdecoder`): lines 3518-3521 are
  `CONSTRUCTOR_EXIT`, `CONSTRUCTOR_RESET`, `CONSTRUCTOR_LOAD`, `CONSTRUCTOR_OVERWRITE`; lines
  3522-3523 (`TO_EDITOR_BUTTON`, `CONSTRUCTOR`) are unused. `Editor_HandleEscapeKey` `0x14018a0fb`
  xrefs `CONSTRUCTOR_EXIT`; `GUI_ClickFunc` xrefs `CONSTRUCTOR_RESET` at `0x14013d6b1`,
  `CONSTRUCTOR_OVERWRITE` at `0x14013cf5d`, `CONSTRUCTOR_LOAD` at `0x14013d376`.
- `Gui_CreateConfirmDialog` `0x1401c32b0` signature (from call sites/decompile):
  `(EscadraName *name, EscadraName *text, const char *okKey, const char *noKey)`.
  It first calls `Gui_DestroyElementsByName(name)` then creates root GUI children
  `<name>_BLACK` (full-screen shade, `meshRender=1`, `meshColor=0xff555555`, opacity 0.5,
  stage 0x45), `<name>_PNL` (centred panel, with `<name>_TXT` rich-label child) and
  `<name>_YES` / `<name>_NO` buttons. Button captions come from `Gui_LookupStringByKey` on
  `okKey`/`noKey` (native keys `OK_BUTTON` / `CANCEL_BUTTON` exist at english.seria 110/111);
  buttons use `align=2`, fontcolor `0xffe2d7b3`. Regular editor passes warning text as an
  EscadraName containing markup prefix `{max=265}{font=dinpro_16_med}{color=4293056435}{align=2}`
  (`0xffe2d7b3` is appended as decimal by `Text_RightPadInteger`) + localized message.
- `Gui_DestroyElementsByName` `0x1401a9420(const char *prefix)` -> `Gui_FindElements(prefix, &vec,
  false)` prefix-matches and kills each GUI via vtable +0x48. Regular dialog names:
  `EDITOR_EXIT` (ESC; click ids `EDITOR_EXIT_YES`/`EDITOR_EXIT_NO`; YES destroys prefix then calls
  `0x140211220`, which our mod hooks with `exit_editor`), `EDITOR_RESET`, `EDITOR_LOAD`,
  `EDITOR_OVERWRITE` (+ `_YES`/`_NO` click ids in `GUI_ClickFunc`).
- Mod probe54/55 (`src/modal.rs`): reuse `Gui_CreateConfirmDialog` directly with dialog prefixes
  `EXED_CLEAR_SHIPS_CONFIRM` and `EXED_DISCLAIMER_CONFIRM` (children `_YES`/`_NO` handled in our
  `lib.rs::handle_click` before native `GUI_ClickFunc`). While a modal is active all clicks are
  consumed (underlying controls blocked) except `EDITOR_EXIT_YES/NO` which pass through to the
  existing native/exit handling. `OK_BUTTON`/`CANCEL_BUTTON` native labels become OK/CANCEL (en)
  or ДА/ОТМЕНА (ru) automatically.
- CLEAR SHIPS (`actions.rs`) now opens `EXED_CLEAR_SHIPS_CONFIRM` instead of clearing immediately;
  only `EXED_CLEAR_SHIPS_CONFIRM_YES` runs `actions::run_clear_ships_safely()` (destroy dialog
  first; cancel destroys dialog only). Warning text key `EXED_CLEAR_SHIPS_WARNING`.
- First-entry disclaimer (`modal::on_editor_entry` called after all `on_editor_gui` in
  `initialize_editor`): acceptance is runtime-only for the game process (`static DISCLAIMER_ACCEPTED:
  AtomicBool`), never written to `Config.ini` (probe54's `config.rs`/Config.ini write was removed
  in probe55 at user request). First entry per game launch shows `EXED_DISCLAIMER_CONFIRM` with
  localized key `EXED_DISCLAIMER_WARNING`; OK sets the in-memory flag, destroys the dialog and
  suppresses later editor entries until the game exits; CANCEL destroys the dialog, clears modal
  state and calls `exit_editor` (return to title; next entry asks again). `modal::reset()` on
  `finish_title_menu` clears only the open-dialog state, not the accepted flag.

## GEOMETRY tab additions (probe59, 2026-12-18)

- **Mesh object / serialization:** `Body+0x1b8` = `Mesh*` (direct pointer); `Mesh+0x48` = `float*` vertices (`x,y` pairs), `Mesh+0x50` = `int` count. `Mesh_SerializeToStream 0x14027efe0` writes `m_classname=Mesh`, `m_size=N`, then the raw floats; `Mesh_DeserializeFromStream 0x14027eb50` reads them raw. All 171 meshes in 1.163 `Libraries/parts.seria` are body-local absolute polygons centred on the part origin, NOT offsets from the previous point (user asked and chose body-local coords). `Mesh 0x14027e9e0` ctor. `Body_BuildEllipseMesh 0x14001c300` (the `handleBodyMesh_` of notes) builds a regular polygon; `Editor_GenerateMesh 0x1402016d0` passes MODUL `a*0.707*3.571425-0.05`, BOX `a*0.707/7`, CIRCLE `a*0.5/7`, `(int)b` vertices; 1 block = 25/7 = 3.571425 mesh units.
- **Pin ring and live editing:** `Gui_BuildImagePins 0x1400dbc40` creates one `ED_MESH_PIN` GUI body per mesh vertex (local vertex -> world through Body vtable `+0xe8` = `get_world_pos 0x140055af0`) and pushes a Link (stride 0x18, body pointer at +8) into pin ring `DAT_1403ef410..0x1403ef418`. Called from `Editor_SetMode` setup case 5 (`0x1400dc300`; sets `DAT_1403ef370 = 1`) and after CREATE MODUL/BOX/CIRCLE (`Gui_ClearElementListA` then `Gui_BuildImagePins`). `Editor_ArrangePinsByAngle 0x1400d37c0` (called from `Sound_UpdateMapInstruments 0x14013f4f0` at the `ED_MESH_PIN` branch `0x14013f6e3`, itself called from `GuiElement_ResetDragPosition 0x14012d600` when a pin drag ends) sorts pins by polar angle around the selected body centre, runs `Polygon_FixWinding 0x1400d3300`, converts each pin world -> body-local through Body vtable `+0xf8` (`Body_TransformPointFromWorld 0x14004a100`), writes mesh via `Node_SetPartArray 0x14001db50` (calls `Body_ComputeMeshBounds 0x140054720` via vtable `+0x1f8`), then if `Body+0x88` master node non-null calls vtable `+0x98` `Body_DestroyPhysics 0x140024f70` and `+0x90` `Body_Reflect 0x14004b010` to recreate the fixture.
- **Selectable mesh pins (native selection vector):** mesh pins are selectable (`ED_MESH_PIN` sets GUI selectable `+0xa3c = 1`; `Editor_ToggleSelectionAtPoint 0x1400dac70` accepts GUI-code nodes with selectable != 0). In pin modes 3..6 `DAT_1403ef370 = 1`, so selection toggles the alternate vector at `0x1403ef3a0` (sentinel returned by `0x1400db090`; `Gui_GetTopElementB 0x1400db0f0` reads it) while vector A `0x1403ef3d0` (`Gui_GetTopElementA 0x1400db0b0`) stays the edited block Body. Selected mesh point index = last selection entry whose body pointer matches a pin-ring entry. `Editor_MouseButtonHandler` mouse-up clears the active vector (`0x1400bbcaf`) only on paths that reach it; native editor selection persists as observed in play.
- **8-point limits (not a bitfield):** `Editor_CreateMeshPinAtCursor 0x1400c01d0` at `0x1400c0228` has `CMP RDX,8; JNC return 0` (refuses a 9th pin). `Body_CreateFixture 0x14004b530` clamps `count = min(mesh->m_size, 8)` before `b2PolygonShape_Set 0x140319aa0`; `b2PolygonShape` is a fixed 8-vertex struct (`m_vertices` +0x18, `m_normals` +0x58, `m_count` +0x98), so >8 vertices cannot be one fixture without overflow/rewrite; hence the half-mesh outline on 16-point circles. Probe59 caps `ED_MESH_CIRCLE_POINTS` slider max (`Gui+0xa88`) at 8.0 and clamps its value (`Gui+0xa80` via vtable `+0x2f0` = `Slider_SetValue`; `Slider_DragValueToCursor 0x14012e8d0` clamps to `+0xa84/+0xa88`).
- **`src/mesh_ui.rs` (probe59):** adds a GEOMETRY section below native controls (ED_MESH_PANEL is 500x845 centred local coords; native controls end near local y=-191): section header, `EXED_MESH_POINT_INDEX` label (`POINT: <idx> / <N>`, 0-based; `- / N` when none; amber selected / muted), `EXED_MESH_POINT_X`/`_Y` text fields (styled from native `ED_MESH_BOX_WIDTH`; `Gui+0xc98` editing flag checked before per-frame sync), `EXED_MESH_MEASURE` button, `EXED_MESH_AREA_RESULT`/`EXED_MESH_PERIM_RESULT` labels. Commit path: `stats::commit_property_edit 0x14012ec8b` wrapper checks `mesh_ui::owns_field(gui)` and calls `mesh_ui::commit_field(gui, value)` before Stats capture/apply; write uses Node_SetPartArray + physics refresh + pin reposition (vtable `+0xe8` + `setXposYpos 0x1400520b0`). Area/perimeter computed only in click handler (shoelace area, closed perimeter; mesh units and blocks via 3.571425). `stats::selected_bodies` skips GUI-coded nodes (`code & 0x4000f == 0x4000f`) so mesh pins in the active selection vector cannot reach OL.seria commit code. Custom keys `EXED_MESH_SECTION/POINT/X/Y/MEASURE/AREA/PERIMETER/UNIT2/BLOCK2/UNIT1/BLOCK1` added to locale files/docs; tests 28 pass; probe59 DLL 751616 B SHA-256 `D6F5B9DC7F6454235461F0A30736AA1D868516520853804B33BA314F7B22CE25`.

- **Probe60 (2026-12-18):** point index display changed to `index / (count - 1)` (0-based index over max index; `- / N-1` when none). Probe60 DLL 751616 B SHA-256 `851BA3FD0DC2E56BBE25A7B3F7E95D7E5718E503EFBC35591A68761F4DF0E148`.
- **Concavity is destroyed by `Polygon_FixWinding 0x1400d3300`:** called in a `do { } while (!Polygon_FixWinding(...))` loop by `Editor_ArrangePinsByAngle 0x1400d37c0` (after sorting pins by polar angle around body centre). For each triple `(v[i-1], v[i], v[i+1])` with a negative signed `atan2` turn it rotates the middle vertex `v[i]` around `v[i-1]` by `-(angle + 0.001)` (sets `v[i] = rot(v[i]-v[i-1], -(angle+0.001)) + v[i-1]`) and returns 0; repeats until every turn is positive (strictly convex CCW). This is why concave pin drags snap the point or its neighbours convex. The engine also builds a single convex `b2PolygonShape` fixture per body (`Body_CreateFixture 0x14004b530`), so convexity is assumed downstream; mesh_ui coordinate writes bypass ArrangePinsByAngle and can temporarily store a concave polygon, but the next pin drag re-convexifies it.

## Merged hf_multi_joint (probe61, 2026-12-19)

- `src/multi_joint.rs` carries `hf_multi_joint` v1.1.0 into this DLL for Steam 1.163 only (the mod's version gate rejects 1.151).
- **Mount fix:** function-entry detour at `Body_IsMountedOrPaired 0x1402dd230`; first 5 bytes (`48 83 79 58 00`, whole `CMP qword [RCX+0x58],0`) are replaced (not replayed) by `SUB RSP,8; call is_mounted_or_paired; ADD RSP,8; RET` (function entry RSP 8 mod 16; callback returns the bool in AL). Install verifies the 11-byte entry probe `48 83 79 58 00 0f 85 9c 00 00 00` and the 1.163 `m_slots` offset bytes `50 03 00 00` at entry+41. Callback reads Slot `+0x58` occupant, `+0x70` owner body, `+0xb8` mask; host `Body+0x350..0x358` slot vector; same rules as `hf_multi_joint` v1.1.0 `mount::blocks`: joint slots (`0x180` set) ignore occupied joint siblings but are blocked by occupied rigid interior slots (`0x40` set, `0x180` clear); rigid interior slots are blocked by occupied `0x180` siblings; slots without `0x40` (edges `5`, legs `274/282`) are never blocked by siblings.
- **Power fix:** in-place 7-byte overwrite `0x140080086`: `C6 83 14 08 00 00 00` -> `C6 83 14 08 00 00 01` (`Creature_CalculateStats` marks every part power-connected on reset). If bytes already equal the patched form, logged and skipped; if different from both, logged error and skipped.
- Both staged on the existing `PatchSession` before `install_permanently` via `multi_joint::install(&mut patches)`. No config file (always on); `Modloader/config/multi_joint.json` is ignored. Test install standalone `hf_multi_joint.dll` renamed `.disabled`; keep only one active copy to avoid source-byte mismatch/overlap.
- Probe61 DLL 755200 B SHA-256 `48E4C911EFB77C33F10DD57234EB292AEB13130E4893C322F877A8BFD4AD9621`; 36 unit tests pass.

## COUPLINGS tools + plug-n-play part modules (probe62, 2026-12-19)

- **Runtime Slot record (verified in Ghidra):** 0xc0 bytes; `+0x48`/`+0x4c` = body-local position (serialized as `m_position.x/y`); `+0x84`/`+0x85` = `is_master`/`is_slave`; `+0xb8` qword = `m_type`; `+0x68` link / `+0x70` owner body pointer (set by `SetLink` in `Editor_CreateSlotEntry 0x14001bca0`); Body slot vector `Body+0x350..0x358` (8-byte Slot* entries); `Editor_CreateSlotEntry(body, x_local, y_local, m_type, master, slave)` appends slot and ORs `m_type` into `Body+0x368`.
- **Slot pin ring / selection:** `Editor_SetMode` case 6 (`0x1400dca5a`) calls `Editor_CreateSlotPinElements 0x1400dbf60(body)` for last selected Body (vector A `0x1403ef3d0`); creates `ED_SLOT_PIN` per slot in body slot order, local position `+0x48/+0x4c` -> world via body vtable `+0xe8`, sets `guiI1 = m_type | (M?0x200000:0) | (S?0x400000:0)`, appends Link (stride 0x18, pin pointer at +8) to slot pin ring `0x1403ef3e8..0x1403ef3f0`. Sets `DAT_1403ef370=1` so `Editor_ToggleSelectionAtPoint 0x1400dac70` toggles selected pins in active vector `0x1403ef3a0` (`0x1400db090` returns active sentinel). `Editor_ClearSlotPins 0x1400ddbd0` clears ring/pins.
- **Rebuild direction:** `Editor_RebuildSlotPins 0x1400d3dd0` (called by type buttons `1..12`, `M`, `S` in `GUI_ClickFunc`) and `Editor_RefreshSlotPinsForBody 0x1400d4140` (called by `Editor_HandleMeshSlotClick 0x14012d410` for `ED_SLOT_PIN` after Roster_PruneEmpty) rebuild one body's slots FROM the current pins: clear body slots, read each pin's world position +0x128/+0x12c, convert world->local via body vtable `+0xf8`, `Editor_CreateSlotEntry` with `mask = guiI1 & 0xfffff`, master/slave bits 21/22, set pin background `slot_pin`/`slot_pin_master`/`slot_pin_slave`. Clicking type button XORs bit on selected pin (likely `[selected pin+0xc00]` via `0x140049e00`) then calls RebuildSlotPins.
- **Moved couplings did not persist - root cause and fix:** dragging a slot pin only moves GUI `+0x128/+0x12c`. On drag end `GuiElement_ResetDragPosition 0x14012d600` calls `Sound_UpdateMapInstruments 0x14013f4f0`, which handles `ED_IMAGE_PIN` -> `Editor_SyncMapPinToSelectedSprite`, `ED_SUB_PIN` -> `Editor_PositionSubListEntryAtPin`, `ED_MESH_PIN` -> `Editor_ArrangePinsByAngle`, but has no `ED_SLOT_PIN` branch, so `Slot+0x48/+0x4c` never changed. Fix: `src/slots_ui.rs` detours `0x14013f535` (`LEA RBX,[RDX+0xa40]`, bytes `48 8d 9a 40 0a 00 00`, 7 bytes, inside `Sound_UpdateMapInstruments` after the GUI code-mask check) with a CallBridge (Aligned16, flags Preserve) calling `on_drag_reset(RCX=ctx, RDX=element)` before replaying the LEA and resuming; callback checks `name_is(element, "ED_SLOT_PIN")`, finds pin index in ring, gets `top_body()` (`0x1400db0b0` last vector A body), slot at that index, slot owner `Slot+0x70` (fallback top body), converts pin world `+0x128/+0x12c` -> local via owner vtable `+0xf8`, writes `Slot+0x48/+0x4c`. Hook install verifies the 7 site bytes; mismatch logs error and skips.
- **COUPLINGS UI (`src/slots_ui.rs`):** `ED_SLOTS_PANEL` is 500x845 local-centred; native children end near y=-257.5 (width/height sliders -376.5/-354.5, preset buttons y=-315, type buttons y=-270 x=-222.5 step 27, M/S at 101.5/128.5). Custom controls placed below: section header `EXED_SLOTS_SECTION` y=-230, index label `EXED_SLOTS_INDEX` y=-204 (`COUPLING: index / (count-1)`; `- / max` when none, `-` when 0 slots; amber selected/muted), captions `EXED_SLOTS_X_CAP`/`_Y_CAP` and fields `EXED_SLOTS_POINT_X`/`_Y` at y=-170 (same geometry as GEOMETRY fields; template `ED_MESH_BOX_WIDTH`, editing flag `+0xc98` checked in per-frame sync), `EXED_SLOTS_ADD_BTN` button y=-128. Click handled via `slots_ui::handle_click` from `lib.rs::handle_click`; commit routed from `stats::commit_property_edit` wrapper (`slots_ui::owns_field`/`commit_field`; native commit skipped, no Stats capture) -> writes slot local position and repositions pin world via owner vtable `+0xe8` + `engine::place` (`0x1400520b0`). Per-frame `slots_ui::tick()` updates index label/fields; `slots_ui::cleanup()` on title exit.
- **Add coupling button:** `Editor_CreateSlotEntry(body, 0.0, 0.0, 0, 1, 1)` (origin local `(0,0)`, `m_type=0` no type bits, M=1 S=1 canonical wildcard). Then if `DAT_1403ef370 != 0` clear pin selection vector `0x1403ef3a0` via `Link_ClearVector 0x1400c2400`, call `Editor_ClearSlotPins 0x1400ddbd0`, then `Editor_CreateSlotPinElements 0x1400dbf60(body)` (same sequence ClickFunc uses after preset generation). `Slot_SerializeToStream` omits `m_type` when 0 and omits `is_master`/`is_slave` when 1, so the new slot serializes as wildcard M=1/S=1 with type 0 and deserializes back with defaults 0/true/true; note `m_type=0` intersects no other slot until type bits are enabled.
- **New locale keys (probe62):** `EXED_SLOTS_TOOLS` (COUPLING TOOLS), `EXED_SLOTS_COUPLING` (COUPLING), `EXED_SLOTS_X` (X), `EXED_SLOTS_Y` (Y), `EXED_SLOTS_ADD` (ADD COUPLING); assets/docs updated; previous probe59 Russian `EXED_MESH_*` placeholders in repo release asset/docs replaced with proper Russian (matching the test-install values).
- **Plug-n-play part modules (`src/modules.rs`):** `modules::merge_on_startup()` called from mod `init()` after hook install; runs before game `preload_libraries`. Scans `Modloader/assets/modules/**/*.seria` recursively (skips dotfiles/dirs), parses line-based `.seria` brace blocks (UTF-8, BOM stripped, trimmed lines): accepts full library exports (wrapper Node/ObjectsLibrary scanned) or raw cutouts with/without `m_children=15` / `m_stats=2051` marker lines; extracts `Body` and `Stats` blocks directly carrying `m_oid`; invalid braces/UTF-8 or `Body`/`Stats` without `m_oid` rejects that whole file with log and is skipped; duplicate OID inside a file or already provided by an earlier module is ignored with warn; blocks kept first-wins sorted by lowercase relative path.
- **Module merge/persistence:** `Libraries/parts.seria` gets missing `Body` blocks appended before root `}` as `m_children=<m_code>` (fallback 15) + block; `Libraries/OL.seria` gets missing `Stats` blocks as `m_stats=<m_code>` (fallback 2051) + block; existing OIDs always win (log warn unless owned via manifest). Manifest `Modloader/assets/.exted_modules_manifest.tsv` lines `parts|ol<TAB>oid<TAB>module` records injected OIDs; on startup manifest OIDs no longer provided by current modules are removed from library by direct child block + preceding marker line, then dropped from manifest. Owned missing OIDs are re-injected; existing owner entries preserved; failed library merge preserves old manifest entries. Writes via temp `.exted_modules_tmp`, sync, backup `.exted_modules.bak`, rename; manifest temp `.exted_modules_manifest.tsv.tmp`; no files touched if no module files and no manifest. Logs orphan warnings for `Body` without `Stats` and vice versa.
- **Tests/build (probe62):** 47 unit tests pass (`cargo test --locked`; new slots_ui format/index/default/hook-byte tests and modules parser/merge/manifest tests plus temp-cwd filesystem merge/idempotence/removal test). Release DLL 962048 B SHA-256 `DCD3C6B07968D6023A27E5C1F312FDE0C7072129D1FB4802914193CA662D54E3`; probe62 active in test install with probe61 `.disabled`; release DLL/assets updated.

## Part module merger relocation (2026-12-19, probe63 / media loader probe2)

- `src/modules.rs` was moved from `hf_extended_editor` to `hf_media_loader`; `modules::merge_on_startup(root: &Path)` takes the game root (`game_root()` = running-exe parent) and joins all `Libraries/...` and `Modloader/assets/...` paths from it. `hf_media_loader::init()` calls it before `ensure_media_includes()`/`hold_until_closed()`, so module merging still runs on a launch that freezes for a new `.res` Include. Manifest/backup/temp names stay `.exted_modules_manifest.tsv` / `.exted_modules.bak` / `.exted_modules_tmp`. `hf_extended_editor` probe63 no longer contains module-merging code (40 tests); `hf_media_loader` probe2 has 10 tests (3 asset + 7 module). Old `hf_media_loader_v0.1.0.dll` disabled in test install, active `hf_media_loader_v0.1.0_probe2.dll` (358912 B SHA-256 `319141FD24A6150D3AFF6EF5E98E95D35F21E2AD49583F215CBC41281B2F3EB0`); active editor `hf_extended_editor_v0.2.2_probe63.dll` (788480 B SHA-256 `030EEE4C4D280F94F079072A8BE52DC939F8FF393A3A7F08042ECDF3C14FEE18`).

## Probe64 fixes: modal stack args + module disk-write note (2026-12-19)

- **Invisible first-entry disclaimer (probe63 regression):** `modal.rs::show_confirm_dialog` called `Gui_CreateConfirmDialog 0x1401c32b0` through a 4-argument fn pointer, omitting stack args `panelX`/`panelY` (`float`, caller stack slots `[RSP+0x20]` / `[RSP+0x28]`; callee reads them at `[RBP+0x77]`/`[RBP+0x7f]` because `RBP = entryRSP - 0x4f`). Garbage panel position moved `_PNL`/`_TXT`/`_YES`/`_NO` offscreen while the full-screen `_BLACK` shade still drew and modal click handling still blocked input. Probe64 passes `0.0, 0.0` explicitly (same as `Editor_HandleEscapeKey` call site `0x14018a3f8`; other native dialogs use `0.0, 110.0`). Diagnostic log lines now print `engine::describe` of each created `EXED_*_CONFIRM_*` element.
- **Part modules write to disk:** `hf_media_loader::modules::merge_on_startup(root)` appends Body/Stats blocks directly into `Libraries/parts.seria` / `Libraries/OL.seria` on disk at init (temp `.exted_modules_tmp`, sync, `.exted_modules.bak`, rename) before game library preload; no memory-only merge exists. Only log wording changed to `wrote N module OID(s) into library`. Probe64 editor DLL 791552 B SHA-256 `297609DE12A1C9E6B64ABB54AF0A566175F6D7D338F37FA3440615E7EFDCB4C2`; media loader probe3 358912 B SHA-256 `1DE7A6DCAD7B4DD9CBACB9C766D8EA579331C53A0FF6593991A4932DC821E118`.

## Probe65: COUPLINGS mode/ring hardening (2026-12-19)

- `Editor_SetMode 0x1400dc300` head bytes `48 8b c4 48 89 58 08` (`MOV RAX,RSP; MOV [RAX+8],RBX`, 7 bytes) are detoured (entry RSP 8 mod 16 -> `Offset8`, `FlagPolicy::Preserve`) to `slots_ui::on_set_mode_entry(new_mode)` which logs old mode (`DAT_1403ef36c`), requested mode, `top_body`, slot count and slot-pin ring begin/end/cap/entries, then sanitizes the ring when old or new mode is 6.
- `slots_ui::sanitize_slot_pin_ring`: validates every ring Link's pin pointer (`readable(pin,0x50)`, code mask `[pin+0x28]&0x4000f==0x4000f`, readable non-null vtable+0x48, state `[pin+0x48]!=0`). Fast path no-op when all valid. If bad entries exist: every valid pin is killed via vtable+0x48 (`Body_Kill`), its Link unlinked via `Link_UnlinkFromNode 0x140194d20`, bad Links skipped, ring end (`0x1403ef3f0`) reset to begin (`0x1403ef3e8`). Prevents `Editor_SetMode` teardown case 6 (`0x1400dc5a5 MOV RAX,[RCX]`) from dereferencing a dead/null pin (probe64 play crash at error.log `400DC5A5`).
- Stale mode-6 lock: clicking `ED_OBJECT` (main EDIT) or hiding the tool panel without switching tabs leaves `DAT_1403ef36c=6` and pins visible while parts stop being selectable (`Sound_UpdateRadioBandNoises` skips `Editor_SetMode(0)` for `ED_OBJECT`). `slots_ui::tick` now sees `mode==6 && state(ED_SLOTS_PANEL)!=2`, sanitizes the ring and calls `Editor_SetMode(0)` itself.
- ADD COUPLING additive check: MAIN TOOLS -> NEW PART clones `MDL_FERMA1X1_01`, whose serialized slots are 4x `m_type=5` (M/S both, sides) + 1x `m_type=1097` (master-only, center). `add_coupling` appends exactly one slot (local 0,0, `m_type=0`, M=1,S=1); probe64 log `slots=5->6` confirms. Probe65 logs ring before/after clear and after `Editor_CreateSlotPinElements`.
- Probe65 editor DLL 802304 B SHA-256 `8AF9B21142F6E6631D09A28298BBD37E9F8DB7B2E1B72B33B6C270723E474F30`; 41 unit tests pass. Media loader active probe3 unchanged.


## Probe69: title EXTENDED EDITOR button 3px right (2026-12-19)

- `menu.rs` `TITLE_X` -249.0 -> -246.0 (screen centre x 711 -> 714) moves the title button hitbox and its `title_exteditor` animation centre 3px right together; animation asset untouched. Probe69 DLL 802304 B SHA-256 `B155D4014DD326349A10E0C6AE221E5199693AF76847DDB90BC6F0AEE004C762`; 41 tests pass.


## Probe72: ctrl+LMB single-pick in NEW/OTHER PARTS (2026-12-19)

- library_ui.rs::full_stack_mode_for_tab: tabs 0 (PART MENUS), 1 (NEW PARTS), 2 (OTHER PARTS) use FULL_STACK_SINGLE (ctrl+LMB returns 1, identical to a normal single pick); only tab 3 (ALL PARTS, and search which switches to tab 3) uses FULL_STACK_TAKE (native full-stack count). Removed the probe38 probe40 clone-copy path (prototype count doubling / FULL_STACK_COPY / BODY_BLUEPRINT_FLAG), which left the library count unchanged and let place-back duplicate stacks without bound. Test ctrl_lmb_takes_full_stack_only_in_all_parts; 42 tests pass; probe72 DLL 802304 B SHA-256 E6E9B7D11E039C12EB16611052D0211FF90D6A8654037C014122EEF28AE143B3.


## Skirmish / PVP modes and level editing research (2026-12-19, read-only; phase 4 not yet implemented)

Dense notes: `hf_notes/docs/findings/strategy/skirmish-mode.md` (phases 1-2) and
`hf_notes/docs/findings/engine/ship-design-migration.md` (phase 3). No code changed by this pass.

- New 1.163 scripts in `Scene_UpdateLevelScript 0x1402ac970`, branch test addresses:
  `SCR_PRESELECT_SKIRMISH 0x1402b1f08`, `SCR_PRESELECT_SKIRMISH_PVP 0x1402b2374`,
  `SCR_EDITOR_SKIRMISH 0x1402b3764`, `SCR_CITY_GENERATED_SKIRMISH 0x1402bfdc0`,
  `SCR_COMBAT_SKIRMISH 0x1402c3c78`, `SCR_COMBAT_SKIRMISH_PVP 0x1402c44c4`. State dispatch tables:
  city-skirmish `0x1402c7844/0x1402c7874`, combat-skirmish `0x1402c78dc/0x1402c78f8`, PVP
  `0x1402c7960/0x1402c797c` (dword offsets / byte indices). Title states 30/40/50
  (`0x1402add50`/`0x1402adda9`/`0x1402addff`) enter skirmish.
- `SetSkirmishFlagsFromLevelName 0x1402db350`: file-name check sets `0x147fc6f80` (skirmish
  profile / `SavesSkirmish/`) for `EditorSkirmish.seria`, `CombatSkirmish.seria`,
  `PreselectSkirmish.seria`, `City_generatedSkirmish.seria`; sets `0x147fc6f81` (PVP/hot-seat)
  for `CombatSkirmishPVP.seria`, `PreselectSkirmishPVP.seria`. PVP levels leave `0x147fc6f80=0`.
  `EditorSkirmish.seria` is loaded by `Scene_LoadMapSeria 0x140225136`, from Title state 40
  (`Scene_LoadMapSeria(NULL)` when skirmish progress `profile+0x118 >= 0`) and from
  `Scene_UpdateLevelScript` at `0x1402c0423`, `0x1402c1205`, `0x1402c1e11`, `0x1402c1e98`,
  `0x1402c448e`.
- `SCR_EDITOR_SKIRMISH` is **not** an editor mode and not level editing: it is the skirmish
  shipworks screen. It picks the first non-evac ship of `PLAYER_ESCADRA`, calls
  `0x1400beea0(ECX=0, DL=1, R8B=0)` (`inMenu=0, reset_view=1, constructor_mode=0`) = the
  in-campaign `ED_SHPWRK_*` shipworks path on `Libraries/parts.seria`, spawns the ship
  (`0x1402672c0`), `Profile_SetPlayerShip`, `0x1402410b0`, `Editor_StartTestGame 0x1400da8b0`
  (fills editor state HistoryDesign/inventory/trade/cash), `Shipworks_BuildResultCards`.
  If no ship: `Profile_DeleteAndSave(1,-1,flag2=0)` (campaign list - quirk) + `Gui_BuildQuitMenu(2)`.
  Skirmish labels in `Shipworks_BuildShopScreen` (`SKIRMISH_BUY_SHIPS`,
  `SKIRMISH_HIRE_CAPTAIN`); `ED_SHPWRK_BUY_SHIPS` click at `0x14013896c` calls
  `Preselect_BuildShipCardScreen` with `SCR_EDITOR_SKIRMISH` (BACK not focusable, DONE ->
  `0x1401bc6b0`); `ED_SHPWRK_HIRE_CAPTAIN` dialog increments `profile+0x5e0 totalCaptains`.
  `City_EnterShipworks 0x140211220` in skirmish mode clears vectors and loads
  `CombatSkirmish.seria` (`0x14021133a`); callers `ClickFunc 0x140139c32` (`ED_SHPWRK_EXIT`),
  `0x14013e09b` (`EDITOR_EXIT_YES`), `Editor_HandleEscapeKey`. This is the "leave shipworks ->
  next battle" link.
- Skirmish flow: Title `TITLE_SKIRMISH` -> `Gui_BuildSkirmishSlotScreen`; `TITLE_SLOT_SKIRMISH`:
  fresh (`profile+0x118 < 0`) -> `Scene_ExitToHall` -> `PreselectSkirmish.seria`; in-progress ->
  `Scene_LoadMapSeria(NULL)` -> `EditorSkirmish.seria`. `TITLE_SKIRMISH_PVP` -> state 50 ->
  `PreselectSkirmishPVP.seria`. Preselect states: 0 builds cards
  (`Preselect_BuildShipCardScreen 0x1401c0dc0`), 1 tick, 100 (PRESELECT_DONE sets `0x64`)
  collects `PRESELECT_DECK`, 200 creates fleets (`Fleet_CreateEscadraFromShips`, side 1.0 SP;
  PVP first +1 then -1) and loads `CombatSkirmish(.PVP).seria`. PVP loops `[0x147fc73a0]` until
  `profile+0xa8` players (`PRESELECT_NPLAYERS` cycles `+0xa8` 1..4, min 2 in PVP).
- `CombatSkirmish` reuses `SCR_COMBAT` generator/shared code: state 0 ground = 10000 wide,
  random seed/params, `generateCityLandscape`; state 1 -> `0x1402c31b0` (`SCR_COMBAT` setup
  `0x1402cdaf0`); state 2 `0x1402cc7e0`; state 3 `0x1402ce8f0`, adds `[0x147fc6fc0]` to
  `profile+0x2a8`, healthy survivor (`m_landing=1`) -> `City_generatedSkirmish.seria` else
  `EditorSkirmish.seria`; state 100 -> `Profile_DeleteAndSave(1,[0x147fc6878],1)` (reset
  skirmish profile + Title). PVP state 0 builds `buildPrecombatScreen 0x1402d7620` (the 4-column
  PVP pre-combat screen; OK -> `hotseatPrecombatOk 0x1402d8ee0`); state 1 -> `0x1402cdfb0`
  PVP setup; states 2/3 `0x1402cce70`/`0x1402ceee0`; round++ to 5 then `PreselectSkirmishPVP`.
  `City_generatedSkirmish` is the between-wave landing/city hub (7000 ground, city props,
  `LANDING_COUNT`, `NOT_ENOUGH_FUEL`); states 5/11 load `EditorSkirmish.seria`.
- `Combat_test.seria`/`SCR_COMBAT_TEST` has no file-name loader in 1.163 (legacy branch
  `0x1402c4848`). `EDC_TEST_FIGHT` (`ClickFunc 0x14013d7b7`) loads
  `Objects/Designs/Test/<id>.seria` via `0x14024d960`, builds enemy via `Fleet_BuildShopOffer
  0x140206950`, sets `0x147fc6fb6=1`, queues `Combat.seria` (`SCR_COMBAT`).
  `Combat_modded.seria` = custom `SCR_COMBAT` level: `LEVEL_ROOT` `m_children=15` holding 42
  static `Body`/`Mesh` objects (`m_state=2`, `m_density=0`, `m_health=1e10`, `m_layer=0`,
  `m_scale=7`, `m_z=1.6`), bounds 3000x2000, no terrain keys. A level's objects are simply
  `Body` nodes under `m_world` (`LEVEL_ROOT`); scene code still generates terrain/ground unless
  the script/setup changes. Phase 4 (export current editor world as level `.seria` / play a
  custom combat map) should start from that representation.
- `migrateShipDesigns 0x14023cd00` (caller `PreLoadLibraries 0x140234903`): version gate
  `CORE_LAST_LOADED_VERSION` (`0x1403c13d0`, Config.ini) vs `GetGameVersionString "%.2f"`
  (`GameVersionFloat 0x1403c0de0` -> "1.16"); `initGame` stamps the new version and writes
  Config.ini at `0x1401acfec..0x1401ad031` (`WriteConfigIniFile 0x14024d520`). When mismatched it
  copies `Ships/*` to `Ships_backup/`, then per `Ships/*.seria`: `LoadSeriaFile`,
  `Ship_RecreateFromDesign 0x14023a460` (old `memmoveMAIN`, full rebuild from `parts.seria`
  prototypes + slot validation; vanilla zeroes `m_angle` for prototype `m_ed_rotate==0`;
  hf_ship_rotation patches the `Shipyard_RotatePart` call at `0x14023c0b5`), fallback
  `Ship_RecreateFromBackup 0x14023c820` (loaded node, not the backup folder), logs
  `Error in ship conversion` / `Error in light ship conversion`, refresh card stats and
  `Creature_CalculateStats`, `ISerializable_SerializeToFile 0x14024e3e0` back to the file.
  No `migrat` locale string in 1.163/1.151 exes/dialogs; the localized text is
  `#RECREATE_SHIP_VERSION_COMPATIBLE` ("Compatible with version") written as
  `versionCompatibility=... 1.15` (83 of 163's `Ships/*.seria`; one 1.16). Current test install
  Config `1.16` equals the build -> runs only after a version mismatch (e.g. copied 1.151
  Config `1.15`); `Ships_backup/` is empty in both test installs. Extended-editor ship saves
  live in `Ships/` and would be rewritten by such a migration (ids re-randomized, stats/card
  refreshed, `versionCompatibility` stamped; multi-joint/custom-layout ships may fall back).
- Native level-editing scripts checked for the phase-4 question: `SCR_LEVEL_EDIT`
  (`0x1402bbc26`, state 0 only: sets 7000 landscape params, `generateCityLandscape(1,0,0.7)`,
  `INC` state; no GUI/loader) and `SCR_EMPTYWORLD` (`0x1402bbcf3`, state 0 only:
  `[0x143a119d0]=9`, `generateCityLandscape(0,1,0.7)`, `INC`) are dead shells; `SCR_BUILDER`
  (`0x1402bbd41`) is the campaign Intrepid construction sequence (strings "Intrepid",
  "Intrepid Mk2/Mk3"; `0x1401b5e60`, `[0x147fc7370]` steps), not a map editor. `Level_Edit.seria`
  and `Builder.seria` file names have no code references. `ED_SAVELOAD_SAVE` uses
  `APP::SaveVolume 0x14024ecc0` into `Ships/<name>.seria` (Node wrapper; candidate to serialize
  world bodies for an exporter). Native `Level_TeardownAndSave 0x14024e6d0` (called by
  `SomethingPreTask 0x140286ef1` when `SetLevelSeriaToLoad`'s 3rd arg `0x143a11908` is non-zero)
  destroys live creatures, then `ISerializable_SerializeToFile(LevelSingleton,
  "Data/Levels/<name>")` (`0x14024ec3d`) - destructive, not safe as-is in the editor.
  Level load: `SetLevelSeriaToLoad 0x14025afd0` -> `SomethingPreTask 0x140286e40` ->
  `reload_sg 0x140240b90` -> `LoadSeriaFile(LevelSingleton, "Data/Levels/"+name)` +
  `Level::Load 0x1402d4270`.
- Phase 4 (level export / play custom map) **not implemented yet**; design options recorded in
  `hf_notes/docs/findings/strategy/skirmish-mode.md` §8b.



## PROPERTIES PRICE caption + RESOURCES list fixes (2026-12-21, probe73)

- PRICE caption overlap: `prop_ui` moves each native caption from `GUI_TEXT` to a generated rich label `EXED_PROP_CAP_<index>` and clears `GUI_TEXT`. `price.rs` still wrote `GUI_TEXT` from `label_row` / `begin_edit` / `finish_edit` (`OL PRICE`, `SELECT ONE PART`, `OL PRICE SAVED`, `OL PRICE: ERROR`), so the native plain caption drew over the generated caption. `prop_ui::set_field_caption` now relayouts the generated caption and reapplies the accordion layout; `price.rs::set_caption` calls it (falling back to `GUI_TEXT` only before the accordion state exists during the builder pass).
- RESOURCES `+`/`-` no-op: `ED_PROP_RESOURCES` is a `List` built with `withMinis=1` at `0x1400c99d4` (populated rows get `list_remove`; the empty row gets `list_add`). `List_SetupSliderRows` gives populated-row minis value `index >= 0` and gives the `+` row value `-1`. `GUI_ClickFunc` sends the `>= 0` branch to `ClickFunc_ListMiniDispatch` `0x1401404b0` (only `ED_PROP_ELOGICS`/`ED_IMAGE_SPRITES`/`ED_SUB_LIST`) and takes the negative branch at `0x14012f315..` for `-1` (only `ED_PROP_ELOGICS` add / `ED_IMAGE_SPRITES` add). Probe73 hooked only the first call site, so `-` worked while `+` stayed dead. Probe74 handles both: `stats::list_mini_dispatch` at `0x14012f442` (5 bytes) removes `m_resources[index]` for positive `ED_PROP_RESOURCES` clicks; `stats::list_mini_add` detours `0x14012f343` (`ADD RBX,0xa40`, 7 bytes) before the negative-branch identifier checks, adds via native `IntVector_ResizeZeroFill` `0x140081fa0` + default resource id `10` (hull) for `ED_PROP_RESOURCES`, and jumps to `GUI_ClickFunc`'s return path `0x14013e3fe`; other lists replay the original instruction. Both resolve last selected Body `0x1400db0b0` -> `GetStats(body+0x188)`, mark `DIRTY` so `OL.seria` saves on editor exit.
- Probe75 root-cause corrections: the probe74 add called IntVector_ResizeZeroFill at the typo address  x14081fa0 (real function  x140081fa0), so an existing-Stats + click jumped into unmapped memory and the game hung; it also refused to add when a freshly created DUMMYPART_01 Body still had part_index=-1. Probe75 uses the native CVec<int> append VectorStride4_InsertValue  x1400127f0 (validated header, insert at end), resolves or creates/links the selected Body''s Stats via ensure_stats_records before appending, and reads the appended id from the ED_PROP_RESOURCE value string (+0xa60, non-negative integer) with hull 10 fallback when empty.
## GEOMETRY distance calculator (probe76, 2026-12-24)

- `src/mesh_ui.rs`: added a DISTANCE section below the AREA / PERIMETER results on `ED_MESH_PANEL`: header `EXED_MESH_DISTANCE_SECTION_HDR` (`DISTANCE`, y=16), captions `EXED_MESH_INDEX_1_CAP`/`_2_CAP` (`INDEX 1`/`INDEX 2`, y=46, width 74) with text fields `EXED_MESH_INDEX_1_FIELD`/`_2_FIELD` (width 80, initial values `0`/`1`, styled from `ED_MESH_BOX_WIDTH`), button `EXED_MESH_DISTANCE_BTN` (`DISTANCE`, y=84, same 260x30 geometry and x=-100 as measure), and result label `EXED_MESH_DISTANCE_RESULT` (y=120).
- `measure_distance` runs only on LMB click of `EXED_MESH_DISTANCE_BTN`; reads the two field text strings via `Gui+0xa60`, parses non-negative base-10 0-based mesh indices (`parse_mesh_index`), bounds-checks against `mesh_count(top_body())`, computes `point_distance` (Euclidean in body-local mesh units), formats `DISTANCE: <d> mesh units (<d/3.571425> blocks)` using `EXED_MESH_UNIT1`/`EXED_MESH_BLOCK1`, logs `GEOMETRY distance ...`; invalid/out-of-range indexes display `DISTANCE: -` and log a warning. Changing selected body clears the result label; index fields are not overwritten by tick.
- Index fields are included in `owns_field` (fast custom commit path) and `commit_field` is a no-op for them; they never edit mesh vertices or Stats. New keys `EXED_MESH_DISTANCE_SECTION`, `EXED_MESH_INDEX_1`, `EXED_MESH_INDEX_2`, `EXED_MESH_DISTANCE` added to release/test-install locale files and docs; 45 tests pass; probe76 DLL 823808 B SHA-256 `EA7563A9DBEC60572702B4989608ABA9ED27843091D727C3D2E6D09A1C29E891` at workspace root and active in `163 Highfleet\Modloader\mods\hf_extended_editor_v0.2.2_probe76.dll` (probe75 renamed `.disabled`).
## GEOMETRY px outputs (probe77, 2026-12-24)

- User ask: add pixel output to the GEOMETRY results, using `25 px` per block; add it to AREA / PERIMETER too.
- `src/mesh_ui.rs`: `PIXELS_PER_BLOCK = 25.0`; `length_in_pixels(units) = length_in_blocks(units) * 25.0`; `area_in_pixels2(units) = area_in_blocks(units) * 625.0`. Outputs now append `, <value> px` (perimeter, distance) and `, <value> px^2` (area) inside the existing parentheses: `AREA: <u^2> mesh units^2 (<b^2> blocks^2, <px^2> px^2)`, `PERIMETER: <u> mesh units (<b> blocks, <px> px)`, `DISTANCE: <u> mesh units (<b> blocks, <px> px)`; logs also print px/px^2.
- Keys `EXED_MESH_PX` (`px` / Russian `пкс`) and `EXED_MESH_PX2` (`px^2` / `пкс^2`) added to release/test-install locale files and docs; UTF-8 without BOM. Tests 45 pass (block conversion checks 1 block^2 = 625 px^2 and perimeter 100 px); probe77 DLL 826880 B SHA-256 `3E6FE133B53686B5EB3B7AB45270F703C5C19B3489A029FA6C78050FB9F94B32` at workspace root and active in `163 Highfleet\Modloader\mods\hf_extended_editor_v0.2.2_probe77.dll` (probe76 renamed `.disabled`).