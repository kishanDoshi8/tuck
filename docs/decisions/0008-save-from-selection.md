# 0008. The save hotkey reads the selection through UI Automation

- Status: accepted
- Date: 2026-12-14

## Context

Saving started with copying the value. Copying is an extra step, and it puts
the value in Win+V history and cloud clipboard before tuck sees it, where tuck
cannot keep it out (see SPEC, "Clipboard history on save"). Pressing the save
hotkey with the value highlighted is quicker.

There are two ways to get the selected text of another app on Windows:

- **UI Automation:** ask the focused control for its selection
  (`IUIAutomationTextPattern::GetSelection`), as screen readers do.
- **Send Ctrl+C:** press Ctrl+C in the other app, read the clipboard, put the
  old clipboard back.

## Decision

The save hotkey, when it opens the popup, reads the selection through UI
Automation: from the focused element, or its nearest ancestor with a text
pattern (in browsers focus often sits on a link inside the document). The
client lives on one thread set up at startup, and the hotkey waits at most
400 ms: the first call into an app is slow. A non-empty selection is the
value; otherwise the save box uses the clipboard as before. The save box
labels the value "from selection" or "from clipboard". On by default;
`read_selection` in config.json (Settings, Popup) turns it off.

## Alternatives considered

- **Send Ctrl+C:** works in more apps, but the other app does the copying, so
  the value lands in clipboard history with no way to exclude it. In a terminal
  with nothing selected, Ctrl+C stops the running program. The user is still
  holding Ctrl+Alt from the hotkey, so tuck would have to wait for them to let
  go, and Windows blocks the key press into elevated windows. Rejected.
- **Selection only, no clipboard fallback:** would break saving from apps that
  don't expose a selection. Rejected.

## Consequences

- A selected value never touches the clipboard or its history, and there is
  nothing to clear after saving it.
- Apps without a UI Automation text pattern (some Electron, Java and custom
  drawn apps), elevated windows and password fields give no selection; the
  user copies as before. This can only be checked on Windows, by hand. Each
  miss is logged with its reason and the app's UI framework, never the text.
- A forgotten selection in the focused app wins over a fresh copy. The label
  shows it; Tab and typing replace the value, and the setting turns it off.
- The `windows` crate gains the `Win32_System_Com` and `Win32_UI_Accessibility`
  features; no new dependency.
