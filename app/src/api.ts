// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.
// The frontend never receives item values: only keys and metadata.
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
  kind: string;
  secret: boolean;
  expired: boolean;
}

export const getStatus = () => invoke<Status>("status");
export const createVault = (password: string) => invoke<void>("create_vault", { password });
export const unlock = (password: string) => invoke<void>("unlock", { password });
export const lock = () => invoke<void>("lock");
export const search = (query: string) => invoke<ItemSummary[]>("search", { query });
export const copy = (key: string) => invoke<void>("copy", { key });
export const hide = () => invoke<void>("hide");

/** Tauri rejects with the Rust error string. */
export function errorText(error: unknown): string {
  return typeof error === "string" ? error : String(error);
}
