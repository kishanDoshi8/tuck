// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.
// The frontend receives keys, metadata and one-line previews of non-secret
// values. A secret value arrives only through reveal().
import { invoke } from "@tauri-apps/api/core";

export type VaultState = "noVault" | "locked" | "unlocked";

export interface Status {
  state: VaultState;
  vaultPath: string;
  hotkey: string;
  hotkeyError: string | null;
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

export const getStatus = () => invoke<Status>("status");
export const createVault = (password: string) => invoke<void>("create_vault", { password });
export const unlock = (password: string) => invoke<void>("unlock", { password });
export const lock = () => invoke<void>("lock");
export const search = (query: string) => invoke<ItemSummary[]>("search", { query });
/** Enter (close = true) or Ctrl+Enter (close = false). */
export const copy = (key: string, close: boolean) => invoke<void>("copy", { key, close });
/** Shift+Enter: types into the previous window; never touches the clipboard. */
export const typeValue = (key: string) => invoke<void>("type_value", { key });
/** Ctrl+R: the only call that returns a value. Show briefly, then drop it. */
export const reveal = (key: string) => invoke<string>("reveal", { key });
export const hide = () => invoke<void>("hide");

/** Tauri rejects with the Rust error string. */
export function errorText(error: unknown): string {
  return typeof error === "string" ? error : String(error);
}
