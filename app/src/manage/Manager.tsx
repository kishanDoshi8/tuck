// The management window: the vault as a tree on the left, the selected
// item, branch or the settings on the right. Locked, it shows the same
// unlock screen as the popup. Locking drops every edit and revealed value,
// because the panes holding them are unmounted.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  errorCode,
  errorText,
  getStatus,
  listItems,
  lock,
  undoDelete,
  undoableDelete,
  type Status,
  type TreeItem,
  type UndoableDelete,
} from "../shared/api";
import { Kbd } from "../shared/Kbd";
import { GettingStarted, type Hotkeys } from "../shared/GettingStarted";
import { UnlockView } from "../shared/UnlockView";
import { AddItems } from "./AddItems";
import { BranchDetails } from "./BranchDetails";
import { ItemDetails } from "./ItemDetails";
import { ItemTree } from "./ItemTree";
import { SettingsPage } from "./SettingsPage";
import { ancestors, buildTree, findNode, pathId } from "./tree";
import "./manage.css";

export function Manager() {
  const [status, setStatus] = useState<Status | null>(null);
  // Windows Hello is asked for only when the window has just opened, as in
  // the popup; after a lock in the window, Ctrl+H asks again.
  const [justOpened, setJustOpened] = useState(true);

  const refresh = useCallback(() => {
    getStatus().then(setStatus, () => setStatus(null));
  }, []);
  const onLocked = useCallback(() => {
    setJustOpened(false);
    refresh();
  }, [refresh]);

  useEffect(() => {
    refresh();
    const unlisten = listen("vault-locked", onLocked);
    return () => void unlisten.then((stop) => stop());
  }, [refresh, onLocked]);

  if (!status) return <main className="manager" />;
  if (status.state !== "unlocked") {
    return (
      <main className="manager manager-locked">
        <div className="unlock-card">
          <UnlockView
            mode={status.state === "noVault" ? "create" : "unlock"}
            vaultPath={status.vaultPath}
            hotkey={status.hotkey}
            quickUnlock={status.quickUnlock}
            askHelloNow={justOpened}
            onDone={refresh}
            escCloses={false}
          />
        </div>
      </main>
    );
  }
  return (
    <Workspace
      onLocked={onLocked}
      hotkeys={{ find: status.hotkey, save: status.saveHotkey, notes: status.notesHotkey }}
    />
  );
}

/** What the right pane shows. */
type Pane =
  | { kind: "item" | "branch"; path: string }
  | { kind: "add"; prefix: string }
  | { kind: "settings" }
  | { kind: "none" };

/** The item to select first: Ctrl+O in the popup passes it in the URL. */
function initialPane(): Pane {
  const select = new URLSearchParams(window.location.search).get("select");
  return select ? { kind: "item", path: select } : { kind: "none" };
}

function Workspace({ onLocked, hotkeys }: { onLocked: () => void; hotkeys: Hotkeys }) {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<TreeItem[]>([]);
  const [filters, setFilters] = useState<string[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState("");
  const [pane, setPane] = useState<Pane>(initialPane);
  const [open, setOpen] = useState<Set<string>>(() => {
    const first = initialPane();
    return new Set(first.kind === "item" ? ancestors(first.path).map(pathId) : []);
  });
  // Bumped when the vault changes, so the list and details reload.
  const [version, setVersion] = useState(0);
  // Unsaved edits in the right pane, and the action waiting for the user to
  // discard them.
  const dirty = useRef(false);
  const [pending, setPending] = useState<(() => void) | null>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  // The item the last delete removed, while the vault can still put it back
  // (until anything else is saved, here or from the popup).
  const [undoable, setUndoable] = useState<UndoableDelete | null>(null);

  const onDirty = useCallback((value: boolean) => {
    dirty.current = value;
  }, []);

  /** Runs `action` now, or after the user agrees to drop unsaved edits. */
  const guard = useCallback((action: () => void) => {
    if (dirty.current) setPending(() => action);
    else action();
  }, []);

  const showItem = useCallback((path: string, kind: "item" | "branch" = "item") => {
    setPane({ kind, path });
    setOpen((current) => {
      const next = new Set(current);
      for (const parent of ancestors(path)) next.add(pathId(parent));
      return next;
    });
  }, []);

  useEffect(() => {
    let current = true;
    listItems(query).then(
      (found) => {
        if (!current) return;
        setItems(found.items);
        setFilters(found.filters);
        setError("");
        setLoaded(true);
      },
      (e) => {
        if (!current) return;
        if (errorCode(e) === "locked") onLocked();
        else {
          setItems([]);
          setFilters([]);
          setError(errorText(e));
        }
      },
    );
    return () => {
      current = false;
    };
  }, [query, version, onLocked]);

  useEffect(() => {
    let current = true;
    undoableDelete().then(
      (deleted) => current && setUndoable(deleted),
      () => current && setUndoable(null),
    );
    return () => {
      current = false;
    };
  }, [version]);

  const undo = useCallback(() => {
    guard(() => {
      undoDelete().then(
        (key) => showItem(key),
        (e) => setError(errorText(e)),
      );
    });
  }, [guard, showItem]);

  // Typing a filter selects the best match, unless that would drop edits.
  // Quick add stays open: the filter is then for checking what exists.
  const best = items[0]?.key;
  useEffect(() => {
    if (query.trim() && best && !dirty.current) {
      setPane((current) => (current.kind === "add" ? current : { kind: "item", path: best }));
    }
  }, [query, best]);

  useEffect(() => {
    const changed = listen("vault-changed", () => setVersion((v) => v + 1));
    // The popup's Ctrl+O while this window is already open.
    const select = listen<string>("manage-select", (event) => guard(() => showItem(event.payload)));
    // Closing with unsaved edits asks first.
    const closing = getCurrentWindow().onCloseRequested((event) => {
      if (!dirty.current) return;
      event.preventDefault();
      setPending(() => () => {
        dirty.current = false;
        void getCurrentWindow().destroy();
      });
    });
    return () => {
      for (const stop of [changed, select, closing]) void stop.then((f) => f());
    };
  }, [guard, showItem]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === "f") {
        event.preventDefault();
        filterRef.current?.focus();
        filterRef.current?.select();
      } else if (event.ctrlKey && !event.shiftKey && event.key.toLowerCase() === "z" && undoable && !inTextField(event)) {
        // In a text field Ctrl+Z undoes typing, as everywhere.
        event.preventDefault();
        undo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [undoable, undo]);

  const nodes = useMemo(() => buildTree(items), [items]);
  const selectedPath = pane.kind === "item" || pane.kind === "branch" ? pane.path : null;
  const node = selectedPath ? findNode(nodes, selectedPath) : null;

  function select(path: string) {
    const target = findNode(nodes, path);
    // A branch that is not an item itself shows the branch pane.
    guard(() => showItem(path, target && !target.item ? "branch" : "item"));
  }

  /** Quick add starts under the selected branch, or the selected item's parent. */
  function startAdding() {
    let prefix = "";
    if (pane.kind === "branch") prefix = `${pane.path}.`;
    else if (pane.kind === "item") {
      const parents = ancestors(pane.path);
      prefix = parents.length > 0 ? `${parents[parents.length - 1]}.` : "";
    } else if (pane.kind === "add") return;
    guard(() => setPane({ kind: "add", prefix }));
  }

  async function onLock() {
    try {
      await lock();
    } catch (e) {
      setError(errorText(e));
      return;
    }
    dirty.current = false;
    onLocked();
  }

  return (
    <main className="manager">
      <ItemTree
        items={items}
        filters={filters}
        query={query}
        onQuery={setQuery}
        error={error}
        loaded={loaded}
        selected={selectedPath}
        onSelect={select}
        open={open}
        onOpen={(path, isOpen) =>
          setOpen((current) => {
            const next = new Set(current);
            if (isOpen) next.add(pathId(path));
            else next.delete(pathId(path));
            return next;
          })
        }
        settingsOpen={pane.kind === "settings"}
        onSettings={() => guard(() => setPane({ kind: "settings" }))}
        addOpen={pane.kind === "add"}
        onAdd={startAdding}
        onLock={() => void onLock()}
        filterRef={filterRef}
      />

      <div className="main-pane">
        {pending && (
          <div className="action-bar discard-bar" role="alert">
            <span className="action-text">You have unsaved changes.</span>
            <button type="button" className="button" onClick={() => setPending(null)} autoFocus>
              Keep editing
            </button>
            <button
              type="button"
              className="button button-danger"
              onClick={() => {
                const action = pending;
                setPending(null);
                dirty.current = false;
                action();
              }}
            >
              Discard
            </button>
          </div>
        )}

        {undoable && (
          <div className="action-bar undo-bar" role="status">
            <span className="action-text">{deletedText(undoable)}</span>
            <span className="hint-item">
              <Kbd>Ctrl</Kbd>
              <Kbd>Z</Kbd>
            </span>
            <button type="button" className="button" onClick={undo}>
              Undo
            </button>
          </div>
        )}

        {pane.kind === "settings" ? (
          <SettingsPage onDirty={onDirty} />
        ) : pane.kind === "add" ? (
          <AddItems
            prefix={pane.prefix}
            onOpen={(key) => guard(() => showItem(key))}
            onDone={() => guard(() => setPane({ kind: "none" }))}
            onDirty={onDirty}
            onLocked={onLocked}
          />
        ) : pane.kind === "branch" && node ? (
          <BranchDetails
            path={node.path}
            isItem={node.item !== null}
            version={version}
            onRenamed={(path) => showItem(path, "branch")}
            onShowItem={() => showItem(node.path)}
            onOpen={(key) => guard(() => showItem(key))}
            onAdd={startAdding}
            onDirty={onDirty}
            onLocked={onLocked}
          />
        ) : pane.kind === "item" ? (
          // Shown even when the filter hides the item: filtering should not
          // take away what the user is looking at.
          <ItemDetails
            key={pathId(pane.path)}
            itemKey={pane.path}
            version={version}
            childCount={node ? node.count - 1 : 0}
            onSaved={(key) => showItem(key)}
            onDeleted={() => setPane({ kind: "none" })}
            onDirty={onDirty}
            onLocked={onLocked}
            onRenameBranch={() => showItem(pane.path, "branch")}
          />
        ) : (
          <EmptyPane count={items.length} filtering={query.trim() !== ""} hotkeys={hotkeys} onAdd={startAdding} />
        )}
      </div>
    </main>
  );
}

function EmptyPane({
  count,
  filtering,
  hotkeys,
  onAdd,
}: {
  count: number;
  filtering: boolean;
  hotkeys: Hotkeys;
  onAdd: () => void;
}) {
  if (count === 0 && !filtering) {
    return (
      <section className="details empty-pane">
        <GettingStarted hotkeys={hotkeys}>
          <p>
            Or add several here:{" "}
            <button type="button" className="link" onClick={onAdd}>
              Quick add
            </button>
            .
          </p>
        </GettingStarted>
      </section>
    );
  }
  return (
    <section className="details empty-pane">
      <p>Select an item to see or edit it, or press Add to save new ones.</p>
      <p className="field-help">
        <kbd className="kbd">↑</kbd> <kbd className="kbd">↓</kbd> move,{" "}
        <kbd className="kbd">←</kbd> <kbd className="kbd">→</kbd> close and open branches,{" "}
        <kbd className="kbd">Ctrl</kbd> <kbd className="kbd">F</kbd> filter.
      </p>
    </section>
  );
}

/** Whether a key press is typing in a text field, where Ctrl+Z is the field's. */
function inTextField(event: KeyboardEvent): boolean {
  const target = event.target;
  return (
    target instanceof HTMLTextAreaElement ||
    (target instanceof HTMLInputElement && !["checkbox", "radio", "button"].includes(target.type)) ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/** The undo bar's text: one item by name, or how many expired items went. */
function deletedText({ keys, expired }: UndoableDelete) {
  if (!expired) {
    return (
      <>
        Deleted <code>{keys[0]}</code>.
      </>
    );
  }
  if (keys.length === 1) {
    return (
      <>
        Deleted the expired item <code>{keys[0]}</code>.
      </>
    );
  }
  return <>Deleted {keys.length} expired items, starting with <code>{keys[0]}</code>.</>;
}
