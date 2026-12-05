import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getStatus, hide, type Status } from "./api";
import { PasswordForm } from "./PasswordForm";
import { SearchView } from "./SearchView";

export function App() {
  const [status, setStatus] = useState<Status | null>(null);
  // Bumped each time the popup opens, so children reset and refocus.
  const [openCount, setOpenCount] = useState(0);

  const refresh = useCallback(() => {
    getStatus().then(setStatus, () => setStatus(null));
  }, []);

  useEffect(() => {
    refresh();
    const unlisten = listen("popup-shown", () => {
      refresh();
      setOpenCount((n) => n + 1);
    });
    return () => {
      void unlisten.then((stop) => stop());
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
    return <main className="popup">Loading…</main>;
  }

  return (
    <main className="popup">
      {status.state === "unlocked" ? (
        <SearchView key={openCount} onLocked={refresh} />
      ) : (
        <PasswordForm
          key={`${status.state}-${openCount}`}
          mode={status.state === "noVault" ? "create" : "unlock"}
          vaultPath={status.vaultPath}
          onDone={refresh}
        />
      )}
      {status.hotkeyError && (
        <p className="error">
          {status.hotkeyError}. Open tuck from the tray icon, or set another
          "hotkey" in config.json and restart.
        </p>
      )}
      <footer className="hint">
        {status.hotkey} opens · Esc closes · copied values clear after 30 s
      </footer>
    </main>
  );
}
