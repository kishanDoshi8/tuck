import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getStatus, hide, openManager, type Mode, type Status } from "../shared/api";
import { UnlockView } from "../shared/UnlockView";
import { SaveView } from "./SaveView";
import { SearchView } from "./SearchView";

export function Popup() {
  const [status, setStatus] = useState<Status | null>(null);
  // Bumped each time the popup opens, so children reset and refocus.
  const [openCount, setOpenCount] = useState(0);
  // Blank while hidden, so reopening never shows the previous contents.
  const [visible, setVisible] = useState(true);
  // True from the moment the popup opens until something else happens; the
  // unlock view asks Windows Hello only then, not after a manual lock.
  const [justOpened, setJustOpened] = useState(true);

  const refresh = useCallback(() => {
    getStatus().then(setStatus, () => setStatus(null));
  }, []);

  // Locked from the popup or in the background: show the unlock view, but
  // leave Windows Hello for the next time the popup opens.
  const lockedWhileOpen = useCallback(() => {
    setJustOpened(false);
    refresh();
  }, [refresh]);

  useEffect(() => {
    refresh();
    const unlisten = listen<Mode>("popup-shown", () => {
      refresh();
      setOpenCount((n) => n + 1);
      setVisible(true);
      setJustOpened(true);
    });
    const unlistenHidden = listen("popup-hidden", () => {
      setVisible(false);
      setJustOpened(false);
    });
    // The vault can lock by itself (sleep, idle, password age) or from the
    // tray while the popup is open.
    const unlistenLock = listen("vault-locked", lockedWhileOpen);
    return () => {
      void unlisten.then((stop) => stop());
      void unlistenHidden.then((stop) => stop());
      void unlistenLock.then((stop) => stop());
    };
  }, [refresh, lockedWhileOpen]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void hide();
      } else if (event.ctrlKey && event.key.toLowerCase() === "o" && !event.defaultPrevented) {
        // From any view; the search view handles it first to pass its item.
        event.preventDefault();
        void openManager(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!status || !visible) {
    return <main className="popup" />;
  }

  return (
    <main className="popup">
      {status.warnings.map((warning) => (
        <p key={warning} className="banner">
          {warning}
        </p>
      ))}
      {status.hotkeyError && (
        <p className="banner">
          {status.hotkeyError}. Open tuck from the tray icon, or set another "hotkey" in
          config.json and restart.
        </p>
      )}
      {status.state === "unlocked" && status.mode === "save" ? (
        <SaveView key={`save-${openCount}`} showTips={status.showKeyTips} />
      ) : status.state === "unlocked" ? (
        <SearchView key={`find-${openCount}`} onLocked={lockedWhileOpen} />
      ) : (
        <UnlockView
          key={`${status.state}-${openCount}`}
          mode={status.state === "noVault" ? "create" : "unlock"}
          vaultPath={status.vaultPath}
          hotkey={status.hotkey}
          quickUnlock={status.quickUnlock}
          askHelloNow={justOpened}
          onDone={refresh}
        />
      )}
    </main>
  );
}
