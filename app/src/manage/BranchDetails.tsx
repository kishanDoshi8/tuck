// Right pane for a branch (a key prefix such as `acme` or `stripe.test`):
// how many items are under it, and renaming all of them at once.
import { useEffect, useState, type FormEvent } from "react";
import { errorCode, errorText, renameBranch } from "../shared/api";

interface Props {
  path: string;
  count: number;
  /** The branch is also an item itself; offers to go back to it. */
  isItem: boolean;
  onRenamed: (path: string) => void;
  onShowItem: () => void;
  onDirty: (dirty: boolean) => void;
  onLocked: () => void;
}

export function BranchDetails({ path, count, isItem, onRenamed, onShowItem, onDirty, onLocked }: Props) {
  const [name, setName] = useState(path);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const dirty = name.trim() !== path;

  useEffect(() => {
    setName(path);
    setError("");
  }, [path]);
  useEffect(() => onDirty(dirty), [dirty, onDirty]);
  useEffect(() => () => onDirty(false), [onDirty]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!dirty || busy) return;
    setBusy(true);
    setError("");
    try {
      await renameBranch(path, name.trim());
      onDirty(false);
      onRenamed(name.trim());
    } catch (e) {
      if (errorCode(e) === "locked") onLocked();
      else setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="details" onSubmit={submit} aria-label={`Branch ${path}`}>
      <div className="details-body">
        <header className="details-header">
          <h1 className="branch-title">{path}</h1>
        </header>
        <p className="lead">
          {count} {count === 1 ? "item" : "items"} under this branch.
          {isItem && (
            <>
              {" "}
              <button type="button" className="link" onClick={onShowItem}>
                Show the item <code>{path}</code>
              </button>
            </>
          )}
        </p>
        <label className="field">
          <span className="field-name">Rename to</span>
          <input
            className="key-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            spellCheck={false}
            autoFocus
          />
        </label>
        <p className="field-help">
          Renames <code>{path}</code> and every key under it, for example{" "}
          <code>{path}.token</code> becomes <code>{name.trim() || "…"}.token</code>. Nothing
          changes if a new key is already taken.
        </p>
      </div>
      <footer className="action-bar">
        <span className={error ? "action-text status-error" : "action-text"}>{error}</span>
        <button type="submit" className="button button-primary" disabled={!dirty || busy}>
          {busy ? "Renaming…" : `Rename ${count} ${count === 1 ? "item" : "items"}`}
        </button>
      </footer>
    </form>
  );
}
