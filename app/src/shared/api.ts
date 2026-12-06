// Typed wrappers around the Rust commands in src-tauri/src/commands/.
// The frontend receives keys, metadata and one-line previews of non-secret
// values. A secret value arrives only through reveal(), and the save box
// works with the clipboard text the user is about to save.
import { invoke } from "@tauri-apps/api/core";

export type VaultState = "noVault" | "locked" | "unlocked";
export type Mode = "find" | "save";

export interface Status {
  state: VaultState;
  vaultPath: string;
  hotkey: string;
  saveHotkey: string;
  hotkeyError: string | null;
  mode: Mode;
  showKeyTips: boolean;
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
}

export interface SearchResults {
  items: ItemSummary[];
  /** Filters the query turned on: type names, then "secret" and "expiring". */
  filters: string[];
}

export const getStatus = () => invoke<Status>("status");
export const createVault = (password: string) => invoke<void>("create_vault", { password });
export const unlock = (password: string) => invoke<void>("unlock", { password });
export const lock = () => invoke<void>("lock");
export const search = (query: string) => invoke<SearchResults>("search", { query });
/** Enter (close = true) or Ctrl+Enter (close = false). */
export const copy = (key: string, close: boolean) => invoke<void>("copy", { key, close });
/** Shift+Enter: types into the previous window; never touches the clipboard. */
export const unlockWithHello = () => invoke<boolean>("unlock_with_hello");
export const hideKeyTips = () => invoke<void>("hide_key_tips");
export const pasteValue = (key: string) => invoke<void>("paste_value", { key });
/** Ctrl+R: the only call that returns a value. Show briefly, then drop it. */
export const reveal = (key: string) => invoke<string>("reveal", { key });
export const hide = () => invoke<void>("hide");

/** Tauri rejects with the Rust error string. */
/** Mirrors `ErrorCode` in app/src-tauri/src/error.rs. */
export type ErrorCode =
  | "locked"
  | "wrongPassword"
  | "notFound"
  | "alreadyExists"
  | "invalidInput"
  | "changedOnDisk"
  | "unavailable"
  | "internal";

/** What a failed command rejects with. */
export interface CommandError {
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

export interface ExistingItem {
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
  existing: ExistingItem | null;
  suggestions: string[];
}

export interface SaveOutcome {
  key: string;
  clipboardNote: string | null;
}

export const clipboardText = () => invoke<string | null>("clipboard_text");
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
