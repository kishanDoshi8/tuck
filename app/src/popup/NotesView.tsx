import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  checkPaste,
  copyText,
  checkSave,
  openLink,
  openNoteImage,
  saveNoteImage,
  clearTime,
  copy,
  errorCode,
  errorText,
  forgetNoteWindow,
  openNotes,
  openNoteWindow,
  openWindowNote,
  readNote,
  search,
  setNotePinned,
  setNotesFormatting,
  saveItem,
  typeLabel,
  utcOffsetSeconds,
  writeNote,
  type ItemSummary,
  type NoteContent,
  type NoteFormat,
  type NoteStamp,
  type PastedSecret,
} from "../shared/api";
import { Hint, ShortcutsHint } from "../shared/Kbd";
import { FormatIcon, NoteIcon, OpenWindowIcon, PinIcon } from "../shared/icons";
import { NoteEditor, type NoteEditorHandle } from "./NoteEditor";
import { chipText, type ChipTrigger } from "./keyChips";
import { NoteList, PIN_HINT } from "./NoteList";
import { slashMatches, type SlashCommand, type SlashTrigger } from "./slash";
import { editedLabel, wordCount, wordsLabel } from "./noteStats";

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

/** How many keys the key list shows. */
const MAX_PICKS = 8;

interface Props {
  /**
   * Where the note is edited: the popup's Notes view, or a note window
   * (docs/SPEC.md "Notes", Note windows). A note window edits its one note:
   * no list, no new note; Ctrl+P pins it on top, Ctrl+W closes it.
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
  /** The notes formatting setting, as the app last reported it. */
  formatting: boolean;
}

/**
 * Notes (docs/SPEC.md, "Notes"): a plain text scratchpad saved as Markdown
 * files outside the vault, so it works while the vault is locked. Opens on
 * the last edited note with the cursor at the end; saves as you type.
 */
export function NotesView(props: Props) {
  const { place = "popup", active, unlocked, onNeedUnlock, focusKey, onShowShortcuts } = props;
  const inWindow = place === "window";
  const [loaded, setLoaded] = useState(false);
  const [synced, setSynced] = useState(false);
  const [folder, setFolder] = useState("");
  const [text, setText] = useState("");
  // Bumped when a note is shown, so the editor takes its text afresh.
  const [docKey, setDocKey] = useState(0);
  const [readOnly, setReadOnly] = useState(false);
  const [problem, setProblem] = useState("");
  const [saveState, setSaveState] = useState<SaveState>("saved");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  // Markdown formatting: the setting, which the header button changes here
  // at once (and Settings or another window changes through the app).
  const [formatting, setFormatting] = useState(props.formatting);
  useEffect(() => setFormatting(props.formatting), [props.formatting]);
  // A note window: it stays on top of other apps.
  const [pinned, setPinned] = useState(false);
  // Ctrl+L: the list of all notes shows in place of the editor.
  const [listing, setListing] = useState(false);
  // The secrets nudge: the pasted secret, and the key field when moving it.
  const [nudge, setNudge] = useState<Nudge | null>(null);
  const [moving, setMoving] = useState(false);
  const [moveKey, setMoveKey] = useState("");
  const [moveError, setMoveError] = useState("");
  // Waiting for the vault to unlock to finish a move.
  const [moveAfterUnlock, setMoveAfterUnlock] = useState<boolean | null>(null);
  // The key list: the key typed after `@` or `[[`, the keys matching it, the
  // selected one, and where Esc closed it (it stays closed for that trigger).
  const [trigger, setTrigger] = useState<ChipTrigger | null>(null);
  const [picks, setPicks] = useState<ItemSummary[]>([]);
  const [pick, setPick] = useState(0);
  const [dismissedAt, setDismissedAt] = useState<number | null>(null);
  // The search said the vault is locked (it can lock while the popup shows).
  const [pickLocked, setPickLocked] = useState(false);
  // The slash menu: the `/word` typed at the start of a line, the selected
  // command, and where Esc closed it (it stays closed for that slash).
  const [slash, setSlash] = useState<SlashTrigger | null>(null);
  const [slashPick, setSlashPick] = useState(0);
  const [slashDismissedAt, setSlashDismissedAt] = useState<number | null>(null);
  // A chip clicked while the vault was locked: copied once it is unlocked.
  const [copyAfterUnlock, setCopyAfterUnlock] = useState<string | null>(null);
  const editorRef = useRef<NoteEditorHandle>(null);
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
    setDocKey((key) => key + 1);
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

  function onPaste(pasted: string, at: number) {
    if (!pasted.trim() || readOnly) return;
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
        editorRef.current?.replace(where, where + nudge.value.length, chipText(outcome.key));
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
    (inWindow ? openWindowNote() : openNotes()).then(
      (start) => {
        if (!mounted.current) return;
        setFolder(start.folder);
        setSynced(start.synced);
        setPinned(start.pinned);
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
      await forgetNoteWindow().catch(() => {});
    });
    // Maximizing a pinned window unpins it.
    const unpinned = getCurrentWindow().listen("note-unpinned", () => setPinned(false));
    const onBlur = () => void flush();
    window.addEventListener("blur", onBlur);
    return () => {
      void closing.then((stop) => stop());
      void unpinned.then((stop) => stop());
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
      editor.cursorToEnd();
    }
  }, [active, focusKey, loaded, listing, docKey]);

  function onChange(next: string) {
    textRef.current = next;
    setText(next);
    dirty.current = true;
    setSaveState("editing");
    setError("");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void flush(), SAVE_AFTER_MS);
  }

  const picking = trigger !== null && dismissedAt !== trigger.from && !nudge && !readOnly && active;

  function onTrigger(next: ChipTrigger | null) {
    setTrigger(next);
    if (!next) setDismissedAt(null);
  }

  // The commands for the typed word; with none, the menu hides, so a path
  // typed at the start of a line is just text.
  const slashCommands = slash ? slashMatches(slash.query) : [];
  const slashing =
    slash !== null && slashDismissedAt !== slash.from && slashCommands.length > 0 && !picking && !nudge && !readOnly && active;

  function onSlash(next: SlashTrigger | null) {
    setSlash(next);
    if (!next) setSlashDismissedAt(null);
  }

  // Typing after the `/` starts again at the best match.
  useEffect(() => setSlashPick(0), [slash?.query]);

  function chooseSlash(command: SlashCommand) {
    const editor = editorRef.current;
    if (!slash || !editor) return;
    editor.startBlock(command.id, slash.from, slash.to);
    editor.focus();
  }

  /** The slash menu's keys; true when the key was used. */
  function onSlashKey(event: globalThis.KeyboardEvent): boolean {
    if (!slashing || event.ctrlKey || event.altKey || event.metaKey) return false;
    const count = slashCommands.length;
    if (event.key === "Escape") {
      // Closes the menu only; the `/` stays as typed.
      setSlashDismissedAt(slash.from);
    } else if (event.key === "ArrowDown") {
      setSlashPick((i) => (i + 1) % count);
    } else if (event.key === "ArrowUp") {
      setSlashPick((i) => (i - 1 + count) % count);
    } else if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey) {
      chooseSlash(slashCommands[Math.min(slashPick, count - 1)]);
    } else {
      return false;
    }
    event.preventDefault();
    return true;
  }

  /** Ctrl+click on a link: the app opens web links in the default browser. */
  /** A pasted image: saved in the attachments folder, then its line written
   * where it was pasted (docs/SPEC.md, "Notes", Images). */
  function onPasteImage(image: Blob, at: number) {
    if (readOnly) return;
    setError("");
    const target = doc.current;
    image
      .arrayBuffer()
      .then((bytes) => saveNoteImage(new Uint8Array(bytes)))
      .then(
        (name) => {
          if (!mounted.current || doc.current !== target) return;
          editorRef.current?.insertLine(at, `![](attachments/${name})`);
          // Said every time: images are plain files, unlike vault values.
          setMessage("Image saved in the notes folder (not encrypted, like notes).");
        },
        (e: unknown) => {
          if (mounted.current) setError(errorText(e));
        },
      );
  }

  function onOpenImage(name: string) {
    setError("");
    openNoteImage(name).catch((e: unknown) => {
      if (mounted.current) setError(errorText(e));
    });
  }

  function onOpenLink(url: string) {
    setError("");
    openLink(url).then(
      () => {
        if (mounted.current) setMessage(`Opened ${url.length > 60 ? `${url.slice(0, 57)}…` : url} in the browser.`);
      },
      (e: unknown) => {
        if (mounted.current) setError(errorText(e));
      },
    );
  }

  // The keys for what is typed after the trigger, best first (the search
  // box's ranking). A slower answer for older text is dropped.
  const query = picking && unlocked ? trigger.query : null;
  const listLocked = !unlocked || pickLocked;
  useEffect(() => {
    setPickLocked(false);
    if (query === null) {
      setPicks([]);
      return;
    }
    let current = true;
    search(query).then(
      (results) => {
        if (!current) return;
        setPicks(results.items.slice(0, MAX_PICKS));
        setPick(0);
      },
      (e) => {
        if (!current) return;
        setPicks([]);
        setPickLocked(errorCode(e) === "locked");
      },
    );
    return () => {
      current = false;
    };
  }, [query]);

  /** Puts the picked key in place of what was typed, as a chip. */
  function choose(key: string) {
    const editor = editorRef.current;
    if (!trigger || !editor) return;
    // A space after the chip, so typing carries on as words, unless one is
    // there already.
    const next = editor.charAt(trigger.to);
    const space = next === "" || !/\s/.test(next) ? " " : "";
    editor.insert(trigger.from, trigger.to, chipText(key) + space);
    editor.focus();
  }

  /** A click on a chip: copies the value, as Enter does in Search. */
  async function openChip(key: string) {
    setError("");
    try {
      const seconds = await copy(key, false);
      if (mounted.current) setMessage(`Copied the value of ${key} · clears in ${clearTime(seconds)}.`);
    } catch (e) {
      if (!mounted.current) return;
      const code = errorCode(e);
      if (code === "locked") {
        setCopyAfterUnlock(key);
        onNeedUnlock();
      } else if (code === "notFound") {
        setError(`${key} is not in the vault.`);
      } else {
        setError(errorText(e));
      }
    }
  }

  // Back from the unlock form: copy the chip that needed it.
  useEffect(() => {
    if (active && unlocked && copyAfterUnlock !== null) {
      const key = copyAfterUnlock;
      setCopyAfterUnlock(null);
      void openChip(key);
    }
    // openChip reads the latest state; running on these changes is enough.
  }, [active, unlocked, copyAfterUnlock]);

  /** The key list's keys; true when the key was used. */
  function onPickerKey(event: globalThis.KeyboardEvent): boolean {
    if (!picking || event.ctrlKey || event.altKey || event.metaKey) return false;
    if (event.key === "Escape") {
      // Closes the list only; a second Esc closes the popup.
      setDismissedAt(trigger.from);
    } else if (listLocked) {
      if (event.key !== "Enter") return false;
      onNeedUnlock();
    } else if (picks.length === 0) {
      return false;
    } else if (event.key === "ArrowDown") {
      setPick((i) => (i + 1) % picks.length);
    } else if (event.key === "ArrowUp") {
      setPick((i) => (i - 1 + picks.length) % picks.length);
    } else if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey) {
      choose(picks[Math.min(pick, picks.length - 1)].key);
    } else {
      return false;
    }
    event.preventDefault();
    return true;
  }

  /**
   * Ctrl+D in the popup: saves the note, then opens it in its own window.
   * The popup hides and starts on another note next time, so the file is
   * edited in one place only.
   */
  async function openWindow(name: string | null = doc.current.name) {
    // A pasted secret waits for an answer first (or is still being checked);
    // opening the window must not save it, nor drop it with the text.
    if (held.current) return;
    const current = name === doc.current.name;
    if (current) {
      await flush();
      // Not saved (the error shows): the window would open without the text.
      if (dirty.current) return;
    }
    try {
      await openNoteWindow(current ? doc.current.name : name);
      if (current && mounted.current) {
        show(null);
        cursorPlaced.current = false;
      }
    } catch (e) {
      if (mounted.current) setError(errorText(e));
      throw e;
    }
  }

  /** Ctrl+P in a note window: on top of other apps, or an ordinary window. */
  async function togglePinned() {
    try {
      await setNotePinned(!pinned);
      if (mounted.current) setPinned(!pinned);
    } catch (e) {
      if (mounted.current) setError(errorText(e));
    }
  }

  /** Ctrl+W in a note window: saves the note and closes the window. */
  async function closeWindow() {
    await flush(true);
    // Not saved: the error shows and the text stays. The X closes anyway.
    if (dirty.current) return;
    await forgetNoteWindow().catch(() => {});
    await getCurrentWindow().destroy();
  }

  // A note window's own shortcuts work wherever the focus is: the note, the
  // key field of the secrets nudge, or the unlock form.
  useEffect(() => {
    if (!inWindow) return;
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;
      const key = event.key.toLowerCase();
      if (key !== "p" && key !== "w") return;
      event.preventDefault();
      // Held down, the key repeats: pin once, not on and off.
      if (event.repeat) return;
      if (key === "p") void togglePinned();
      else void closeWindow();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function toggleFormatting() {
    const next = !formatting;
    setFormatting(next);
    setNotesFormatting(next).catch((e) => {
      if (!mounted.current) return;
      setFormatting(!next);
      setError(errorText(e));
    });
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

  function onKeyDown(event: globalThis.KeyboardEvent) {
    if (onSlashKey(event) || onPickerKey(event)) return;
    const ctrlOnly = event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    if (nudge && ctrlOnly && event.key === "Enter") {
      event.preventDefault();
      startMove();
    } else if (nudge && event.key === "Escape") {
      // Keeps the secret in the note; a second Esc closes the popup.
      event.preventDefault();
      keepInNote();
    } else if (!inWindow && ctrlOnly && event.key.toLowerCase() === "d") {
      event.preventDefault();
      openWindow().catch(() => {});
    } else if (!inWindow && ctrlOnly && event.key.toLowerCase() === "p") {
      event.preventDefault();
      setMessage(PIN_HINT);
    } else if (!inWindow && ctrlOnly && event.key.toLowerCase() === "n") {
      // A note window edits its one note: no new note, no list.
      event.preventDefault();
      newNote();
    } else if (!inWindow && ctrlOnly && event.key.toLowerCase() === "l") {
      event.preventDefault();
      void showList();
    }
  }

  const title = noteTitle(text) || (doc.current.name ? "Untitled note" : "New note");

  // The line under the title: when the file was last written and the word
  // count. "Edited 5 minutes ago" moves on while the view is shown.
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, [active]);
  const words = useMemo(() => wordCount(text), [text]);
  const stamp = doc.current.stamp;
  const details =
    !doc.current.name && !text.trim()
      ? "Saves as you type"
      : `${saveState !== "saved" || !stamp ? "Edited just now" : editedLabel(stamp.modifiedUs / 1000, now)} · ${wordsLabel(words)}`;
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
          onOpenWindow={(name) => openWindow(name)}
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
        <span className="note-heading">
          <span className="note-title">{title}</span>
          <span className="note-details">{details}</span>
        </span>
        <span
          className="badge badge-warn"
          title={`Notes are plain files in ${folder}. Keep passwords and tokens in the vault.`}
        >
          {synced ? "Not encrypted · in OneDrive" : "Not encrypted"}
        </span>
        <button
          type="button"
          className={formatting ? "icon-button on" : "icon-button"}
          onMouseDown={(event) => event.preventDefault()}
          onClick={toggleFormatting}
          title={formatting ? "Formatting is on: show the plain text" : "Formatting is off: format headings and lists"}
          aria-label="Format Markdown"
          aria-pressed={formatting}
        >
          <FormatIcon />
        </button>
        {inWindow ? (
          <button
            type="button"
            className={pinned ? "icon-button pinned" : "icon-button"}
            // Keep keyboard focus in the note.
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => void togglePinned()}
            title={pinned ? "Unpin: stop keeping it on top (Ctrl+P)" : "Pin on top of other apps (Ctrl+P)"}
            aria-label={pinned ? "Unpin" : "Pin on top"}
          >
            <PinIcon />
          </button>
        ) : (
          <button
            type="button"
            className="icon-button"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => void openWindow().catch(() => {})}
            title="Open in window (Ctrl+D)"
            aria-label="Open in window"
          >
            <OpenWindowIcon />
          </button>
        )}
      </div>
      <NoteEditor
        ref={editorRef}
        docKey={docKey}
        text={text}
        onChange={onChange}
        onKeyDown={onKeyDown}
        onPaste={onPaste}
        onPasteImage={onPasteImage}
        onOpenImage={onOpenImage}
        onOpenChip={(key) => void openChip(key)}
        onTrigger={onTrigger}
        onSlash={onSlash}
        onOpenLink={onOpenLink}
        onCopyCode={(code) =>
          copyText(code).then(
            () => {
              if (mounted.current) setMessage("Copied the code block.");
            },
            (e: unknown) => {
              if (mounted.current) setMessage(errorText(e));
              throw e;
            },
          )
        }
        readOnly={readOnly || !loaded}
        formatting={formatting}
        placeholder={loaded ? "Type a note. It saves as you type." : ""}
      />
      {picking && (
        <KeyPicker
          at={editorRef.current?.coordsAt(trigger.from) ?? null}
          unlocked={!listLocked}
          picks={picks}
          selected={pick}
          onChoose={choose}
        />
      )}
      {slashing && (
        <SlashMenu
          at={editorRef.current?.coordsAt(slash.from) ?? null}
          commands={slashCommands}
          selected={Math.min(slashPick, slashCommands.length - 1)}
          onChoose={chooseSlash}
        />
      )}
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
        {slashing ? (
          <>
            <Hint keys={["↵"]} label="Insert" />
            <Hint keys={["Esc"]} label="Close the menu" />
          </>
        ) : picking ? (
          <>
            <Hint keys={["↵"]} label={listLocked ? "Unlock" : "Insert the key"} />
            <Hint keys={["Esc"]} label="Close the list" />
          </>
        ) : nudge && moving ? (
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
          <>
            <Hint keys={["Ctrl", "P"]} label={pinned ? "Unpin" : "Pin on top"} />
            <Hint keys={["Ctrl", "W"]} label="Close" />
          </>
        ) : (
          <>
            <Hint keys={["Ctrl", "N"]} label="New note" />
            <Hint keys={["Ctrl", "L"]} label="All notes" />
            <Hint keys={["Ctrl", "D"]} label="Open in window" />
          </>
        )}
        {onShowShortcuts && <ShortcutsHint onClick={onShowShortcuts} />}
      </footer>
    </section>
  );
}

type Coords = { left: number; top: number; bottom: number } | null;

/**
 * Where a list floating at the cursor goes: under it if the list fits
 * there, else above it if there is more room above (the last lines of a
 * note); it scrolls if it fits neither way. Kept inside the window, which
 * is narrow. Null while there is no cursor position.
 */
function useFloatingPlace(list: RefObject<HTMLUListElement | null>, at: Coords, deps: unknown[]) {
  const [place, setPlace] = useState<{ top: number; maxHeight: number } | null>(null);
  useLayoutEffect(() => {
    const element = list.current;
    if (!element || !at) return;
    const gap = 4;
    const margin = 8;
    const height = element.scrollHeight;
    const below = window.innerHeight - at.bottom - gap - margin;
    const above = at.top - gap - margin;
    if (height <= below || below >= above) {
      setPlace({ top: at.bottom + gap, maxHeight: below });
    } else {
      setPlace({ top: at.top - gap - Math.min(height, above), maxHeight: above });
    }
    // The list's size depends on what the caller passes in deps.
  }, [at?.top, at?.bottom, ...deps]);
  if (!at) return null;
  const left = Math.max(8, Math.min(at.left, window.innerWidth - 320));
  return place
    ? { left, top: place.top, maxHeight: place.maxHeight }
    : { left, top: at.bottom + 4, visibility: "hidden" as const };
}

/**
 * The slash menu (docs/SPEC.md, "Notes", Slash menu), under the `/`. The
 * keyboard stays in the note: ↑/↓ move, Enter or Tab inserts, Esc closes.
 */
function SlashMenu({
  at,
  commands,
  selected,
  onChoose,
}: {
  at: Coords;
  commands: SlashCommand[];
  selected: number;
  onChoose: (command: SlashCommand) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const style = useFloatingPlace(list, at, [commands.length]);
  useEffect(() => {
    list.current?.querySelector(".selected")?.scrollIntoView({ block: "nearest" });
  }, [selected, commands]);
  if (!style) return null;
  return (
    <ul ref={list} className="key-picker slash-menu" role="listbox" aria-label="Insert a block" style={style}>
      {commands.map((command, index) => (
        <li
          key={command.id}
          role="option"
          aria-selected={index === selected}
          className={index === selected ? "selected" : undefined}
          // Keep the cursor in the note.
          onMouseDown={(event) => {
            event.preventDefault();
            onChoose(command);
          }}
        >
          <span className="slash-label">{command.label}</span>
          <span className="slash-hint">{command.hint}</span>
        </li>
      ))}
    </ul>
  );
}

/**
 * The vault keys matching what is typed after `@` or `[[`, under the cursor
 * (docs/SPEC.md, "Notes", Key chips). The keyboard stays in the note: ↑/↓
 * move, Enter or Tab inserts, Esc closes.
 */
function KeyPicker({
  at,
  unlocked,
  picks,
  selected,
  onChoose,
}: {
  at: { left: number; top: number; bottom: number } | null;
  unlocked: boolean;
  picks: ItemSummary[];
  selected: number;
  onChoose: (key: string) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const style = useFloatingPlace(list, at, [picks.length, unlocked]);
  useEffect(() => {
    list.current?.querySelector(".selected")?.scrollIntoView({ block: "nearest" });
  }, [selected, picks]);
  if (!style) return null;
  return (
    <ul ref={list} className="key-picker" role="listbox" aria-label="Vault keys" style={style}>
      {!unlocked ? (
        <li className="key-picker-note">The vault is locked. Press Enter to unlock it.</li>
      ) : picks.length === 0 ? (
        <li className="key-picker-note">No matching keys.</li>
      ) : (
        picks.map((item, index) => (
          <li
            key={item.key}
            role="option"
            aria-selected={index === selected}
            className={index === selected ? "selected" : undefined}
            // Keep the cursor in the note.
            onMouseDown={(event) => {
              event.preventDefault();
              onChoose(item.key);
            }}
          >
            <span className="key">{item.key}</span>
            {item.secret && <span className="badge">secret</span>}
          </li>
        ))
      )}
    </ul>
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
