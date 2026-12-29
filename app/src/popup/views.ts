// The popup's views and the shortcuts the shortcut list shows for each
// (docs/SPEC.md, "Popup views"). Legends are not built from this: they show a
// few shortcuts that depend on what is on screen; the list has them all.

import type { Mode } from "../shared/api";

/** The views in Ctrl+Tab order, with the names the view strip shows. */
export const VIEWS: { id: Mode; label: string }[] = [
  { id: "find", label: "Search" },
  { id: "save", label: "Save" },
  { id: "notes", label: "Notes" },
];

/** The view after (step 1) or before (step -1) `current`, wrapping around. */
export function nextView(current: Mode, step: 1 | -1): Mode {
  const index = VIEWS.findIndex((view) => view.id === current);
  return VIEWS[(index + step + VIEWS.length) % VIEWS.length].id;
}

/** A shortcut (keys pressed together) and what it does, for the shortcut list. */
export interface ShortcutRow {
  keys: string[];
  label: string;
}

/** Shortcuts that work in one view only. */
export const VIEW_SHORTCUTS: Record<Mode, ShortcutRow[]> = {
  find: [
    { keys: ["↵"], label: "Copy and close" },
    { keys: ["⇧", "↵"], label: "Paste into the window you came from (also copies)" },
    { keys: ["Ctrl", "↵"], label: "Copy and keep the popup open" },
    { keys: ["Ctrl", "R"], label: "Show a secret for 10 seconds" },
    { keys: ["↑", "↓"], label: "Move through the results" },
  ],
  save: [
    { keys: ["↵"], label: "Save and close" },
    { keys: ["Ctrl", "⇧", "↵"], label: "Save and add another" },
    { keys: ["Ctrl", "↵"], label: "Replace the item with this key" },
    { keys: ["Ctrl", "R"], label: "Show the value being replaced, for 10 seconds" },
    { keys: ["Tab"], label: "Edit the value; again to go back" },
    { keys: ["⇧", "↵"], label: "New line in the value" },
    { keys: ["↑", "↓"], label: "Pick a suggested key" },
    { keys: ["→"], label: "Take the suggestion (Enter saves as typed)" },
  ],
  notes: [
    { keys: ["Ctrl", "N"], label: "New note" },
    { keys: ["Ctrl", "L"], label: "All notes; again to go back" },
    { keys: ["Ctrl", "D"], label: "Open the note in its own window" },
    { keys: ["Ctrl", "P"], label: "In that window: pin it on top of other apps" },
    { keys: ["Ctrl", "W"], label: "In that window: close it" },
    { keys: ["↵"], label: "Open the note (in the list)" },
    { keys: ["Del"], label: "Delete the note, after asking (in the list)" },
    { keys: ["@"], label: "Put a vault key in the note (or [[)" },
    { keys: ["/"], label: "At the start of a line: insert a heading, list, table…" },
    { keys: ["Ctrl", "Click"], label: "Open a web link in the browser" },
    { keys: ["Tab"], label: "Indent; in a list, make a sub point (⇧ Tab: back out)" },
    { keys: ["Ctrl", "↵"], label: "Tick checkboxes, or make the lines ones" },
    { keys: ["⇧", "↵"], label: "New line inside a list item or quote" },
    { keys: ["Ctrl", "B"], label: "Bold (Ctrl+I: italic)" },
    { keys: ["Ctrl", "⇧", "X"], label: "Strike through (Ctrl+⇧+H: highlight)" },
    { keys: ["Alt", "↑"], label: "Move the line up (Alt+↓: down)" },
    { keys: ["Ctrl", "⇧", "F"], label: "Lay out the JSON in a code block" },
    { keys: ["Ctrl", "⇧", "C"], label: "Copy the code block" },
    { keys: ["Ctrl", "↵"], label: "Move a pasted secret to the vault (when offered)" },
  ],
};

/** The Search shortcuts with Enter and Shift+Enter swapped, for the
 * enter_pastes setting. */
export function searchShortcuts(enterPastes: boolean): ShortcutRow[] {
  const rows = VIEW_SHORTCUTS.find;
  if (!enterPastes) return rows;
  const copyRow = rows[0];
  const pasteRow = rows[1];
  return [{ ...pasteRow, keys: copyRow.keys }, { ...copyRow, keys: pasteRow.keys }, ...rows.slice(2)];
}

/** Shortcuts that work in every view. */
export const SHARED_SHORTCUTS: ShortcutRow[] = [
  { keys: ["Ctrl", "Tab"], label: "Next view" },
  { keys: ["Ctrl", "⇧", "Tab"], label: "Previous view" },
  { keys: ["Ctrl", "O"], label: "Open the management window" },
  { keys: ["Ctrl", "/"], label: "Show or hide this list" },
  { keys: ["Esc"], label: "Close" },
];
