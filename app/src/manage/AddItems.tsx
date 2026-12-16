// Quick add: save one item after another without the save hotkey. Uses the
// save box's grammar and checks (check_save / save_item), so keys, `*`, `!`
// and `@` expiries behave exactly as in the popup. After each save the key
// keeps its parent (acme.staging.) so the next sibling is quick to type.
import { useEffect, useRef, useState } from "react";
import { withKey } from "../shared/saveInput";
import {
  checkSave,
  errorCode,
  errorText,
  parentOf,
  saveItem,
  utcOffsetSeconds,
  type SaveCheck,
  typeLabel,
} from "../shared/api";
import { Kbd } from "../shared/Kbd";

/** The fallback type; not worth a badge. */
const PLAIN_KIND = "text";

interface Props {
  /** Typed in the key field at the start, e.g. the selected branch. */
  prefix: string;
  onOpen: (key: string) => void;
  onDone: () => void;
  onDirty: (dirty: boolean) => void;
  onLocked: () => void;
}

export function AddItems({ prefix, onOpen, onDone, onDirty, onLocked }: Props) {
  const [input, setInput] = useState(prefix);
  const [value, setValue] = useState("");
  const [check, setCheck] = useState<SaveCheck | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  // Keys saved since the pane opened, newest first.
  const [added, setAdded] = useState<string[]>([]);
  const keyRef = useRef<HTMLInputElement>(null);
  const valueRef = useRef<HTMLTextAreaElement>(null);

  // Only a typed value counts as unsaved work; a half-typed key does not.
  useEffect(() => onDirty(value.trim() !== ""), [value, onDirty]);
  useEffect(() => () => onDirty(false), [onDirty]);

  useEffect(() => {
    let current = true;
    checkSave(input, value).then(
      (result) => {
        if (current) setCheck(result);
      },
      (e) => {
        if (!current) return;
        if (errorCode(e) === "locked") onLocked();
        else setError(errorText(e));
      },
    );
    return () => {
      current = false;
    };
  }, [input, value, onLocked]);

  const canSave = !busy && value.trim() !== "" && check?.key != null && !check.error;
  const replacing = check?.existing != null;

  async function save() {
    if (!canSave || !check) return;
    setBusy(true);
    setError("");
    try {
      const outcome = await saveItem({
        input,
        value,
        overwrite: replacing,
        fromClipboard: false,
        utcOffsetSeconds: utcOffsetSeconds(check.expiryDate),
      });
      const same = (key: string) => key.toLowerCase() === outcome.key.toLowerCase();
      setAdded((list) => [outcome.key, ...list.filter((key) => !same(key))]);
      setValue("");
      setInput(parentOf(outcome.key));
      keyRef.current?.focus();
    } catch (e) {
      if (errorCode(e) === "locked") onLocked();
      else setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  // Ctrl+S saves, as in the item details.
  const saveRef = useRef(save);
  saveRef.current = save;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void saveRef.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const keyError = input.trim() !== "" && check?.error ? check.error : "";

  return (
    <section className="details add-items" aria-label="Add items">
      <div className="details-body">
        <h1 className="page-title">Add items</h1>
        <p className="field-help add-help">
          Type a key such as <code>acme.staging.token</code>. Add <code>*</code> to hide the value,{" "}
          <code>!</code> to always show it, <code>@2h</code> or <code>@2027-03-31</code> for an expiry,{" "}
          <code>#billing</code> for another name to find it by.
          After saving, the key keeps its parent, so the next one is quick.
        </p>

        <header className="details-header">
          <input
            ref={keyRef}
            className="key-input"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              // Enter moves on to the value, like the next field of a form.
              if (e.key === "Enter") {
                e.preventDefault();
                valueRef.current?.focus();
              }
            }}
            placeholder="topic.context.field"
            spellCheck={false}
            autoFocus
            aria-label="Key"
          />
          {check && check.kind !== PLAIN_KIND && value.trim() !== "" && (
            <span className="badge">{typeLabel(check.kind)}</span>
          )}
          {check?.secret && value.trim() !== "" && <span className="badge">secret</span>}
          {check?.expiry && <span className="badge">{check.expiry}</span>}
          {check?.aliases.map((alias) => (
            <span key={alias} className="badge">
              #{alias}
            </span>
          ))}
        </header>
        {keyError && <p className="status-error">{keyError}</p>}
        {check && check.suggestions.length > 0 && (
          <p className="add-suggestions">
            {check.suggestions.map((suggestion) => (
              <button
                key={suggestion.key}
                type="button"
                className={suggestion.kind === "close" ? "filter-chip close" : "filter-chip"}
                title={suggestion.note}
                onClick={() => {
                  setInput(withKey(input, suggestion.key).text);
                  keyRef.current?.focus();
                }}
              >
                {suggestion.key}
                <span className="chip-note">{suggestion.note}</span>
              </button>
            ))}
          </p>
        )}

        <div className="value-box">
          <textarea
            ref={valueRef}
            className="value-editor"
            value={value}
            onChange={(e) => setValue(e.target.value)}
            rows={Math.min(Math.max(value.split("\n").length, 3), 12)}
            placeholder="Value"
            spellCheck={false}
            aria-label="Value"
          />
        </div>

        {replacing && check?.existing && (
          <p className="add-warning">
            <code>{check.existing.key}</code> already exists
            {check.existing.preview !== null ? ` (${check.existing.preview})` : " (secret)"}. Saving
            replaces its value; its aliases and comment are kept.
          </p>
        )}

        {added.length > 0 && (
          <div className="added-list">
            <span className="field-name">Added</span>
            <ul>
              {added.map((key) => (
                <li key={key}>
                  <button type="button" className="link" onClick={() => onOpen(key)}>
                    {key}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>

      <footer className="action-bar">
        <button type="button" className="button" onClick={onDone}>
          Done
        </button>
        <span className={error ? "action-text status-error" : "action-text"}>{error}</span>
        <button
          type="button"
          className={replacing ? "button button-danger" : "button button-primary"}
          onClick={() => void save()}
          disabled={!canSave}
        >
          {busy ? "Saving…" : replacing ? "Replace" : "Save"}
          <Kbd>Ctrl</Kbd>
          <Kbd>S</Kbd>
        </button>
      </footer>
    </section>
  );
}
