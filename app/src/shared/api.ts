// Typed wrappers around the Rust commands in src-tauri/src/commands/.
// The frontend receives keys, metadata and one-line previews of non-secret
// values. A secret value arrives only through reveal(), and the save box
// works with the selected or clipboard text the user is about to save. Notes
// are plain files outside the vault, so their text comes here (ADR 0005).
import { invoke } from "@tauri-apps/api/core";

type VaultState = "noVault" | "locked" | "unlocked";
export type Mode = "find" | "save" | "notes";

export interface Status {
  state: VaultState;
  vaultPath: string;
  hotkey: string;
  saveHotkey: string;
  notesHotkey: string;
  hotkeyError: string | null;
  /** Problems found at startup, e.g. an unreadable config.json. */
  warnings: string[];
  mode: Mode;
  showKeyTips: boolean;
  /** Markdown in notes is formatted as it is typed. */
  notesFormatting: boolean;
  /** Enter pastes and Shift+Enter copies in Search. */
  enterPastes: boolean;
  quickUnlock: boolean;
}

export interface ItemSummary {
  key: string;
  /** Per key segment, the character positions the query matched. */
  highlights: number[][];
  kind: string;
  secret: boolean;
  expired: boolean;
  /** First line of the value; null for secrets, which are shown masked. */
  preview: string | null;
  /** The query this item was picked for before, when that put it on top. */
  pickedFor?: string | null;
  /** Close matches only: per segment, the positions a looser rule matched
   * (underlined, docs/decisions/0010). */
  loose?: number[][];
  /** Close matches only: the word that matched nothing. */
  unmatched?: string | null;
}

interface SearchResults {
  items: ItemSummary[];
  /** Close matches, when the main results are few; shown below them. */
  close: ItemSummary[];
  /** Filters the query turned on: type names, then "secret" and "expiring". */
  filters: string[];
}

export const getStatus = () => invoke<Status>("status");
export const createVault = (password: string) => invoke<void>("create_vault", { password });
export const unlock = (password: string) => invoke<void>("unlock", { password });
/** Returns the old backups that could not be deleted (normally none). */
export const changePassword = (currentPassword: string, newPassword: string) =>
  invoke<string[]>("change_password", { currentPassword, newPassword });
export const lock = () => invoke<void>("lock");
export const search = (query: string) => invoke<SearchResults>("search", { query });
/** Enter (close = true) or Ctrl+Enter (close = false). `query`, from the
 * search results only, records a pick so the item ranks higher next time. */
/** Resolves to the seconds the value stays on the clipboard. */
export const copy = (key: string, close: boolean, query?: string) =>
  invoke<number>("copy", { key, close, query: query ?? null });

/** "30 s", "2 min": the clipboard clear time, for "clears in …". */
export const clearTime = (seconds: number) =>
  seconds < 60 ? `${seconds} s` : `${seconds / 60} min`;
export const unlockWithHello = () => invoke<boolean>("unlock_with_hello");
/** Shift+Enter: copies, then pastes into the previous window. `query` records
 * a pick, as for `copy`. */
export const pasteValue = (key: string, query?: string) =>
  invoke<void>("paste_value", { key, query: query ?? null });
/** Ctrl+R: the only call that returns a value. Show briefly, then drop it. */
export const reveal = (key: string) => invoke<string>("reveal", { key });
export const hide = () => invoke<void>("hide");

/** Mirrors `ErrorCode` in app/src-tauri/src/error.rs. */
type ErrorCode =
  | "locked"
  | "wrongPassword"
  | "notFound"
  | "alreadyExists"
  | "invalidInput"
  | "changedOnDisk"
  | "unavailable"
  | "internal";

/** What a failed command rejects with. */
interface CommandError {
  code: ErrorCode;
  message: string;
}

function isCommandError(error: unknown): error is CommandError {
  return typeof error === "object" && error !== null && "code" in error && "message" in error;
}

/** The error's code, or null for errors that did not come from a command. */
export function errorCode(error: unknown): ErrorCode | null {
  return isCommandError(error) ? error.code : null;
}

/** A message to show for any error. */
export function errorText(error: unknown): string {
  if (isCommandError(error)) return error.message;
  return typeof error === "string" ? error : String(error);
}

interface ExistingItem {
  key: string;
  /** null for secrets, which are shown masked. */
  preview: string | null;
}

/** Live feedback for the save box. */
export interface SaveCheck {
  key: string | null;
  error: string | null;
  kind: string;
  secret: boolean;
  expiry: string | null;
  expiryDate: [number, number, number] | null;
  /** Aliases from `#` modifiers. */
  aliases: string[];
  existing: ExistingItem | null;
  /** Keys to complete or correct to (docs/decisions/0009). */
  suggestions: KeySuggestion[];
}

/** A key the save box suggests, and why. */
export interface KeySuggestion {
  /** The key text to put in the box; modifiers typed after it stay. */
  key: string;
  /** "3 items", "instead of production · 12 items", "acme.prod has it". */
  note: string;
  kind: "parent" | "close" | "field";
}

interface SaveOutcome {
  key: string;
  clipboardNote: string | null;
}

/** Where the save box's first value came from. */
export type ValueSource = "selection" | "clipboard";

/**
 * The save box's first value: the text selected when the save hotkey was
 * pressed, else the clipboard text. Null when neither has text.
 */
export const startValue = () =>
  invoke<{ text: string; source: ValueSource } | null>("start_value");
/** Tells the backend which popup view shows, for the hotkeys (see set_view). */
export const setView = (view: Mode) => invoke<void>("set_view", { view });
export const checkSave = (input: string, value: string) =>
  invoke<SaveCheck>("check_save", { input, value });
export const saveItem = (args: {
  input: string;
  value: string;
  overwrite: boolean;
  fromClipboard: boolean;
  utcOffsetSeconds: number;
}) => invoke<SaveOutcome>("save_item", args);

/**
 * Seconds east of UTC for the end of an expiry date (or now). The browser
 * knows the local time zone rules, including daylight saving on that date.
 */
export function utcOffsetSeconds(date: [number, number, number] | null): number {
  const at = date ? new Date(date[0], date[1] - 1, date[2], 23, 59, 59) : new Date();
  return -at.getTimezoneOffset() * 60;
}

// Management window (src-tauri/src/commands/manage.rs and settings.rs).

/** Ctrl+O in the popup, or the tray: opens the window with `select` selected. */
export const openManager = (select: string | null) => invoke<void>("open_manager", { select });

/** One item in the tree: like a search row, but never a value or preview. */
export interface TreeItem {
  key: string;
  highlights: number[][];
  kind: string;
  secret: boolean;
  expired: boolean;
}

interface TreeItems {
  /** Best match first. */
  items: TreeItem[];
  filters: string[];
}

/** Times are milliseconds since 1970. */
export interface ItemDetails {
  key: string;
  kind: string;
  secret: boolean;
  expiresAt: number | null;
  expired: boolean;
  /** When automatic deletion of expired items deletes it, if that is on. */
  deletesAt: number | null;
  aliases: string[];
  comment: string | null;
  createdAt: number;
  updatedAt: number;
  lastUsedAt: number | null;
  /** First line of a non-secret value; the full value only via reveal(). */
  preview: string | null;
}

export type ExpiryChange =
  | { change: "keep" }
  | { change: "clear" }
  /** The save box grammar without `@`: 2h, 7d, 2027-03-31. */
  | { change: "set"; text: string };

interface ItemUpdate {
  key: string;
  /** A type picked by hand; null keeps it, or detects it again for a new value. */
  kind: string | null;
  secret: boolean;
  expiry: ExpiryChange;
  aliases: string[];
  comment: string;
  /** Only when the user edited the value. */
  value: string | null;
  utcOffsetSeconds: number;
}

export const listItems = (query: string) => invoke<TreeItems>("list_items", { query });
export const getItem = (key: string) => invoke<ItemDetails>("get_item", { key });

/** One row of a branch's overview. Times are milliseconds since 1970. */
export interface BranchItem {
  key: string;
  kind: string;
  secret: boolean;
  expiresAt: number | null;
  expired: boolean;
  lastUsedAt: number | null;
  /** First line of a non-secret value; null for secrets. */
  preview: string | null;
}

/** Every item at or below `path`, sorted by key, whatever the filter box shows. */
export const branchItems = (path: string) => invoke<BranchItem[]>("branch_items", { path });
/** Returns the key the item is saved under (it may have been renamed). */
export const updateItem = (key: string, update: ItemUpdate) =>
  invoke<string>("update_item", { key, update });
/** Returns how many items were renamed. */
export const renameBranch = (from: string, to: string) =>
  invoke<number>("rename_branch", { from, to });
export const deleteItem = (key: string) => invoke<void>("delete_item", { key });
export interface UndoableDelete {
  /** The keys deleted, in order; never empty. */
  keys: string[];
  /** Deleted automatically because they had expired (Settings, Security). */
  expired: boolean;
}
/** What the last delete removed, while it can still be undone. */
export const undoableDelete = () => invoke<UndoableDelete | null>("undoable_delete");
/** Brings back what the last delete removed; returns the first key. */
export const undoDelete = () => invoke<string>("undo_delete");

export type UnlockPreset = "convenient" | "balanced" | "strict";
/** "system" is light or dark as Windows is set. */
export type Theme = "system" | "light" | "dark";

export interface Settings {
  hotkey: string;
  saveHotkey: string;
  notesHotkey: string;
  hotkeyError: string | null;
  warnings: string[];
  unlockPreset: UnlockPreset;
  showKeyTips: boolean;
  readSelection: boolean;
  notesFormatting: boolean;
  enterPastes: boolean;
  theme: Theme;
  startWithWindows: boolean;
  /** Used from the next start. */
  vaultPath: string;
  /** In use at once. */
  notesPath: string;
  /** The vault open now. */
  runningVaultPath: string;
  helloAvailable: boolean;
  /** From the vault; null while it is locked. */
  clipboardClearSeconds: number | null;
  clipboardClearChoices: number[];
  /** Days after expiry when expired items are deleted; null when off or locked. */
  deleteExpiredDays: number | null;
  deleteExpiredChoices: number[];
}

export const getSettings = () => invoke<Settings>("get_settings");
export const setHotkey = (mode: Mode, hotkey: string) =>
  invoke<void>("set_hotkey", { mode, hotkey });
/** Turns the global hotkeys off while one is being recorded. */
export const suspendHotkeys = (suspended: boolean) =>
  invoke<void>("suspend_hotkeys", { suspended });
export const setUnlockPreset = (preset: UnlockPreset) =>
  invoke<void>("set_unlock_preset", { preset });
export const setShowKeyTips = (show: boolean) => invoke<void>("set_show_key_tips", { show });
export const setReadSelection = (on: boolean) => invoke<void>("set_read_selection", { on });
export const setEnterPastes = (on: boolean) => invoke<void>("set_enter_pastes", { on });
/** Changes every window at once; styles follow through prefers-color-scheme. */
export const setTheme = (theme: Theme) => invoke<void>("set_theme", { theme });
export const forgetSearchHistory = () => invoke<void>("forget_search_history");
export const setClipboardClear = (seconds: number) => invoke<void>("set_clipboard_clear", { seconds });

/** One row of the abbreviation table (docs/decisions/0011). */
export interface AbbreviationRow {
  /** What you type, such as `pw`. */
  shorts: string[];
  /** The words it stands for in keys, such as `password`. */
  expansions: string[];
  /** Key words from this row make new items secret. */
  secret: boolean;
}

export interface BuiltInAbbreviation extends AbbreviationRow {
  id: string;
  on: boolean;
  /** Added in a version newer than the table's last save. */
  new: boolean;
}

export interface AbbreviationTable {
  builtIn: BuiltInAbbreviation[];
  rows: AbbreviationRow[];
  /** The stored table could not be read; the built-in one is in use. */
  unreadable: boolean;
}

/** Why one of your rows cannot be saved; `row` indexes the rows sent. */
export interface RowProblem {
  row: number;
  message: string;
}

export const abbreviationTable = () => invoke<AbbreviationTable>("abbreviation_table");
/** Saves the table, or returns what is wrong with it (nothing saved then). */
export const saveAbbreviations = (off: string[], rows: AbbreviationRow[]) =>
  invoke<RowProblem[]>("save_abbreviations", { table: { off, rows } });
export const setNotesFormatting = (on: boolean) => invoke<void>("set_notes_formatting", { on });
/** How many items automatic deletion with `days` would delete now. */
export const expiredCount = (days: number) => invoke<number>("expired_count", { days });
/** Turns automatic deletion on (deleting what is due at once) or off; returns how many were deleted. */
export const setDeleteExpired = (days: number | null) => invoke<number>("set_delete_expired", { days });
export const setVaultPath = (path: string) => invoke<void>("set_vault_path", { path });
export const setNotesPath = (path: string) => invoke<void>("set_notes_path", { path });
/** The Windows file dialog for a vault file; `null` when canceled. Changes nothing. */
export const pickVaultFile = () => invoke<string | null>("pick_vault_file");
/** The Windows folder dialog; `null` when canceled. Changes nothing. */
export const pickFolder = (purpose: "notes" | "moveVault") =>
  invoke<string | null>("pick_folder", { purpose });
export interface MovedVault {
  path: string;
  /** Old files that could not be deleted, for the user to delete. */
  left: string[];
}
/** Moves the open vault and its backups into `folder`, used there at once. */
export const moveVault = (folder: string) => invoke<MovedVault>("move_vault", { folder });
export const setStartWithWindows = (enabled: boolean) =>
  invoke<void>("set_start_with_windows", { enabled });
export const openLogFolder = () => invoke<void>("open_log_folder");
export const restartApp = () => invoke<void>("restart");

/** Type filter names for the type picker; mirrors `ValueKind::filter_name` in tuck-core. */
export const KINDS = [
  "text",
  "token",
  "url",
  "ip",
  "email",
  "uuid",
  "cmd",
  "conn",
  "jwt",
  "key",
  "json",
  "dotenv",
] as const;

/**
 * What the badges and the type picker call each type (the "Type" column of
 * docs/SPEC.md, "Type detection"). Filter chips keep the filter names, since
 * they echo what was typed.
 */
const TYPE_LABELS: Record<string, string> = {
  text: "Text",
  token: "Token",
  url: "URL",
  ip: "IP address",
  email: "Email",
  uuid: "UUID",
  cmd: "Command",
  conn: "Connection string",
  jwt: "JWT",
  key: "PEM key",
  json: "JSON",
  dotenv: "Env lines",
};

/**
 * `acme.staging.token` -> `acme.staging.`; a key without a parent -> "". The
 * next key after "save and add another" starts with it, so siblings are quick.
 */
export function parentOf(key: string): string {
  const dot = key.lastIndexOf(".");
  return dot < 0 ? "" : key.slice(0, dot + 1);
}

/** The label for a type filter name; unknown names are shown as they are. */
export function typeLabel(kind: string): string {
  return TYPE_LABELS[kind] ?? kind;
}

// Notes (src-tauri/src/commands/notes.rs): plain files, no unlock needed.

/** What a note file looked like when read or saved; another program changing it shows as a new stamp. */
export interface NoteStamp {
  modifiedUs: number;
  len: number;
}

/** How the file stores what the editor does not show; passed back when saving. */
export interface NoteFormat {
  crlf: boolean;
  bom: boolean;
}

export interface NoteContent {
  /** The file name, e.g. 2026-12-08-143205.md. */
  name: string;
  /** null when the file cannot be shown; `problem` says why. */
  text: string | null;
  format: NoteFormat;
  stamp: NoteStamp;
  /** Too large to edit in tuck. */
  readOnly: boolean;
  problem: string | null;
}

interface NotesStart {
  folder: string;
  /** In OneDrive: notes are uploaded as plain text. */
  synced: boolean;
  /** The last edited note; null when there are none yet. */
  note: NoteContent | null;
  /** This note window is pinned on top of other apps. */
  pinned: boolean;
}

interface NoteSaved {
  /** null for a new note that was still empty, so nothing was written. */
  name: string | null;
  stamp: NoteStamp | null;
  /** The file changed elsewhere: the name its version was kept under. */
  keptOther: string | null;
}

/** The popup's Notes view: the last edited note not open in a window. */
export const openNotes = () => invoke<NotesStart>("open_notes");
/** A note window: its note, or null for a new note. */
export const openWindowNote = () => invoke<NotesStart>("open_window_note");
/**
 * Opens a note in its own window (null: a new note), or brings its window
 * to the front if it has one. Hides the popup.
 */
export const openNoteWindow = (name: string | null) => invoke<void>("open_note_window", { name });
/** A note window is being closed by the user: its note no longer reopens at start. */
export const forgetNoteWindow = () => invoke<void>("forget_note_window");
/** Keeps this note window on top of other apps, or stops doing so. */
export const setNotePinned = (pinned: boolean) => invoke<void>("set_note_pinned", { pinned });
export const readNote = (name: string) => invoke<NoteContent>("read_note", { name });
export const writeNote = (args: {
  name: string | null;
  text: string;
  format: NoteFormat;
  stamp: NoteStamp | null;
  utcOffsetSeconds: number;
}) => invoke<NoteSaved>("write_note", args);

/** A note in the notes list (Ctrl+L). */
export interface NoteSummary {
  name: string;
  /** Empty for a note without text, or one tuck cannot read. */
  title: string;
  /** A line under the title: one matching the filter, or else the first one. */
  snippet: string;
  modifiedMs: number;
  /** Open in its own window; the popup does not edit it. */
  inWindow: boolean;
}

/** Notes matching every word of `filter`, title matches first, then newest. */
export const listNotes = (filter: string) => invoke<NoteSummary[]>("list_notes", { filter });
/** Moves a note to the notes folder's `deleted` folder; returns its name there. */
export const deleteNote = (name: string) => invoke<string>("delete_note", { name });

/** A secret found in text pasted into a note. */
export interface PastedSecret {
  /** The part to move into the vault: the paste trimmed, or one line of it. */
  value: string;
  kind: string;
}

/** The secrets nudge: whether pasted text is a secret by tuck's rules. */
/** Copies a note's code block, kept out of clipboard history (not cleared
 * later: it is note text, not a vault value). */
export const copyText = (text: string) => invoke<void>("copy_text", { text });

/**
 * Saves an image pasted into a note in the notes folder's attachments
 * folder; returns its file name there (ADR 0014). The bytes go as the raw
 * request body, not as JSON.
 */
export const saveNoteImage = (bytes: Uint8Array) =>
  invoke<string>("save_note_image", bytes, { headers: { "utc-offset": String(utcOffsetSeconds(null)) } });

/** The bytes of an image in the attachments folder, to show in a note. */
export const readNoteImage = (name: string) => invoke<ArrayBuffer>("read_note_image", { name });

/** Opens an image of a note in the default image viewer. */
export const openNoteImage = (name: string) => invoke<void>("open_note_image", { name });

/** Opens a web link from a note in the default browser (http and https only). */
export const openLink = (link: string) => invoke<void>("open_link", { link });
export const checkPaste = (text: string) => invoke<PastedSecret | null>("check_paste", { text });
