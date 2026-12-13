import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getStatus, type Status } from "../shared/api";
import { keepFocusOnClick } from "../shared/browserKeys";
import { UnlockView } from "../shared/UnlockView";
import { NotesView } from "../popup/NotesView";

/**
 * A pinned note in its own window (docs/SPEC.md, "Notes", Pinning): the
 * Notes editor for one note, in a window that shows in Alt+Tab and the
 * taskbar. Like Notes in the popup it works while the vault is locked; moving
 * a pasted secret to the vault shows the unlock form here, then goes back.
 */
export function NoteWindow() {
  const [status, setStatus] = useState<Status | null>(null);
  // The unlock form shows in place of the note, to finish moving a secret.
  const [unlocking, setUnlocking] = useState(false);
  const [focusKey, setFocusKey] = useState(0);

  const refresh = useCallback(() => {
    getStatus().then(setStatus, () => setStatus(null));
  }, []);

  useEffect(() => {
    refresh();
    // The vault can lock or unlock elsewhere (the popup, the tray, idle).
    const locked = listen("vault-locked", refresh);
    window.addEventListener("focus", refresh);
    return () => {
      void locked.then((stop) => stop());
      window.removeEventListener("focus", refresh);
    };
  }, [refresh]);

  const unlocked = status?.state === "unlocked";

  const backToNote = useCallback(() => {
    setUnlocking(false);
    setFocusKey((n) => n + 1);
  }, []);

  // Unlocked: back to the note, which finishes the move.
  useEffect(() => {
    if (unlocked && unlocking) backToNote();
  }, [unlocked, unlocking, backToNote]);

  // Esc on the unlock form goes back to the note; the secret stays there.
  useEffect(() => {
    if (!unlocking) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) {
        event.preventDefault();
        backToNote();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [unlocking, backToNote]);

  const needUnlock = useCallback(() => {
    refresh();
    setUnlocking(true);
  }, [refresh]);

  const showUnlock = unlocking && status !== null && !unlocked;

  return (
    <main className="popup note-window" onMouseDown={keepFocusOnClick}>
      {showUnlock && (
        <div className="view">
          <UnlockView
            mode={status.state === "noVault" ? "create" : "unlock"}
            vaultPath={status.vaultPath}
            hotkey={status.hotkey}
            quickUnlock={status.quickUnlock}
            // The user asked for it (moving a secret), so Windows Hello may ask now.
            askHelloNow
            escCloses={false}
            onDone={refresh}
            focusKey={focusKey}
          />
        </div>
      )}
      <div className="view" hidden={showUnlock}>
        <NotesView
          place="window"
          active={!showUnlock}
          unlocked={unlocked}
          onNeedUnlock={needUnlock}
          focusKey={focusKey}
          formatting={status?.notesFormatting ?? true}
        />
      </div>
    </main>
  );
}
