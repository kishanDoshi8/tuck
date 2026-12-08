import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Popup } from "./popup/Popup";
import { Manager } from "./manage/Manager";
import { NoteWindow } from "./notewindow/NoteWindow";
import { disableBrowserShortcuts } from "./shared/browserKeys";
import "./styles.css";
import "./manage/manage.css";

disableBrowserShortcuts();

// One frontend for every window; the window's label (set in Rust) says
// which: "popup", "manage", or "note-1", "note-2", ... for pinned notes.
const label = getCurrentWindow().label;
const app = label === "manage" ? <Manager /> : label.startsWith("note-") ? <NoteWindow /> : <Popup />;

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(<StrictMode>{app}</StrictMode>);
}
