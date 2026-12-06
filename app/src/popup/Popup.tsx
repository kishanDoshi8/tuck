import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getStatus, hide, type Mode, type Status } from "../shared/api";
import { UnlockView } from "./UnlockView";
import { SaveView } from "./SaveView";
import { SearchView } from "./SearchView";

export function Popup() {
  const [status, setStatus] = useState<Status | null>(null);
  // Bumped each time the popup opens, so children reset and refocus.
  const [openCount, setOpenCount] = useState(0);

  const refresh = useCallback(() => {
    getStatus().then(setStatus, () => setStatus(null));
  }, []);

  useEffect(() => {
    refresh();
    const unlisten = listen<Mode>("popup-shown", () => {
      refresh();
      setOpenCount((n) => n + 1);
    });
    // The vault can lock by itself (sleep, idle, password age) or from the
    // tray while the popup is open.
    const unlistenLock = listen("vault-locked", refresh);
    return () => {
      void unlisten.then((stop) => stop());
      void unlistenLock.then((stop) => stop());
    };
  }, [refresh]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void hide();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!status) {
    return <main className="popup" />;
  }

  return (
    <main className="popup">
      {status.hotkeyError && (
        <p className="banner">
          {status.hotkeyError}. Open tuck from the tray icon, or set another "hotkey" in
          config.json and restart.
        </p>
      )}
      {status.state === "unlocked" && status.mode === "save" ? (
        <SaveView key={`save-${openCount}`} showTips={status.showKeyTips} />
      ) : status.state === "unlocked" ? (
        <SearchView key={`find-${openCount}`} onLocked={refresh} />
      ) : (
        <UnlockView
          key={`${status.state}-${openCount}`}
          mode={status.state === "noVault" ? "create" : "unlock"}
          vaultPath={status.vaultPath}
          hotkey={status.hotkey}
          quickUnlock={status.quickUnlock}
          onDone={refresh}
        />
      )}
    </main>
  );
}
