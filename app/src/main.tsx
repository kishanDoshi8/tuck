import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Popup } from "./popup/Popup";
import { Manager } from "./manage/Manager";
import { disableBrowserShortcuts } from "./shared/browserKeys";
import "./styles.css";
import "./manage/manage.css";

disableBrowserShortcuts();

// One frontend for both windows; the window's label (set in Rust) says which.
const isManager = getCurrentWindow().label === "manage";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(<StrictMode>{isManager ? <Manager /> : <Popup />}</StrictMode>);
}
