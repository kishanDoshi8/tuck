import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { deleteNote, errorText, listNotes, type NoteSummary } from "../shared/api";
import { fromNow } from "../shared/format";
import { Hint, ShortcutsHint } from "../shared/Kbd";
import { OpenWindowIcon, SearchIcon } from "../shared/icons";

/** Keys that only start a combination; they do not cancel a deletion. */
const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta"]);

/** Ctrl+P in the popup, where it opened the note in a window before 0.9.0. */
export const PIN_HINT = "Ctrl+D opens this note in a window, where you can pin it.";

interface Props {
  /** On screen and in charge of the keyboard (see Popup). */
  active: boolean;
  /** Changes when the list should focus its box again. */
  focusKey: number;
  /** The note open in the editor, marked in the list. */
  current: string | null;
  onOpen: (name: string) => void;
  /** Ctrl+D, or Enter on a note open in a window: go to its own window. */
  onOpenWindow: (name: string) => Promise<void>;
  /** Back to the note in the editor (Esc, Ctrl+L). */
  onBack: () => void;
  onNew: () => void;
  /** A note was moved to the deleted folder. */
  onDeleted: (name: string) => void;
  onShowShortcuts: () => void;
}

/**
 * All notes (Ctrl+L in Notes; docs/SPEC.md, "Notes", List), most recently
 * edited first. The box filters by title and text, title matches first.
 * Delete asks first, then moves the file to the `deleted` folder.
 */
export function NoteList({ active, focusKey, current, onOpen, onOpenWindow, onBack, onNew, onDeleted, onShowShortcuts }: Props) {
  const [filter, setFilter] = useState("");
  const [notes, setNotes] = useState<NoteSummary[] | null>(null);
  const [selected, setSelected] = useState(0);
  const [hovered, setHovered] = useState<number | null>(null);
  // The note waiting for Enter to confirm its deletion.
  const [confirming, setConfirming] = useState<NoteSummary | null>(null);
  const [error, setError] = useState("");
  // Ctrl+P does not pin from here; says what does.
  const [pinHint, setPinHint] = useState(false);
  const [reload, setReload] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);

  useEffect(() => {
    if (active) inputRef.current?.focus();
  }, [active, focusKey]);

  useEffect(() => {
    let current = true;
    listNotes(filter).then(
      (found) => {
        if (!current) return;
        setNotes(found);
        setSelected((index) => Math.min(index, Math.max(found.length - 1, 0)));
      },
      (e) => {
        if (current) setError(errorText(e));
      },
    );
    return () => {
      current = false;
    };
  }, [filter, reload]);

  // A note window opened or closed: update the marks.
  useEffect(() => {
    const unlisten = listen("note-windows-changed", () => setReload((n) => n + 1));
    return () => void unlisten.then((stop) => stop());
  }, []);

  useEffect(() => {
    // Group labels sit between the rows, so the row is found by its index.
    listRef.current?.querySelector(`[data-index="${selected}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const chosen = notes?.[selected];
  // Read once per render: the groups only need to be right to the day.
  const now = Date.now();

  /** A note open in a window is edited there: Enter goes to it. */
  function open(note: NoteSummary) {
    if (note.inWindow) openWindow(note);
    else onOpen(note.name);
  }

  function openWindow(note: NoteSummary) {
    setError("");
    onOpenWindow(note.name).catch((e) => setError(errorText(e)));
  }

  async function remove(note: NoteSummary) {
    setConfirming(null);
    try {
      await deleteNote(note.name);
      onDeleted(note.name);
      setReload((n) => n + 1);
    } catch (e) {
      setError(errorText(e));
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    const ctrlOnly = event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    const plain = !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    const count = notes?.length ?? 0;
    if (confirming) {
      // Only Enter deletes; Esc or any other key keeps the note.
      if (event.key === "Enter") {
        event.preventDefault();
        void remove(confirming);
        return;
      }
      if (MODIFIERS.has(event.key)) return;
      setConfirming(null);
      if (event.key === "Escape") {
        event.preventDefault();
        return;
      }
    }
    if (!MODIFIERS.has(event.key)) setPinHint(false);
    if (event.key === "Escape") {
      // Back to the note, not closing the popup (see Popup).
      event.preventDefault();
      onBack();
    } else if (ctrlOnly && event.key.toLowerCase() === "l") {
      event.preventDefault();
      onBack();
    } else if (ctrlOnly && event.key.toLowerCase() === "n") {
      event.preventDefault();
      onNew();
    } else if (event.key === "ArrowDown" && count > 0) {
      event.preventDefault();
      setSelected((i) => Math.min(i + 1, count - 1));
    } else if (event.key === "ArrowUp" && count > 0) {
      event.preventDefault();
      setSelected((i) => Math.max(i - 1, 0));
    } else if (event.key === "Enter" && chosen) {
      event.preventDefault();
      open(chosen);
    } else if (ctrlOnly && event.key.toLowerCase() === "d" && chosen) {
      event.preventDefault();
      openWindow(chosen);
    } else if (ctrlOnly && event.key.toLowerCase() === "p") {
      event.preventDefault();
      setError("");
      setPinHint(true);
    } else if (
      event.key === "Delete" &&
      plain &&
      chosen &&
      // With text after the caret, Delete edits the filter as usual.
      event.currentTarget.selectionStart === filter.length
    ) {
      event.preventDefault();
      if (chosen.inWindow) {
        // The window would save it back.
        setError(`“${chosen.title || "Untitled note"}” is open in a window. Close it first, then delete the note.`);
        return;
      }
      setError("");
      setConfirming(chosen);
    }
  }

  const empty =
    notes === null ? "" : filter.trim() ? "No notes match." : "No notes yet. Ctrl+N starts one.";

  return (
    <>
      <div className="search-bar">
        <SearchIcon />
        <input
          ref={inputRef}
          placeholder="Filter notes by title or text"
          value={filter}
          onChange={(e) => {
            setFilter(e.target.value);
            setSelected(0);
            setConfirming(null);
          }}
          onKeyDown={onKeyDown}
          spellCheck={false}
          aria-label="Filter notes"
        />
      </div>
      <ul className="results note-list" ref={listRef}>
        {notes?.map((note, index) => {
          // Most recently edited first, so each group is one run; a filtered
          // list is ordered by match instead and has no groups.
          const group = filter.trim() ? null : dayGroup(note.modifiedMs, now);
          const label = group !== null && (index === 0 || dayGroup(notes[index - 1].modifiedMs, now) !== group) ? group : null;
          const classes = [
            index === selected ? "selected" : "",
            note.name === confirming?.name ? "deleting" : "",
            index !== selected && index === hovered ? "hovered" : "",
          ].join(" ");
          return [
            label && (
              <li key={`group-${label}`} className="note-group" aria-hidden="true">
                {label}
              </li>
            ),
            <li
              key={note.name}
              data-index={index}
              className={classes.trim() || undefined}
              onMouseEnter={() => setHovered(index)}
              onMouseLeave={() => setHovered(null)}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => open(note)}
            >
              <div className="row-main">
                <span className={note.title ? "note-row-title" : "note-row-title untitled"}>
                  {note.title || "Untitled note"}
                </span>
                <span className="preview">{note.snippet || note.name}</span>
              </div>
              <div className="row-meta">
                {note.inWindow && (
                  <span className="note-row-window" title="Open in its own window">
                    <OpenWindowIcon />
                    in window
                  </span>
                )}
                {note.name === current && !note.inWindow && <span className="badge">open</span>}
                <span className="note-row-time">{fromNow(note.modifiedMs)}</span>
              </div>
            </li>,
          ];
        })}
        {notes?.length === 0 && <li className="empty">{empty}</li>}
      </ul>
      {(confirming || error) && (
        <p className={error ? "status status-error" : "status status-danger"} role="status">
          {error ||
            `Delete “${confirming?.title || "Untitled note"}”? It moves to the deleted folder in your notes folder.`}
        </p>
      )}
      {pinHint && !confirming && !error && (
        <p className="status" role="status">
          {PIN_HINT}
        </p>
      )}
      <footer className="legend">
        {confirming ? (
          <>
            <Hint keys={["↵"]} label="Delete" />
            <Hint keys={["Esc"]} label="Keep" />
          </>
        ) : (
          <>
            {chosen && <Hint keys={["↵"]} label={chosen.inWindow ? "Go to its window" : "Open"} />}
            {chosen && !chosen.inWindow && <Hint keys={["Del"]} label="Delete" />}
            <Hint keys={["Esc"]} label="Back to the note" />
          </>
        )}
        <ShortcutsHint onClick={onShowShortcuts} />
      </footer>
    </>
  );
}

/**
 * The group a note edited at `ms` is listed under, by the local calendar:
 * Today, Yesterday, Previous 7 days, then Earlier.
 */
function dayGroup(ms: number, now: number): string {
  const midnight = new Date(now);
  midnight.setHours(0, 0, 0, 0);
  const today = midnight.getTime();
  if (ms >= today) return "Today";
  // Calendar days, not 24-hour steps, so a change to or from daylight
  // saving time does not move a note into the wrong group.
  const yesterday = new Date(midnight);
  yesterday.setDate(yesterday.getDate() - 1);
  if (ms >= yesterday.getTime()) return "Yesterday";
  const week = new Date(midnight);
  week.setDate(week.getDate() - 7);
  if (ms >= week.getTime()) return "Previous 7 days";
  return "Earlier";
}
