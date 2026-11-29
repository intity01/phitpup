# TC-BUBBLE-FIELD decision log

- 2026-11-27: Owner approved the contract. Claude desktop test goes in a new, empty Claude window the owner opens.
- Diagnosis from code: `bubble::caret()` falls back to the mouse pointer when the app reports no caret,
  so keys in a game draw the bubble by the pointer. The hook takes Tab/Esc whenever a suggestion
  exists in memory, even before (or without) the bubble being drawn.
- Owner approved committing to main (no bump/tag/push).
- Owner asked mid-task to look at the logs and a one-time settings message after power-on.
  Event log: no crash since 0.4.4; Windows starts PhitPup at each power-on. Found in code:
  `settings::save` truncates then writes while the tray reload timer may read (false problems box),
  and `settings::load` writes defaults on ANY read error, not only "not found". Added R8, R9.
- Noticed: `passed_words` in the Store config holds whole typed phrases (Thai without spaces) and only
  grows; out of scope here, raise with owner.
