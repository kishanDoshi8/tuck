# 0008. The save hotkey reads the selection: UI Automation, then Ctrl+Insert

- Status: accepted
- Date: 2026-12-16

## Context

Saving started with copying the value. Copying is an extra step, and it puts
the value in Win+V history and cloud clipboard before tuck sees it, where tuck
cannot keep it out (see SPEC, "Clipboard history on save"). Pressing the save
hotkey with the value highlighted is quicker.

There are two ways to get the selected text of another app on Windows:

- **UI Automation:** ask the focused control for its selection
  (`IUIAutomationTextPattern::GetSelection`), as screen readers do. No
  clipboard, no key presses. Works in browsers, Notepad, Office, WPF and UWP
  apps and Windows Terminal; not in many Electron, Java and custom drawn apps,
  which keep their text from it.
- **Press a copy shortcut:** press it in the other app, read the clipboard, put
  the old clipboard back. Works almost everywhere, but the app does the copying.

The first version used only UI Automation. In daily use it missed too many
apps, so the save hotkey did not do what people expected.

## Decision

The save hotkey, when it opens the popup:

1. Reads the selection through UI Automation: from the focused element, or its
   nearest ancestor with a text pattern (in browsers focus often sits on a link
   inside the document). The client lives on one thread set up at startup, and
   the hotkey waits at most 400 ms: the first call into an app is slow.
2. If that gives no text (no text pattern, or an empty selection, which
   Electron apps report while text is selected), presses **Ctrl+Insert** in the
   app, waits up to 200 ms for the clipboard to change, reads it, and at once
   puts back the clipboard text from before, excluded from history. Skipped
   when the app did not answer UI Automation in time (it would not answer the
   key press either), and when the clipboard holds more than text (an image,
   files), which putting back text would lose.
3. Otherwise the save box uses the clipboard, as before.

This runs on its own thread; the popup shows when it is done, because it takes
focus from the app. The save box labels the value "from selection" or "from
clipboard". On by default; `read_selection` in config.json (Settings, Popup)
turns both steps off.

**Ctrl+Insert, not Ctrl+C.** Both copy in Windows edit controls, browsers,
Electron, Office, Java and terminals. Ctrl+C with nothing selected stops the
running program in a terminal; Ctrl+Insert never does.

## Alternatives considered

- **UI Automation only:** no clipboard involved, but misses too many apps (see
  Context). It stays the first step, since it covers the common apps cleanly.
- **Ctrl+C:** see above; pressing the save hotkey must never stop a dev server.
- **Release Alt for the user** (a synthetic key-up) instead of waiting for them
  to let go of the hotkey: a lone Alt release opens the menu bar in many apps.
  tuck waits up to a second instead.
- **Selection only, no clipboard fallback:** would break saving from apps that
  share nothing. Rejected.

## Consequences

- A value read through UI Automation never touches the clipboard. A value from
  Ctrl+Insert is copied by the app, so it may stay in clipboard history and
  cloud clipboard, as when the user copies by hand; the clipboard itself gets
  its previous text back.
- When nothing is selected in an app that UI Automation cannot read, the popup
  opens up to about 200 ms later (the wait for a copy that does not come), plus
  the time the user takes to release Alt, Shift or Win.
- Rich clipboard content (formatting next to text, as from Office) comes back
  as plain text.
- Windows blocks key presses into elevated (administrator) windows; there the
  user copies first.
- A forgotten selection in the focused app wins over a fresh copy. The label
  shows it; Tab and typing replace the value, and the setting turns it off.
- Misses are logged with their reason and the app's UI framework, never text.
- The `windows` crate gains the `Win32_System_Com`, `Win32_System_DataExchange`
  and `Win32_UI_Accessibility` features; no new dependency.
