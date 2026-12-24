# Extended Editor localization keys

Captions are resolved in this order:

1. the mod's locale files (`Modloader/assets/exted_<language>.seria`):
   `#KEY<TAB>value`,
2. the vanilla language pack (`Gui_LookupStringByKey`),
3. the original English caption, with a one-time `missing localization key '<key>'` warning.

For each caption the lookup order is: explicit semantic key (custom widgets) -> semantic key derived
from the English caption (`MAIN TOOLS` -> `MAIN_TOOLS`, `POWER NEED` -> `POWER_NEED`) -> legacy
`EXED_*` key. Values are raw single-byte glyph bytes: `pages.rs` converts UTF-8 files to CP1251 for
Russian or CP1252 for English, and reads files already stored as single-byte text as-is. Rich-label
values may include `{font=...}`, `{color=...}`, `{max=...}` and `{glossary=DISPLAY,GLOSS_KEY}` markup.
All captions can carry markup: PROPERTIES headers/field names/extra labels/buttons/panel title, MAIN
TOOLS title/buttons, manual panel/buttons/status, library tabs/categories/search labels, save/load
panel title/buttons/captions, and native `ED_*` captions (buttons, text-field captions, sliders,
panel titles) whose value contains `{`. Plain values stay plain and dynamic captions re-convert when
the resolved value changes.

The **UI labels** table below lists the legacy `EXED_*` keys for native `ED_*` elements. The mod now
also supplies the caption-derived semantic key for every one of them in both locale files, so either
spelling resolves.

## UI labels

| Key | English default | Source |
|---|---|---|
| `EXED_CREATE` | `CREATE` | ED_CREATE |
| `EXED_EXTEDITOR_EXIT` | `BACK TO MENU` | ED_EXTEDITOR_EXIT |
| `EXED_IMAGE_ADJUST` | `ADJUST` | ED_IMAGE_ADJUST |
| `EXED_IMAGE_AMBI` | `AMBI` | ED_IMAGE_AMBI |
| `EXED_IMAGE_ANGLE` | `ANGLE` | ED_IMAGE_ANGLE |
| `EXED_IMAGE_ANISPEED` | `ANISPEED` | ED_IMAGE_ANISPEED |
| `EXED_IMAGE_BACKGROUND` | `BACK` | ED_IMAGE_BACKGROUND |
| `EXED_IMAGE_MASK` | `SET MASK` | ED_IMAGE_MASK |
| `EXED_IMAGE_MASK_CLEAR` | `CLEAR MASK` | ED_IMAGE_MASK_CLEAR |
| `EXED_IMAGE_MASK_MESH` | `MESH MASK` | ED_IMAGE_MASK_MESH |
| `EXED_IMAGE_MIDGROUND` | `MID` | ED_IMAGE_MIDGROUND |
| `EXED_IMAGE_OPACITY` | `OPACITY` | ED_IMAGE_OPACITY |
| `EXED_IMAGE_PANEL` | `EDIT IMAGE` | ED_IMAGE_PANEL |
| `EXED_IMAGE_RENDERMESH` | `MESH` | ED_IMAGE_RENDERMESH |
| `EXED_IMAGE_SCALEX` | `SCALE X` | ED_IMAGE_SCALEX |
| `EXED_IMAGE_SCALEY` | `SCALE Y` | ED_IMAGE_SCALEY |
| `EXED_IMAGE_SHIFTX` | `SHIFT X` | ED_IMAGE_SHIFTX |
| `EXED_IMAGE_SHIFTY` | `SHIFT Y` | ED_IMAGE_SHIFTY |
| `EXED_IMAGE_STAGE` | `STAGE` | ED_IMAGE_STAGE |
| `EXED_IMAGE_TILE` | `TILE` | ED_IMAGE_TILE |
| `EXED_IMAGE_Z` | `Z` | ED_IMAGE_Z |
| `EXED_LIBRARY_PANEL` | `LIBRARY` | ED_LIBRARY_PANEL |
| `EXED_MAIN_PANEL` | `MAIN TOOLS` | ED_MAIN_PANEL |
| `EXED_MESH_BOX` | `CREATE BOX` | ED_MESH_BOX |
| `EXED_MESH_BOX_HEIGHT` | `HEIGHT` | ED_MESH_BOX_HEIGHT |
| `EXED_MESH_BOX_WIDTH` | `WIDTH` | ED_MESH_BOX_WIDTH |
| `EXED_MESH_CIRCLE` | `CREATE CIRCLE` | ED_MESH_CIRCLE |
| `EXED_MESH_CIRCLE_POINTS` | `POINTS` | ED_MESH_CIRCLE_POINTS |
| `EXED_MESH_CIRCLE_RADIUS` | `RADIUS` | ED_MESH_CIRCLE_RADIUS |
| `EXED_MESH_MODUL` | `CREATE MODUL` | ED_MESH_MODUL |
| `EXED_MESH_MODUL_HEIGHT` | `HEIGHT` | ED_MESH_MODUL_HEIGHT |
| `EXED_MESH_MODUL_WIDTH` | `WIDTH` | ED_MESH_MODUL_WIDTH |
| `EXED_MESH_PANEL` | `EDIT GEOMETRY` | ED_MESH_PANEL |
| `EXED_OBJECT` | `EDIT` | ED_OBJECT |
| `EXED_OBJECT_PANEL` | `EDIT OBJECT` | ED_OBJECT_PANEL |
| `EXED_OBJ_IMAGE` | `IMAGE` | ED_OBJ_IMAGE |
| `EXED_OBJ_MESH` | `GEOMETRY` | ED_OBJ_MESH |
| `EXED_OBJ_PROP` | `PROPERTIES` | ED_OBJ_PROP |
| `EXED_OBJ_SLOTS` | `COUPLINGS` | ED_OBJ_SLOTS |
| `EXED_OBJ_SUB` | `SUB` | ED_OBJ_SUB |
| `EXED_PROP_AMMOBOX` | `AMMOBOX` | ED_PROP_AMMOBOX |
| `EXED_PROP_AMMOBOX_NEED` | `NEED` | ED_PROP_AMMOBOX_NEED |
| `EXED_PROP_AMMOBOX_PRI` | `PRI` | ED_PROP_AMMOBOX_PRI |
| `EXED_PROP_ARMOR` | `ARMOR` | ED_PROP_ARMOR |
| `EXED_PROP_AT` | `AT` | ED_PROP_AT |
| `EXED_PROP_BRIGHTNESS` | `BRIGHTNESS` | ED_PROP_BRIGHTNESS |
| `EXED_PROP_BURN_GEN` | `HEAT` | ED_PROP_BURN_GEN |
| `EXED_PROP_BURN_HP` | `BURN HP` | ED_PROP_BURN_HP |
| `EXED_PROP_BURN_TEMP` | `IGNITE` | ED_PROP_BURN_TEMP |
| `EXED_PROP_CANNON_01` | `CANNON #1` | ED_PROP_CANNON_01 |
| `EXED_PROP_CANNON_02` | `CANNON #2` | ED_PROP_CANNON_02 |
| `EXED_PROP_COUNT` | `COUNT` | ED_PROP_COUNT |
| `EXED_PROP_DENSITY` | `DENSITY` | ED_PROP_DENSITY |
| `EXED_PROP_DESC` | `DESC.` | ED_PROP_DESC |
| `EXED_PROP_ELOGIC` | `ED.LOGIC` | ED_PROP_ELOGIC |
| `EXED_PROP_EVAC` | `EVAC` | ED_PROP_EVAC |
| `EXED_PROP_EXPLOSIVE` | `EXPLOSIVE` | ED_PROP_EXPLOSIVE |
| `EXED_PROP_EXPLOSIVE_R` | `RADIUS` | ED_PROP_EXPLOSIVE_R |
| `EXED_PROP_FLOOR` | `FLOOR` | ED_PROP_FLOOR |
| `EXED_PROP_FLOOR_AUX` | `AUX` | ED_PROP_FLOOR_AUX |
| `EXED_PROP_FLOOR_EXTRA` | `EXT` | ED_PROP_FLOOR_EXTRA |
| `EXED_PROP_FLOOR_ON` | `ON` | ED_PROP_FLOOR_ON |
| `EXED_PROP_FLOOR_SUP` | `SUP` | ED_PROP_FLOOR_SUP |
| `EXED_PROP_FUEL` | `FUEL` | ED_PROP_FUEL |
| `EXED_PROP_FUEL_NEED` | `NEED` | ED_PROP_FUEL_NEED |
| `EXED_PROP_GLOGIC` | `GAME LOGIC` | ED_PROP_GLOGIC |
| `EXED_PROP_GLOGIC_ON` | `ON` | ED_PROP_GLOGIC_ON |
| `EXED_PROP_HP` | `HEALTH` | ED_PROP_HP |
| `EXED_PROP_HP_LOCK` | `LOCK` | ED_PROP_HP_LOCK |
| `EXED_PROP_ICON` | `ICON` | ED_PROP_ICON |
| `EXED_PROP_LEFTTHRUST` | `L. THRUST` | ED_PROP_LEFTTHRUST |
| `EXED_PROP_LEG` | `LEG` | ED_PROP_LEG |
| `EXED_PROP_LEGFORCE` | `LEGFORCE` | ED_PROP_LEGFORCE |
| `EXED_PROP_MISSILE` | `MISSILE` | ED_PROP_MISSILE |
| `EXED_PROP_NAME` | `NAME` | ED_PROP_NAME |
| `EXED_PROP_OID` | `ID` | ED_PROP_OID |
| `EXED_PROP_PANEL` | `EDIT PROPERTIES` | ED_PROP_PANEL |
| `EXED_PROP_POWER` | `POWER` | ED_PROP_POWER |
| `EXED_PROP_POWER_NEED` | `NEED` | ED_PROP_POWER_NEED |
| `EXED_PROP_POWER_PRIORITY` | `PRI` | ED_PROP_POWER_PRIORITY |
| `EXED_PROP_PRICE` | `PRICE` | ED_PROP_PRICE |
| `EXED_PROP_RESOURCE` | `RESOURCE` | ED_PROP_RESOURCE |
| `EXED_PROP_RIGHTTHRUST` | `R. THRUST` | ED_PROP_RIGHTTHRUST |
| `EXED_PROP_ROTAT` | `ROT. ANGLE` | ED_PROP_ROTAT |
| `EXED_PROP_ROTATION` | `ROTATION` | ED_PROP_ROTATION |
| `EXED_PROP_SCALE_X` | `SCALE X` | ED_PROP_SCALE_X |
| `EXED_PROP_SCALE_Y` | `SCALE Y` | ED_PROP_SCALE_Y |
| `EXED_PROP_SHIPNAME` | `SHIPNAME` | ED_PROP_SHIPNAME |
| `EXED_PROP_STAGE` | `STAGE` | ED_PROP_STAGE |
| `EXED_PROP_THRUST` | `THRUST` | ED_PROP_THRUST |
| `EXED_PROP_TILEGROUP` | `TILE TYPE` | ED_PROP_TILEGROUP |
| `EXED_PROP_TILESCRIPT` | `SCRIPT` | ED_PROP_TILESCRIPT |
| `EXED_PROP_WEAPON_AMMO` | `AMMO` | ED_PROP_WEAPON_AMMO |
| `EXED_PROP_WEAPON_LOAD` | `LOAD` | ED_PROP_WEAPON_LOAD |
| `EXED_PROP_WEAPON_RATE` | `RATE` | ED_PROP_WEAPON_RATE |
| `EXED_PROP_WEAPON_RELOAD` | `TIME` | ED_PROP_WEAPON_RELOAD |
| `EXED_PROP_WEAPON_TYPE` | `TYPE` | ED_PROP_WEAPON_TYPE |
| `EXED_PROP_Z` | `Z` | ED_PROP_Z |
| `EXED_SAVELOAD` | `SAVE/LOAD` | ED_SAVELOAD |
| `EXED_SAVELOAD_LOAD` | `LOAD` | ED_SAVELOAD_LOAD |
| `EXED_SAVELOAD_NAME` | `FILENAME` | ED_SAVELOAD_NAME |
| `EXED_SAVELOAD_PANEL` | `SAVE/LOAD OBJECTS` | ED_SAVELOAD_PANEL |
| `EXED_SAVELOAD_SAVE` | `SAVE` | ED_SAVELOAD_SAVE |
| `EXED_SLOTS_BUILDING` | `BUILDING-TYPE` | ED_SLOTS_BUILDING |
| `EXED_SLOTS_FERMA` | `FERMA-TYPE` | ED_SLOTS_FERMA |
| `EXED_SLOTS_MODUL` | `MODUL-TYPE` | ED_SLOTS_MODUL |
| `EXED_SLOTS_MODUL_HEIGHT` | `HEIGHT` | ED_SLOTS_MODUL_HEIGHT |
| `EXED_SLOTS_MODUL_WIDTH` | `WIDTH` | ED_SLOTS_MODUL_WIDTH |
| `EXED_SLOTS_PANEL` | `EDIT COUPLINGS` | ED_SLOTS_PANEL |
| `EXED_SLOTS_ROTATION` | `ROTATION-TYPE` | ED_SLOTS_ROTATION |
| `EXED_SLOTS_ROTOR` | `ROTOR-TYPE` | ED_SLOTS_ROTOR |
| `EXED_SLOTS_TYPE_M` | `M` | ED_SLOTS_TYPE_M |
| `EXED_SLOTS_TYPE_S` | `S` | ED_SLOTS_TYPE_S |
| `EXED_SUB_ADD` | `ADD` | ED_SUB_ADD |
| `EXED_SUB_PANEL` | `EDIT SUB` | ED_SUB_PANEL |
| `EXED_UNIT_BLOCKS` | ` blocks` | (note suffix) |
| `EXED_UNIT_PX` | ` px` | (note suffix) |
| `EXED_UNIT_POINTS` | ` points` | (note suffix) |
| `EXED_UNIT_KG_M3` | ` kg/m3` | (note suffix) |
| `EXED_IMAGE_MASK_MESH_ON` | `MESH MASK ON` | (dynamic caption) |
| `EXED_IMAGE_MASK_MESH_OFF` | `MESH MASK OFF` | (dynamic caption) |
| `EXED_IMAGE_RENDERMESH_UNSET` | `UNSET` | (dynamic caption) |
| `EXED_IMAGE_RENDERMESH_ON` | `MESH ON` | (dynamic caption) |
| `EXED_IMAGE_RENDERMESH_OFF` | `MESH OFF` | (dynamic caption) |
| `EXED_COMBAT_VALUE` | `COMBAT VALUE` | (drawn literal) |
| `EXED_DOCK_A` | `DOCK A` | (drawn literal) |
| `EXED_DOCK_B` | `DOCK B` | (drawn literal) |
| `EXED_DOCK_C` | `DOCK C` | (drawn literal) |


## Custom extended-editor keys

The library tabs/categories, search row, manual buttons and properties accordion use their own keys.
Every entry is present in `exted_english.seria` and `exted_russian.seria`, with both the semantic key
and the legacy `EXED_*` alias.

| Area | Semantic key | Legacy alias | English | Русский |
|---|---|---|---|---|
| Library tabs | `PART_MENUS` | `EXED_LIB_TAB_MENUS` | `PART MENUS` | `МЕНЮ ДЕТАЛЕЙ` |
| Library tabs | `NEW_PARTS` | `EXED_LIB_TAB_NEW` | `NEW PARTS` | `НОВЫЕ ДЕТАЛИ` |
| Library tabs | `OTHER_PARTS` | `EXED_LIB_TAB_OTHER` | `OTHER PARTS` | `ПРОЧИЕ ДЕТАЛИ` |
| Library tabs | `ALL_PARTS` | `EXED_LIB_TAB_ALL` | `ALL PARTS` | `ВСЕ ДЕТАЛИ` |
| Library search | `SEARCH` | `EXED_LIB_SEARCH_LABEL` | `SEARCH` | `ПОИСК` |
| Library search | `SEARCH_CLEAR` | `EXED_LIB_SEARCH_CLEAR` | `X` | `X` |
| Category | `HULL` | `EXED_LIB_CAT_HULL` | `HULL` | `КОРПУС` |
| Category | `ARMOR` | `EXED_LIB_CAT_ARMOR` | `ARMOR` | `БРОНЯ` |
| Category | `FUEL` | `EXED_LIB_CAT_FUEL` | `FUEL` | `ТОПЛИВО` |
| Category | `AMMO` | `EXED_LIB_CAT_AMMO` | `AMMO` | `БОЕКОМПЛЕКТ` |
| Category | `LEG` | `EXED_LIB_CAT_LEG` | `LEG` | `ШАССИ` |
| Category | `ENGINES` | `EXED_LIB_CAT_ENGINES` | `ENGINES` | `ДВИГАТЕЛИ` |
| Category | `GUNS` | `EXED_LIB_CAT_GUNS` | `GUNS` | `АРТИЛЛЕРИЯ` |
| Category | `SENSORS` | `EXED_LIB_CAT_SENSORS` | `SENSORS` | `СЕНСОРЫ` |
| Category | `EXPENDABLES` | `EXED_LIB_CAT_EXPENDABLES` | `EXPENDABLES` | `ВООРУЖЕНИЕ` |
| Category | `CRAFTS` | `EXED_LIB_CAT_CRAFTS` | `CRAFTS` | `АВИАЦИЯ` |
| Category | `DEFENCE` | `EXED_LIB_CAT_DEFENCE` | `DEFENCE` | `ЗАЩИТА` |
| Category | `GENERATORS` | `EXED_LIB_CAT_GENERATORS` | `GENERATORS` | `ГЕНЕРАТОРЫ` |
| Category | `QUARTERS` | `EXED_LIB_CAT_QUARTERS` | `QUARTERS` | `КАЮТЫ` |
| Category | `EMERGENCY` | `EXED_LIB_CAT_EMERGENCY` | `EMERGENCY` | `АВАРИЙНЫЕ` |
| Properties header | `PROP_SECTION_COLLISION` | `EXED_PROP_SECTION_1` | `1. COLLISION & MODULE TAGS` | `1. СТОЛКНОВЕНИЯ И ТЕГИ МОДУЛЕЙ` |
| Properties header | `PROP_SECTION_IDENTITY` | `EXED_PROP_SECTION_2` | `2. IDENTITY` | `2. ИДЕНТИФИКАЦИЯ` |
| Properties header | `PROP_SECTION_OL_STATS` | `EXED_PROP_SECTION_3` | `3A. {glossary=OL.SERIA,GLOSS_OL_SERIA} - SHARED PART STATS` | `3A. {glossary=OL.SERIA,GLOSS_OL_SERIA} - ОБЩИЕ ХАРАКТЕРИСТИКИ ДЕТАЛИ` |
| Properties header | `PROP_SECTION_BODY_PHYSICS` | `EXED_PROP_SECTION_4` | `3B. {glossary=PARTS.SERIA,GLOSS_PARTS_SERIA} - BODY PHYSICS` | `3B. {glossary=PARTS.SERIA,GLOSS_PARTS_SERIA} - ФИЗИКА ТЕЛА` |
| Properties header | `PROP_SECTION_LOGIC` | `EXED_PROP_SECTION_5` | `4. LOGIC, TRANSFORM & PLACEMENT` | `4. ЛОГИКА, ТРАНСФОРМАЦИЯ И РАЗМЕЩЕНИЕ` |
| Properties label | `RESOURCES` | `EXED_PROP_RESOURCES` | `RESOURCES` | `РЕСУРСЫ` |
| Properties label | `EDITOR_LOGIC_LIST` | `EXED_PROP_EDITOR_LOGIC_LIST` | `EDITOR LOGIC LIST` | `СПИСОК ЛОГИКИ РЕДАКТОРА` |
| Properties field | `POWER_NEED` | `EXED_PROP_POWER_NEED` | `POWER NEED` | `НУЖНА МОЩН.` |
| Properties field | `POWER_PRI` | `EXED_PROP_POWER_PRIORITY` | `POWER PRI` | `ПРИОР. МОЩН.` |
| Properties field | `AMMO_BOX` | `EXED_PROP_AMMOBOX` | `AMMO BOX` | `БОЕУКЛАДКА` |
| Properties field | `AMMO_NEED` | `EXED_PROP_AMMOBOX_NEED` | `AMMO NEED` | `НУЖНО БК` |
| Properties field | `AMMO_PRI` | `EXED_PROP_AMMOBOX_PRI` | `AMMO PRI` | `ПРИОР. БК` |
| Properties field | `FUEL_NEED` | `EXED_PROP_FUEL_NEED` | `FUEL NEED` | `НУЖНО ТОПЛ.` |
| Main tools button | `NEW_SHIP` | `EXED_NEW_SHIP` | `NEW SHIP` | `НОВЫЙ КОРАБЛЬ` |
| Main tools button | `CLEAR_SHIPS` | `EXED_CLEAR_SHIPS` | `CLEAR SHIPS` | `ОЧИСТИТЬ ФЛОТ` |
| Main tools button | `NEW_PART` | `EXED_NEW_PART` | `NEW PART` | `НОВАЯ ДЕТАЛЬ` |
| Save/load board | `SAVE_SHIP` | `EXED_SAVE_SHIP` | `SAVE SHIP` | `СОХРАНИТЬ КОРАБЛЬ` |
| Save/load board | `LOAD_SHIP` | `EXED_LOAD_SHIP` | `LOAD SHIP` | `ЗАГРУЗИТЬ КОРАБЛЬ` |
| Manual buttons | `MANUAL_PREV` | `EXED_MANUAL_PREV` | `PREV` | `НАЗАД` |
| Manual buttons | `MANUAL_NEXT` | `EXED_MANUAL_NEXT` | `NEXT` | `ВПЕРЁД` |
| Manual buttons | `MANUAL_CLOSE` | `EXED_MANUAL_CLOSE` | `X` | `X` |

The `EXED_*` aliases are tried after the semantic key, so translating either spelling works. The
`EXED_*` entries for all native `ED_*` elements are in `docs/localization_keys.tsv`.

## Glossary entries

`exted_english.seria` and `exted_russian.seria` define `GLOSS_MAIN_TOOLS`, `GLOSS_OL_SERIA` and
`GLOSS_PARTS_SERIA` for the built-in `{glossary=...}` links. Add more `#GLOSS_<KEY><TAB>definition`
lines for custom rich-label links; `GLOSS_*` keys defined in the mod files override the vanilla pack
while the extended editor is active.

## Units and dynamic captions

The note suffixes are `UNIT_BLOCKS`, `UNIT_PX`, `UNIT_POINTS`, `UNIT_KG_M3` (legacy aliases
`EXED_UNIT_BLOCKS`, `EXED_UNIT_PX`, `EXED_UNIT_POINTS`, `EXED_UNIT_KG_M3`). They are appended to
values; keep the leading space in their translations (for example `" blocks"`).

`SET_MASK` / `EXED_IMAGE_MASK` (`SET MASK`), `MESH_MASK` / `EXED_IMAGE_MASK_MESH` plus the `_ON` /
`_OFF` variants and `MESH` / `EXED_IMAGE_RENDERMESH` plus `_UNSET` / `_ON` / `_OFF` cover the captions
the engine rewrites every frame; the plain `SET MASK` is also the initial caption.

`COMBAT_VALUE`, `DOCK_A`, `DOCK_B`, `DOCK_C` (and their `EXED_*` aliases) are hardcoded
literals drawn by the editor label pass / ship stats card. The `ITEM_UNDEF` Ammo[0] sentinel
banner is hidden (replaced with an empty string) rather than translated.

### IMAGE menu custom labels (2026-12-18)

The searchable IMAGE menu (src/image_ui.rs) adds these semantic keys (also in localization_keys.tsv
and the additions files):

`EXED_IMAGE_SECTION_SPRITES` (SPRITES), `EXED_IMAGE_SECTION_ANIMATIONS` (ANIMATIONS),
`EXED_IMAGE_ADD_SPRITE` (ADD), `EXED_IMAGE_DELETE_SPRITE` (DEL),
`EXED_IMAGE_BUTTON_BACKGROUND` (BACKGROUND), `EXED_IMAGE_BUTTON_AUTOTILE` (AUTOTILE),
`EXED_IMAGE_BUTTON_SHOW_MESH` (SHOW MESH), `EXED_IMAGE_BUTTON_EDIT_MASK` (EDIT MASK),
`EXED_IMAGE_BUTTON_MASK_MESH` (MASK MESH), `EXED_IMAGE_TARGET_SPRITE` (SPRITE),
`EXED_IMAGE_TARGET_MASK` (MASK), `EXED_IMAGE_TARGET_NONE` (NONE),
`EXED_IMAGE_NO_SPRITES` (NO SPRITES), `EXED_IMAGE_NO_MATCHES` (NO MATCHES),
`EXED_IMAGE_MATCHES` (MATCHES). Search/prev/next/clear reuse the existing library/manual keys.
## Adding the strings

- `docs/english_localization_additions.txt` and `docs/russian_localization_additions.txt` hold the
  complete `#KEY<TAB>value` UI entries added to `exted_english.seria` / `exted_russian.seria` (UTF-8,
  LF, no BOM). The test install's `Modloader/assets/` copies are already up to date.
- Keep UTF-8 files UTF-8: `pages.rs` converts them to CP1251/CP1252 at load time. Single-byte legacy
  files are read as-is.
- Missing keys never crash or blank a label: the hardcoded English caption stays and the key is
  logged once as `missing localization key '...'`.

## Manual pages

The manual is standalone and reads its pages from plain text files instead of the language pack.

- Put `exted_english.seria` / `exted_russian.seria` in `Modloader/assets/` (scanned recursively; pages use `#PAGE_<n>` / glossary/title entries inside these locale files).
- Format: one entry per line, `#PAGE_<n><TAB>rich-label markup` (or `#EXED_MANUAL_PAGE_<n>`), and optionally `#GLOSS_KEY<TAB>definition` for manual-local glossary definitions. Optional `#TITLE<TAB>...` (or `#EXED_MANUAL_TITLE`, or `#MODULE_NAME` as a legacy alias for the title) is shown before `current/total` on the status line.
- Pages are merged from all files and ordered numerically (1..128; gaps are fine). The number is not displayed; it only selects order and page count. If no `#PAGE_<n>` entries exist, an English fallback hint page is shown.
- The value is passed straight to the native rich-label layout: game fonts, `@` line breaks and gaps, `{font=...}`, `{align=...}`, `{color=...}`, `{max=...}`, `{animation=...}`.
- Files saved as UTF-8 are converted to CP1251 glyph bytes automatically (Cyrillic); files saved as ANSI/CP1251 single-byte are read as-is. Keep each page on one line.
- Background is always the `ext_ed_background` animation; the bottom-right manual button icon is the `ext_ed_manual_button` animation (both must be declared in a loaded `.res`; put `.res` + PNGs anywhere under `Modloader/assets/` and the separate `hf_media_loader` DLL appends the missing `media.res` Include lines on next launch; backup `media.res.before-assets`).

Example file line (real TAB between key and value):

```text
#TITLE<TAB>EXTENDED EDITOR MANUAL
#PAGE_1<TAB>{font=flash_large}{align=2}{color=4294967295}PROPERTIES@12{font=dinpro_16_med}{align=0}{max=820}Explain the tab here.@10Use {glossary=ELINT,GLOSS_ELINT} for a vanilla glossary term.
```

## Glossary markup

Vanilla rich-label markup `{glossary=DISPLAY TEXT,GLOSS_KEY}` is parsed by the native layout used by manual pages and any string written as a rich label. The definition can come from either the game language pack (`#GLOSS_KEY<TAB>definition`) or the mod text files (`#GLOSS_KEY<TAB>definition`). While the extended editor session is active, a `GLOSS_*` key defined in the mod text files overrides the language-pack entry (hooked at `Gui_LookupStringByKey+0x6`, after `hf_events`' entry detour). Clicking/hovering the blue link uses the engine's `GL_GLOSSARY` path.

### GEOMETRY point tools (probe59)

| Key | English | Identifier / use |
|---|---|---|
| `EXED_MESH_SECTION` | `POINT TOOLS` | GEOMETRY section header |
| `EXED_MESH_POINT` | `POINT` | selected point index label prefix |
| `EXED_MESH_X` | `X` | point local X caption |
| `EXED_MESH_Y` | `Y` | point local Y caption |
| `EXED_MESH_MEASURE` | `AREA / PERIMETER` | measure button caption |
| `EXED_MESH_AREA` | `AREA` | area result prefix |
| `EXED_MESH_PERIMETER` | `PERIMETER` | perimeter result prefix |
| `EXED_MESH_UNIT2` | `mesh units^2` | area raw unit suffix |
| `EXED_MESH_BLOCK2` | `blocks^2` | area block unit suffix |
| `EXED_MESH_UNIT1` | `mesh units` | perimeter raw unit suffix |
| `EXED_MESH_BLOCK1` | `blocks` | perimeter block unit suffix |
| `EXED_MESH_DISTANCE_SECTION` | `DISTANCE` | distance calculator section header |
| `EXED_MESH_INDEX_1` | `INDEX 1` | first mesh index input caption |
| `EXED_MESH_INDEX_2` | `INDEX 2` | second mesh index input caption |
| `EXED_MESH_DISTANCE` | `DISTANCE` | distance button caption and result prefix |
| `EXED_MESH_PX` | `px` | length pixel suffix |
| `EXED_MESH_PX2` | `px^2` | area square-pixel suffix |

### COUPLINGS tools (probe62)

| Key | English | Identifier / use |
|---|---|---|
| `EXED_SLOTS_TOOLS` | `COUPLING TOOLS` | COUPLINGS section header |
| `EXED_SLOTS_COUPLING` | `COUPLING` | selected coupling index label prefix |
| `EXED_SLOTS_X` | `X` | coupling local X caption |
| `EXED_SLOTS_Y` | `Y` | coupling local Y caption |
| `EXED_SLOTS_ADD` | `ADD COUPLING` | add blank coupling button caption |

