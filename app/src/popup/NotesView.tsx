import { useCallback, useEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  checkPaste,
  checkSave,
  errorCode,
  errorText,
  openNotes,
  openPinnedNote,
  pinNote,
  readNote,
  unpinNote,
  saveItem,
  typeLabel,
  utcOffsetSeconds,
  writeNote,
  type NoteContent,
  type NoteFormat,
  type NoteStamp,
  type PastedSecret,
} from "../shared/api";
import { Hint, ShortcutsHint } from "../shared/Kbd";
import { NoteIcon, PinIcon, UnpinIcon } from "../shared/icons";
import { NoteList } from "./NoteList";

/** How long after the last keystroke a note is saved. */
const SAVE_AFTER_MS = 500;

/**
 * The note being edited, as the file knows it. Saves of one note run one
 * after another and update this object, so a later save sends the stamp of
 * the one before; a new note gets a new object, so a save of the previous
 * note that finishes late cannot change it.
 */
interface Doc {
  /** null until a new note is first saved. */
  name: string | null;
  format: NoteFormat;
  stamp: NoteStamp | null;
  readOnly: boolean;
}

const NEW_DOC = (): Doc => ({ name: null, format: { crlf: false, bom: false }, stamp: null, readOnly: false });

type SaveState = "saved" | "editing" | "saving";

/** A secret pasted into the note, offered a move into the vault. */
interface Nudge {
  value: string;
  kind: string;
  /** Where it was pasted, to find it again if the text around it changes. */
  at: number;
}

/** What a moved secret leaves in the note (docs/SPEC.md, "Notes"). */
const pointer = (key: string) => `→ vault: ${key}`;

interface Props {
  /**
   * Where the note is edited: the popup's Notes view, or a note window (a
   * pinned note, docs/SPEC.md "Notes", Pinning). A note window edits its one
   * note: no list, no new note; Ctrl+P unpins and closes it.
   */
  place?: "popup" | "window";
  /** On screen and in charge of the keyboard (see Popup). */
  active: boolean;
  /** The vault is open, so a pasted secret can be moved into it. */
  unlocked: boolean;
  /** Show the unlock form; the popup comes back to Notes after unlocking. */
  onNeedUnlock: () => void;
  /** Changes when the view should focus its field again. */
  focusKey: number;
  /** The shortcut list; the popup has one, a note window does not. */
  onShowShortcuts?: () => void;
}

/**
 * Notes (docs/SPEC.md, "Notes"): a plain text scratchpad saved as Markdown
 * files outside the vault, so it works while the vault is locked. Opens on
 * the last edited note with the cursor at the end; saves as you type.
 */
export function NotesView({ place = "popup", active, unlocked, onNeedUnlock, focusKey, onShowShortcuts }: Props) {
  const inWindow = place === "window";
  const [loaded, setLoaded] = useState(false);
  const [synced, setSynced] = useState(false);
  const [folder, setFolder] = useState("");
  const [text, setText] = useState("");
  const [readOnly, setReadOnly] = useState(false);
  const [problem, setProblem] = useState("");
  const [saveState, setSaveState] = useState<SaveState>("saved");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  // Ctrl+L: the list of all notes shows in place of the editor.
  const [listing, setListing] = useState(false);
  // The secrets nudge: the pasted secret, and the key field when moving it.
  const [nudge, setNudge] = useState<Nudge | null>(null);
  const [moving, setMoving] = useState(false);
  const [moveKey, setMoveKey] = useState("");
  const [moveError, setMoveError] = useState("");
  // Waiting for the vault to unlock to finish a move.
  const [moveAfterUnlock, setMoveAfterUnlock] = useState<boolean | null>(null);
  const editorRef = useRef<HTMLTextAreaElement>(null);
  const moveKeyRef = useRef<HTMLInputElement>(null);
  // While a paste is checked, and while the nudge shows, the note is not
  // saved, so a secret the user moves into the vault never reaches the file.
  // Closing the popup saves anyway: typed text is never lost.
  const held = useRef(false);
  // Pastes still being checked, and whether the nudge shows (see onPaste).
  const checking = useRef(0);
  const nudgeShown = useRef(false);

  const doc = useRef<Doc>(NEW_DOC());
  const textRef = useRef("");
  // Typed since the last save was queued.
  const dirty = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const queue = useRef<Promise<void>>(Promise.resolve());
  // After unmounting, saves still run but must not set state.
  const mounted = useRef(true);

  /** Queues a save of what is typed, if anything changed. `force` saves even
   * while a pasted secret is held back (the popup is closing). */
  const flush = useCallback((force = false) => {
    window.clearTimeout(timer.current);
    if (!dirty.current || (held.current && !force)) return queue.current;
    dirty.current = false;
    const target = doc.current;
    const snapshot = textRef.current;
    if (mounted.current) setSaveState("saving");
    queue.current = queue.current.then(async () => {
      try {
        const saved = await writeNote({
          name: target.name,
          text: snapshot,
          format: target.format,
          stamp: target.stamp,
          utcOffsetSeconds: utcOffsetSeconds(null),
        });
        target.name = saved.name ?? target.name;
        target.stamp = saved.stamp ?? target.stamp;
        if (!mounted.current) return;
        if (!dirty.current) setSaveState("saved");
        if (saved.keptOther) {
          setMessage(`The file changed in another program; that version is kept as ${saved.keptOther}.`);
        }
      } catch (e) {
        // Try again with the next keystroke or when the popup closes.
        dirty.current = true;
        if (mounted.current) {
          setError(errorText(e));
          setSaveState("editing");
        }
      }
    });
    return queue.current;
  }, []);

  function show(content: NoteContent | null) {
    doc.current = content
      ? { name: content.name, format: content.format, stamp: content.stamp, readOnly: content.readOnly }
      : NEW_DOC();
    const body = content?.text ?? "";
    textRef.current = body;
    dirty.current = false;
    setText(body);
    setReadOnly(Boolean(content && (content.readOnly || content.text === null)));
    setProblem(
      content?.problem ??
        (content?.readOnly ? `${content.name} is larger than 1 MB, so it opens read-only here.` : ""),
    );
    setSaveState("saved");
    setMessage("");
    setError("");
    endNudge();
  }

  function endNudge() {
    nudgeShown.current = false;
    held.current = checking.current > 0;
    setNudge(null);
    setMoving(false);
    setMoveKey("");
    setMoveError("");
    setMoveAfterUnlock(null);
  }

  /** Esc on the nudge: the secret stays in the note, which saves now. */
  function keepInNote() {
    endNudge();
    editorRef.current?.focus();
    void flush();
  }

  function onPaste(event: ClipboardEvent<HTMLTextAreaElement>) {
    const pasted = event.clipboardData.getData("text");
    if (!pasted.trim() || readOnly) return;
    const at = event.currentTarget.selectionStart;
    const target = doc.current;
    held.current = true;
    checking.current += 1;
    // Refs, not state: a second paste can be answered before the first, and
    // state read here would be from the render of this paste.
    const answered = (found: PastedSecret | null) => {
      checking.current -= 1;
      if (!mounted.current) return;
      if (found && doc.current === target) {
        nudgeShown.current = true;
        const offset = pasted.indexOf(found.value);
        setNudge({ ...found, at: at + Math.max(offset, 0) });
        setMoving(false);
        setMoveError("");
      }
      // Saved only once no paste is being checked and no secret waits.
      if (!nudgeShown.current && checking.current === 0) {
        held.current = false;
        void flush();
      }
    };
    checkPaste(pasted).then(answered, () => answered(null));
  }

  /** Saves the pasted secret in the vault, then puts a pointer in its place. */
  async function moveToVault(overwrite: boolean) {
    if (!nudge) return;
    setMoveError("");
    try {
      const check = await checkSave(moveKey, nudge.value);
      if (!check.key) {
        setMoveError(check.error ?? "Type a key, e.g. postgres.local.password");
        return;
      }
      if (check.existing && !overwrite) {
        setMoveError(`${check.existing.key} already exists. Ctrl+Enter replaces it.`);
        return;
      }
      const outcome = await saveItem({
        input: moveKey,
        value: nudge.value,
        overwrite,
        fromClipboard: false,
        utcOffsetSeconds: utcOffsetSeconds(check.expiryDate),
      });
      const current = textRef.current;
      const where = nearest(current, nudge.value, nudge.at);
      if (where >= 0) {
        replaceText(current.slice(0, where) + pointer(outcome.key) + current.slice(where + nudge.value.length));
        setMessage(`Moved to the vault as ${outcome.key}. The note points to it.`);
      } else {
        setMessage(`Saved in the vault as ${outcome.key}. The pasted text changed, so the note was left as it is.`);
      }
      endNudge();
      void flush();
      editorRef.current?.focus();
    } catch (e) {
      if (errorCode(e) === "locked") {
        setMoveAfterUnlock(overwrite);
        onNeedUnlock();
      } else {
        setMoveError(errorText(e));
      }
    }
  }

  // Back from the unlock form: finish the move that needed it.
  useEffect(() => {
    if (active && unlocked && moveAfterUnlock !== null) {
      const overwrite = moveAfterUnlock;
      setMoveAfterUnlock(null);
      void moveToVault(overwrite);
    }
    // moveToVault reads the latest state; running on these changes is enough.
  }, [active, unlocked, moveAfterUnlock]);

  function replaceText(next: string) {
    textRef.current = next;
    setText(next);
    dirty.current = true;
  }

  function startMove() {
    setMoving(true);
    setMoveError("");
    // The key field appears with this render.
    window.setTimeout(() => moveKeyRef.current?.focus(), 0);
  }

  function onMoveKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter") {
      event.preventDefault();
      void moveToVault(event.ctrlKey);
    } else if (event.key === "Escape") {
      // Back to the note; the nudge stays (see Popup for Esc).
      event.preventDefault();
      setMoving(false);
      editorRef.current?.focus();
    }
  }

  useEffect(() => {
    mounted.current = true;
    (inWindow ? openPinnedNote() : openNotes()).then(
      (start) => {
        if (!mounted.current) return;
        setFolder(start.folder);
        setSynced(start.synced);
        show(start.note);
        setLoaded(true);
      },
      (e) => {
        if (!mounted.current) return;
        setError(errorText(e));
        setLoaded(true);
      },
    );
    return () => {
      // Closing the popup or reopening it: save what was typed.
      mounted.current = false;
      void flush(true);
    };
  }, [flush, inWindow]);

  // A note window: closing it (the title bar's X, Alt+F4) saves first; Tauri
  // destroys the window once this resolves. Moving to another window saves
  // too, so quitting tuck from the tray loses nothing typed.
  useEffect(() => {
    if (!inWindow) return;
    // Closed by the user: the note no longer reopens when tuck starts.
    const closing = getCurrentWindow().onCloseRequested(async () => {
      await flush(true);
      await unpinNote().catch(() => {});
    });
    const onBlur = () => void flush();
    window.addEventListener("blur", onBlur);
    return () => {
      void closing.then((stop) => stop());
      window.removeEventListener("blur", onBlur);
    };
  }, [inWindow, flush]);

  // Switching to another view saves too.
  useEffect(() => {
    if (!active) void flush();
  }, [active, flush]);

  // Focus the editor when shown. When a note opens, the cursor goes to the
  // end to carry on writing; coming back to it, it stays where it was.
  const cursorPlaced = useRef(false);
  useEffect(() => {
    const editor = editorRef.current;
    if (!active || !loaded || listing || !editor) return;
    editor.focus();
    if (!cursorPlaced.current) {
      cursorPlaced.current = true;
      editor.setSelectionRange(editor.value.length, editor.value.length);
      editor.scrollTop = editor.scrollHeight;
    }
  }, [active, focusKey, loaded, listing]);

  function onChange(next: string) {
    textRef.current = next;
    setText(next);
    dirty.current = true;
    setSaveState("editing");
    setError("");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void flush(), SAVE_AFTER_MS);
  }

  /**
   * Ctrl+P in the popup: saves the note, then opens it in its own window
   * (pins it). The popup hides and starts on another note next time, so the
   * file is edited in one place only.
   */
  async function pin(name: string | null = doc.current.name) {
    // A pasted secret waits for an answer first; pinning must not save it.
    if (nudge) return;
    const current = name === doc.current.name;
    if (current) await flush();
    try {
      await pinNote(current ? doc.current.name : name);
      if (current && mounted.current) {
        show(null);
        cursorPlaced.current = false;
      }
    } catch (e) {
      if (mounted.current) setError(errorText(e));
      throw e;
    }
  }

  /** Ctrl+P in a note window: saves the note and closes the window. */
  async function unpin() {
    await flush(true);
    await unpinNote().catch(() => {});
    await getCurrentWindow().destroy();
  }

  function newNote() {
    endNudge();
    void flush();
    show(null);
    setListing(false);
    editorRef.current?.focus();
  }

  /** Ctrl+L: saves the note first, so the list shows it as it is. */
  async function showList() {
    endNudge();
    await flush();
    if (mounted.current) setListing(true);
  }

  async function openNote(name: string) {
    endNudge();
    await flush();
    try {
      const content = await readNote(name);
      if (!mounted.current) return;
      show(content);
      cursorPlaced.current = false;
      setListing(false);
    } catch (e) {
      setError(errorText(e));
    }
  }

  function onDeleted(name: string) {
    // The note in the editor is gone: start a new one rather than saving
    // it back into the notes folder.
    if (doc.current.name === name) {
      show(null);
      cursorPlaced.current = false;
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    const ctrlOnly = event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    if (nudge && ctrlOnly && event.key === "Enter") {
      event.preventDefault();
      startMove();
    } else if (nudge && event.key === "Escape") {
      // Keeps the secret in the note; a second Esc closes the popup.
      event.preventDefault();
      keepInNote();
    } else if (ctrlOnly && event.key.toLowerCase() === "p") {
      event.preventDefault();
      if (inWindow) void unpin();
      else pin().catch(() => {});
    } else if (!inWindow && ctrlOnly && event.key.toLowerCase() === "n") {
      // A note window edits its one note: no new note, no list.
      event.preventDefault();
      newNote();
    } else if (!inWindow && ctrlOnly && event.key.toLowerCase() === "l") {
      event.preventDefault();
      void showList();
    } else if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !readOnly) {
      // A tab character, as in Notepad. Inserted as typing, so Ctrl+Z undoes it.
      event.preventDefault();
      if (!document.execCommand("insertText", false, "\t")) {
        event.currentTarget.setRangeText("\t", event.currentTarget.selectionStart, event.currentTarget.selectionEnd, "end");
        onChange(event.currentTarget.value);
      }
    }
  }

  const title = noteTitle(text) || (doc.current.name ? "Untitled note" : "New note");
  const status = error || message || problem;

  // A note window's title is the note's, for Alt+Tab and the taskbar.
  useEffect(() => {
    if (inWindow) void getCurrentWindow().setTitle(`${title} – tuck`).catch(() => {});
  }, [inWindow, title]);

  if (listing) {
    return (
      <section className="palette notes-view">
        <NoteList
          active={active}
          focusKey={focusKey}
          current={doc.current.name}
          onOpen={(name) => void openNote(name)}
          onBack={() => setListing(false)}
          onPin={(name) => pin(name)}
          onNew={newNote}
          onDeleted={onDeleted}
          onShowShortcuts={onShowShortcuts ?? (() => {})}
        />
      </section>
    );
  }

  return (
    <section className="palette notes-view">
      <div className="note-bar">
        <SaveMark state={saveState} named={Boolean(doc.current.name)} />
        <span className="note-title">{title}</span>
        <span
          className="badge badge-warn"
          title={`Notes are plain files in ${folder}. Keep passwords and tokens in the vault.`}
        >
          {synced ? "Not encrypted · in OneDrive" : "Not encrypted"}
        </span>
        <button
          type="button"
          className="icon-button"
          // Keep keyboard focus in the note.
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => (inWindow ? void unpin() : void pin().catch(() => {}))}
          title={inWindow ? "Unpin: close this window (Ctrl+P)" : "Pin: open in its own window (Ctrl+P)"}
          aria-label={inWindow ? "Unpin the note" : "Pin the note"}
        >
          {inWindow ? <UnpinIcon /> : <PinIcon />}
        </button>
      </div>
      <textarea
        ref={editorRef}
        className="note-editor"
        value={text}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={onKeyDown}
        onPaste={onPaste}
        readOnly={readOnly || !loaded}
        spellCheck={false}
        aria-label="Note"
        placeholder={loaded ? "Type a note. It saves as you type." : ""}
      />
      {nudge && (
        <div className="nudge" role="alert">
          {moving ? (
            <>
              <input
                ref={moveKeyRef}
                className="nudge-key"
                placeholder="Save as… e.g. postgres.local.password"
                value={moveKey}
                onChange={(e) => {
                  setMoveKey(e.target.value);
                  setMoveError("");
                }}
                onKeyDown={onMoveKeyDown}
                spellCheck={false}
                aria-label="Key to save the secret under"
              />
              <span className="nudge-text">
                {moveError || (moveAfterUnlock !== null ? "Unlock the vault to finish." : "")}
              </span>
            </>
          ) : (
            <span className="nudge-text">
              This looks like a secret ({typeLabel(nudge.kind)}). Notes are not encrypted: move it to
              the vault?
            </span>
          )}
        </div>
      )}
      {status && <p className={error || problem ? "status status-error" : "status"}>{status}</p>}
      <footer className="legend">
        {nudge && moving ? (
          <>
            <Hint keys={["↵"]} label="Save in the vault" />
            <Hint keys={["Esc"]} label="Back to the note" />
          </>
        ) : nudge ? (
          <>
            <Hint keys={["Ctrl", "↵"]} label="Move to the vault" />
            <Hint keys={["Esc"]} label="Keep in the note" />
          </>
        ) : inWindow ? (
          <Hint keys={["Ctrl", "P"]} label="Unpin and close" />
        ) : (
          <>
            <Hint keys={["Ctrl", "N"]} label="New note" />
            <Hint keys={["Ctrl", "L"]} label="All notes" />
            <Hint keys={["Ctrl", "P"]} label="Pin" />
          </>
        )}
        {onShowShortcuts && <ShortcutsHint onClick={onShowShortcuts} />}
      </footer>
    </section>
  );
}

/**
 * The note icon, which turns into a quiet grey ring while the note has
 * changes not saved yet (typing, then saving), in the same place and size so
 * nothing moves. The words are for screen readers and the tooltip.
 */
function SaveMark({ state, named }: { state: SaveState; named: boolean }) {
  const pending = state !== "saved";
  const label = pending ? "Saving…" : named ? "Saved" : "";
  return (
    <span className="note-mark" title={label || "Saves as you type"}>
      {pending ? <span className="spinner spinner-quiet" aria-hidden="true" /> : <NoteIcon />}
      <span className="visually-hidden" role="status">
        {label}
      </span>
    </span>
  );
}

/**
 * The note's title: its first line with text, without Markdown heading marks.
 * The same rule as `tuck_core::notes::title`.
 */
function noteTitle(text: string): string {
  const line = text.split("\n").map((l) => l.trim()).find((l) => l !== "") ?? "";
  return line.replace(/^#+/, "").trim().slice(0, 80);
}

/**
 * Where `value` is in `text`, the occurrence nearest `at`, or -1. Typing
 * before the paste moves it, so the recorded position is only a hint.
 */
function nearest(text: string, value: string, at: number): number {
  let best = -1;
  for (let i = text.indexOf(value); i >= 0; i = text.indexOf(value, i + 1)) {
    if (best < 0 || Math.abs(i - at) < Math.abs(best - at)) best = i;
  }
  return best;
}
