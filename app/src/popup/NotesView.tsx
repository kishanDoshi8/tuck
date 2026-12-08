import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  errorText,
  openNotes,
  readNote,
  utcOffsetSeconds,
  writeNote,
  type NoteContent,
  type NoteFormat,
  type NoteStamp,
} from "../shared/api";
import { Hint, ShortcutsHint } from "../shared/Kbd";
import { NoteIcon } from "../shared/icons";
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

interface Props {
  /** On screen and in charge of the keyboard (see Popup). */
  active: boolean;
  /** Changes when the view should focus its field again. */
  focusKey: number;
  onShowShortcuts: () => void;
}

/**
 * Notes (docs/SPEC.md, "Notes"): a plain text scratchpad saved as Markdown
 * files outside the vault, so it works while the vault is locked. Opens on
 * the last edited note with the cursor at the end; saves as you type.
 */
export function NotesView({ active, focusKey, onShowShortcuts }: Props) {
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
  const editorRef = useRef<HTMLTextAreaElement>(null);

  const doc = useRef<Doc>(NEW_DOC());
  const textRef = useRef("");
  // Typed since the last save was queued.
  const dirty = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const queue = useRef<Promise<void>>(Promise.resolve());
  // After unmounting, saves still run but must not set state.
  const mounted = useRef(true);

  /** Queues a save of what is typed, if anything changed. */
  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    if (!dirty.current) return queue.current;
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
  }

  useEffect(() => {
    mounted.current = true;
    openNotes().then(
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
      void flush();
    };
  }, [flush]);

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

  function newNote() {
    void flush();
    show(null);
    setListing(false);
    editorRef.current?.focus();
  }

  /** Ctrl+L: saves the note first, so the list shows it as it is. */
  async function showList() {
    await flush();
    if (mounted.current) setListing(true);
  }

  async function openNote(name: string) {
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
    if (ctrlOnly && event.key.toLowerCase() === "n") {
      event.preventDefault();
      newNote();
    } else if (ctrlOnly && event.key.toLowerCase() === "l") {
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
  const stateLabel = saveState === "saved" ? (doc.current.name ? "Saved" : "") : saveState === "saving" ? "Saving…" : "Editing";
  const status = error || message || problem;

  if (listing) {
    return (
      <section className="palette notes-view">
        <NoteList
          active={active}
          focusKey={focusKey}
          current={doc.current.name}
          onOpen={(name) => void openNote(name)}
          onBack={() => setListing(false)}
          onNew={newNote}
          onDeleted={onDeleted}
          onShowShortcuts={onShowShortcuts}
        />
      </section>
    );
  }

  return (
    <section className="palette notes-view">
      <div className="note-bar">
        <NoteIcon />
        <span className="note-title">{title}</span>
        <span
          className="badge badge-warn"
          title={`Notes are plain files in ${folder}. Keep passwords and tokens in the vault.`}
        >
          {synced ? "Not encrypted · in OneDrive" : "Not encrypted"}
        </span>
        <span className="note-state" role="status">
          {stateLabel}
        </span>
      </div>
      <textarea
        ref={editorRef}
        className="note-editor"
        value={text}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={onKeyDown}
        readOnly={readOnly || !loaded}
        spellCheck={false}
        aria-label="Note"
        placeholder={loaded ? "Type a note. It saves as you type." : ""}
      />
      {status && <p className={error || problem ? "status status-error" : "status"}>{status}</p>}
      <footer className="legend">
        <Hint keys={["Ctrl", "N"]} label="New note" />
        <Hint keys={["Ctrl", "L"]} label="All notes" />
        <ShortcutsHint onClick={onShowShortcuts} />
      </footer>
    </section>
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
