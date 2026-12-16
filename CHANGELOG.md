# Changelog

## 0.2.2

- Avoid a Modloader patch collision with `hf_events` at `Gui_LookupStringByKey` (`0x1401ae090`). The manual glossary hook now starts at `0x1401ae096`, after the entry detour's stolen prologue, so `hf_extended_editor` installs alongside `hf_events` and the main-menu Extended Editor button remains available.

## 0.2.1

- The Extended Editor inspector's **OL Price** field now shows the raw shared `OL.seria` price. Enter saves the price for the selected part type; Escape or clicking away discards the edit.

## 0.2.0

- Add a standalone manual in the extended editor with a bottom-right button, slide-in panel, page navigation, text-file pages, and manual glossary links.
- Localize the extended editor's hardcoded captions through the vanilla language pack while keeping English fallbacks for missing keys.
- Add automatic `Media/media.res` Include appending with the first-launch freeze protocol for drag-and-drop mod textures.

## 0.1.2

- Use the native clone path for Shift-click copying in Extended Editor instead of trying to buy a replacement from the campaign fleet.

## 0.1.1

- Match the main menu with a square, transparent button frame and the native title label palette.
- Only activate the new buttons on a primary click.

## 0.1.0

- Add an Extended Editor button to the title screen, separate from Credits and Shipworks.
- Return to title with Escape or Back to Menu using transient editor state and without saving the parts library on close.
- Restore the native Credits action in memory when the installed Credits shell is the old Extended Editor swap.
