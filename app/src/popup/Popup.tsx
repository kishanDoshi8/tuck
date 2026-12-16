import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  getStatus,
  hide,
  openManager,
  setView as tellView,
  type Mode,
  type Status,
} from "../shared/api";
import { keepFocusOnClick } from "../shared/browserKeys";
import { UnlockView } from "../shared/UnlockView";
import { NotesView } from "./NotesView";
import { SaveView } from "./SaveView";
import { SearchView } from "./SearchView";
import { ShortcutList } from "./ShortcutList";
import { ViewStrip } from "./ViewStrip";
import { nextView } from "./views";

/** An Esc within this time of one that went back counts as the same press. */
const SAME_PRESS_MS = 300;

export function Popup() {
  const [status, setStatus] = useState<Status | null>(null);
  // Bumped each time the popup opens, so the views start fresh and refocus.
  const [openCount, setOpenCount] = useState(0);
  // Blank while hidden, so reopening never shows the previous contents.
  const [visible, setVisible] = useState(true);
  const visibleRef = useRef(true);
  // True from the moment the popup opens until something else happens; the
  // unlock view asks Windows Hello only then, not after a manual lock.
  const [justOpened, setJustOpened] = useState(true);
  // The view on screen, and the views shown since the popup opened. A view
  // is created the first time it is shown (so Save reads the clipboard then)
  // and kept while the popup is open, so switching back loses nothing.
  const [view, setView] = useState<Mode>("find");
  const [shown, setShown] = useState<Mode[]>([]);
  const [listOpen, setListOpen] = useState(false);
  // Bumped to make the view on screen focus its text field again.
  const [focusKey, setFocusKey] = useState(0);

  // Notes asked for the unlock form to move a pasted secret into the vault:
  // go back to Notes once the vault is open.
  const returnToNotes = useRef(false);

  // The popup can open at startup before the "popup-shown" listener exists;
  // then the first status says which view it opened on.
  const firstStatus = useRef(true);

  const refresh = useCallback(() => {
    getStatus().then(
      (next) => {
        setStatus(next);
        if (firstStatus.current) {
          firstStatus.current = false;
          setView(next.mode);
          setShown([next.mode]);
        }
      },
      () => setStatus(null),
    );
  }, []);

  const showView = useCallback((next: Mode) => {
    setView(next);
    setShown((views) => (views.includes(next) ? views : [...views, next]));
    setListOpen(false);
    setFocusKey((n) => n + 1);
  }, []);

  // Locked from the popup or in the background: show the unlock view, but
  // leave Windows Hello for the next time the popup opens.
  const lockedWhileOpen = useCallback(() => {
    setJustOpened(false);
    refresh();
  }, [refresh]);

  useEffect(() => {
    refresh();
    const unlisten = listen<Mode>("popup-shown", (event) => {
      if (visibleRef.current) {
        // Another view's hotkey while the popup is open: switch, keeping
        // what was typed in the other views.
        showView(event.payload);
        return;
      }
      refresh();
      returnToNotes.current = false;
      setOpenCount((n) => n + 1);
      setView(event.payload);
      setShown([event.payload]);
      setListOpen(false);
      visibleRef.current = true;
      setVisible(true);
      setJustOpened(true);
    });
    const unlistenHidden = listen("popup-hidden", () => {
      visibleRef.current = false;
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
  }, [refresh, lockedWhileOpen, showView]);

  const unlocked = status?.state === "unlocked";

  const switchTo = useCallback(
    (next: Mode) => {
      showView(next);
      // So the hotkey of the view now showing closes the popup.
      tellView(next).catch(() => {});
    },
    [showView],
  );

  const needUnlock = useCallback(() => {
    returnToNotes.current = true;
    switchTo("find");
  }, [switchTo]);

  useEffect(() => {
    if (unlocked && returnToNotes.current) {
      returnToNotes.current = false;
      switchTo("notes");
    }
  }, [unlocked, switchTo]);

  // When an Esc press last went back instead of closing (see onKey below).
  const lastEscUsed = useRef(-Infinity);

  const toggleList = useCallback(() => {
    setListOpen((open) => !open);
    setFocusKey((n) => n + 1);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const ctrlOnly = event.ctrlKey && !event.altKey && !event.metaKey;
      if (event.key === "Escape") {
        // One Esc press does one thing: going back (a view used it, or the
        // shortcut list closes) never also closes the popup. Esc held down
        // repeats, and a press can arrive twice; both are ignored.
        if (event.defaultPrevented) {
          lastEscUsed.current = event.timeStamp;
          return;
        }
        event.preventDefault();
        if (listOpen) {
          toggleList();
          lastEscUsed.current = event.timeStamp;
        } else if (!event.repeat && event.timeStamp - lastEscUsed.current > SAME_PRESS_MS) {
          void hide();
        }
      } else if (status && ctrlOnly && event.key === "/") {
        event.preventDefault();
        toggleList();
      } else if (status && ctrlOnly && event.key === "Tab") {
        event.preventDefault();
        switchTo(nextView(view, event.shiftKey ? -1 : 1));
      } else if (event.ctrlKey && event.key.toLowerCase() === "o" && !event.defaultPrevented) {
        // From any view; the search view handles it first to pass its item.
        event.preventDefault();
        void openManager(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [status, view, listOpen, switchTo, toggleList]);

  if (!status || !visible) {
    return <main className="popup" />;
  }

  return (
    <main className="popup" onMouseDown={keepFocusOnClick}>
      {status.warnings.map((warning) => (
        <p key={warning} className="banner">
          {warning}
        </p>
      ))}
      {status.hotkeyError && (
        <p className="banner">
          {status.hotkeyError}. Open tuck from the tray icon, and pick another hotkey in
          Manage, Settings.
        </p>
      )}
      <ViewStrip current={view} onPick={switchTo} />
      {listOpen && (
        <ShortcutList
          view={view}
          hotkeys={{ find: status.hotkey, save: status.saveHotkey, notes: status.notesHotkey }}
          enterPastes={status.enterPastes}
        />
      )}
      {/* Search and Save need the vault; Notes do not (ADR 0005). One unlock
          form serves both, kept while switching so Windows Hello is not
          asked again. */}
      {!unlocked && (shown.includes("find") || shown.includes("save")) && (
        <div className="view" hidden={listOpen || view === "notes"}>
          <UnlockView
            key={`${status.state}-${openCount}`}
            mode={status.state === "noVault" ? "create" : "unlock"}
            vaultPath={status.vaultPath}
            hotkey={status.hotkey}
            quickUnlock={status.quickUnlock}
            askHelloNow={justOpened}
            onDone={refresh}
            focusKey={listOpen || view === "notes" ? undefined : focusKey}
          />
        </div>
      )}
      {unlocked && (
        <>
          {shown.includes("find") && (
            <div className="view" hidden={listOpen || view !== "find"}>
              <SearchView
                key={`find-${openCount}`}
                active={!listOpen && view === "find"}
                focusKey={focusKey}
                onLocked={lockedWhileOpen}
                onShowShortcuts={toggleList}
                hotkeys={{ find: status.hotkey, save: status.saveHotkey, notes: status.notesHotkey }}
                enterPastes={status.enterPastes}
              />
            </div>
          )}
          {shown.includes("save") && (
            <div className="view" hidden={listOpen || view !== "save"}>
              <SaveView
                key={`save-${openCount}`}
                showTips={status.showKeyTips}
                active={!listOpen && view === "save"}
                focusKey={focusKey}
                onShowShortcuts={toggleList}
              />
            </div>
          )}
        </>
      )}
      {shown.includes("notes") && (
        <div className="view" hidden={listOpen || view !== "notes"}>
          <NotesView
            key={`notes-${openCount}`}
            active={!listOpen && view === "notes"}
            unlocked={unlocked}
            onNeedUnlock={needUnlock}
            focusKey={focusKey}
            onShowShortcuts={toggleList}
            formatting={status?.notesFormatting ?? true}
          />
        </div>
      )}
    </main>
  );
}
