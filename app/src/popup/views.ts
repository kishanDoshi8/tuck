// The popup's views and the keys the key sheet lists for each
// (docs/SPEC.md, "Popup views"). Legends are not built from this: they show a
// few keys that depend on what is on screen; the sheet lists them all.

import type { Mode } from "../shared/api";

/** The views in Ctrl+Tab order, with the names the view strip shows. */
export const VIEWS: { id: Mode; label: string }[] = [
  { id: "find", label: "Search" },
  { id: "save", label: "Save" },
];

/** The view after (step 1) or before (step -1) `current`, wrapping around. */
export function nextView(current: Mode, step: 1 | -1): Mode {
  const index = VIEWS.findIndex((view) => view.id === current);
  return VIEWS[(index + step + VIEWS.length) % VIEWS.length].id;
}

/** A key (or combination) and what it does, for the key sheet. */
export interface KeyRow {
  keys: string[];
  label: string;
}

/** Keys that work in one view only. */
export const VIEW_KEYS: Record<Mode, KeyRow[]> = {
  find: [
    { keys: ["↵"], label: "Copy and close" },
    { keys: ["⇧", "↵"], label: "Paste into the window you came from" },
    { keys: ["Ctrl", "↵"], label: "Copy and keep the popup open" },
    { keys: ["Ctrl", "R"], label: "Show a secret for 10 seconds" },
    { keys: ["↑", "↓"], label: "Move through the results" },
  ],
  save: [
    { keys: ["↵"], label: "Save" },
    { keys: ["Ctrl", "↵"], label: "Replace the item with this key" },
    { keys: ["Tab"], label: "Edit the value; again to go back" },
    { keys: ["⇧", "↵"], label: "New line in the value" },
    { keys: ["↑", "↓"], label: "Pick a suggested parent key" },
    { keys: ["→"], label: "Complete the suggestion" },
  ],
};

/** Keys that work in every view. */
export const SHARED_KEYS: KeyRow[] = [
  { keys: ["Ctrl", "Tab"], label: "Next view" },
  { keys: ["Ctrl", "⇧", "Tab"], label: "Previous view" },
  { keys: ["Ctrl", "O"], label: "Open the management window" },
  { keys: ["Ctrl", "/"], label: "Show or hide this list" },
  { keys: ["Esc"], label: "Close" },
];
