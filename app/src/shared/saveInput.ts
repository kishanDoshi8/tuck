// The save box grammar on the frontend side: only what suggestions need.
// Parsing proper happens in Rust (check_save).

/**
 * `input` with its key replaced by `key`, keeping a `*` or `!` before or
 * after the key and the `@` / `#` modifiers after it, so taking a suggestion
 * never drops an expiry or an alias already typed. Also returns where the key
 * ends, to put the caret there.
 */
export function withKey(input: string, key: string): { text: string; caret: number } {
  const cut = input.search(/[@#]/);
  const head = cut >= 0 ? input.slice(0, cut) : input;
  const rest = cut >= 0 ? input.slice(cut).trimStart() : "";
  const lead = head.trimStart().match(/^[*!]/)?.[0] ?? "";
  const body = head.trim().slice(lead.length);
  const trail = body.match(/[*!]$/)?.[0] ?? "";
  const before = lead + key;
  return { text: before + trail + (rest ? ` ${rest}` : ""), caret: before.length };
}
