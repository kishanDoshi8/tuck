import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Popup } from "./popup/Popup";
import { disableBrowserShortcuts } from "./shared/browserKeys";
import "./styles.css";

disableBrowserShortcuts();

// One frontend for every window; the window's label (set in Rust) says
// which: "popup", "manage", or "note-1", "note-2", ... for pinned notes. The
// popup is always loaded, so it is in the main bundle; the other windows load
// their own code, and the popup does not keep theirs in memory.
async function windowApp(label: string): Promise<ReactNode> {
  if (label === "manage") {
    const { Manager } = await import("./manage/Manager");
    return <Manager />;
  }
  if (label.startsWith("note-")) {
    const { NoteWindow } = await import("./notewindow/NoteWindow");
    return <NoteWindow />;
  }
  return <Popup />;
}

const root = document.getElementById("root");
if (root) {
  void windowApp(getCurrentWindow().label).then((app) => {
    createRoot(root).render(<StrictMode>{app}</StrictMode>);
  });
}
