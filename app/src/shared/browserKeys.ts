// tuck's windows are WebView2 pages, so the browser's own shortcuts still work
// in them: F5 reloads the window (losing an unsaved edit), Ctrl+P prints,
// Ctrl+F opens the page's find bar, Alt+Left navigates back, F7 turns on caret
// browsing. None of them belong in a desktop app.

/** Shortcuts the browser handles, as `Ctrl+Shift+Key` (keys from `event.key`). */
const BROWSER_SHORTCUTS = new Set([
  "F3",
  "F5",
  "F7",
  "Ctrl+F5",
  "Shift+F5",
  "Ctrl+R",
  "Ctrl+Shift+R",
  "Ctrl+P",
  "Ctrl+Shift+P",
  "Ctrl+F",
  "Ctrl+G",
  "Ctrl+Shift+G",
  "Ctrl+H",
  "Ctrl+J",
  "Ctrl+N",
  "Ctrl+Shift+N",
  "Ctrl+S",
  "Ctrl+U",
  "Ctrl+Shift+Delete",
  "Alt+ArrowLeft",
  "Alt+ArrowRight",
  "Alt+Home",
  "BrowserBack",
  "BrowserForward",
  "BrowserRefresh",
  "BrowserSearch",
]);

/** Developer tools, left on in development builds. */
const DEVTOOLS_SHORTCUTS = new Set(["F12", "Ctrl+Shift+I", "Ctrl+Shift+J", "Ctrl+Shift+C"]);

function shortcutOf(event: KeyboardEvent): string {
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key]
    .filter(Boolean)
    .join("+");
}

/** Whether right-clicking here should keep the menu (cut, copy, paste). */
function isEditable(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/**
 * Turns off the browser's shortcuts and page context menu for the window.
 * Runs on the window in the bubbling phase, after tuck's own handlers, which
 * use some of the same keys (Ctrl+R reveals, Ctrl+S saves, Ctrl+F searches):
 * those still run, and only the browser's default action is cancelled.
 */
export function disableBrowserShortcuts() {
  window.addEventListener("keydown", (event) => {
    const shortcut = shortcutOf(event);
    const devtools = import.meta.env.PROD && DEVTOOLS_SHORTCUTS.has(shortcut);
    if (BROWSER_SHORTCUTS.has(shortcut) || devtools) {
      event.preventDefault();
    }
  });
  window.addEventListener("contextmenu", (event) => {
    if (!isEditable(event.target)) event.preventDefault();
  });
}
