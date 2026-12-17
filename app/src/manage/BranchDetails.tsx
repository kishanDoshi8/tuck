// Right pane for a branch (a key prefix such as `acme` or `acme.staging`):
// what is under it at a glance, adding an item there, and renaming all of
// them at once (docs/SPEC.md, "Management window").
import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { branchItems, clearTime, copy, errorCode, errorText, renameBranch, typeLabel, type BranchItem } from "../shared/api";
import { fromNow } from "../shared/format";
import { CheckIcon, CopyIcon } from "../shared/icons";

const MASK = "••••••••";
const DAY_MS = 24 * 3600_000;
/** "Expires soon" in the summary: within this many days. */
const SOON_DAYS = 30;
/** "Not used" in the summary: no copy or paste for this many days. */
const STALE_DAYS = 90;
/** How long a Copy button reads "Copied" after a click. */
const COPIED_MS = 2_000;

interface Props {
  path: string;
  /** The branch is also an item itself; offers to go back to it. */
  isItem: boolean;
  /** Bumped when the vault changes, so the overview reloads. */
  version: number;
  onRenamed: (path: string) => void;
  onShowItem: () => void;
  onOpen: (key: string) => void;
  onAdd: () => void;
  onDirty: (dirty: boolean) => void;
  onLocked: () => void;
}

export function BranchDetails(props: Props) {
  const { path, isItem, version, onRenamed, onShowItem, onOpen, onAdd, onDirty, onLocked } = props;
  const [items, setItems] = useState<BranchItem[] | null>(null);
  const [name, setName] = useState(path);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  // The row whose Copy button shows "Copied", so the feedback is where the
  // click was; the status line below still says when the clipboard clears.
  const [copied, setCopied] = useState<string | null>(null);
  const dirty = name.trim() !== path;

  useEffect(() => {
    setName(path);
    setError("");
    setNotice("");
    setCopied(null);
  }, [path]);
  useEffect(() => {
    if (copied === null) return;
    const timer = setTimeout(() => setCopied(null), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);
  useEffect(() => onDirty(dirty), [dirty, onDirty]);
  useEffect(() => () => onDirty(false), [onDirty]);

  useEffect(() => {
    let current = true;
    branchItems(path).then(
      (found) => {
        if (current) setItems(found);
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
  }, [path, version, onLocked]);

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

  async function onCopy(key: string) {
    try {
      const seconds = await copy(key, false);
      setError("");
      setNotice(`Copied ${key} · clears in ${clearTime(seconds)}`);
      setCopied(key);
    } catch (e) {
      if (errorCode(e) === "locked") onLocked();
      else setError(errorText(e));
    }
  }

  const count = items?.length ?? 0;

  return (
    <form className="details" onSubmit={submit} aria-label={`Branch ${path}`}>
      <div className="details-body">
        <header className="details-header">
          <h1 className="branch-title">{path}</h1>
          <button type="button" className="button" onClick={onAdd}>
            + Add item here
          </button>
        </header>
        {items && <Summary items={items} />}
        {isItem && (
          <p className="lead">
            <button type="button" className="link" onClick={onShowItem}>
              Show the item <code>{path}</code>
            </button>
          </p>
        )}

        {items && items.length > 0 && (
          <ul className="branch-items" aria-label={`Items under ${path}`}>
            {items.map((item) => (
              <BranchRow
                key={item.key}
                item={item}
                path={path}
                copied={copied === item.key}
                onOpen={onOpen}
                onCopy={onCopy}
              />
            ))}
          </ul>
        )}

        <h2 className="section-title">Rename the branch</h2>
        <label className="rename-field">
          <span className="field-help">
            New name for <code>{path}</code>. Every key under it is renamed too.
          </span>
          <input
            className="key-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            spellCheck={false}
          />
        </label>
        <p className="field-help">
          {renameExample(path, name.trim(), items)}
          Nothing changes if a new key is already taken.
        </p>
      </div>
      <footer className="action-bar">
        <span className={error ? "action-text status-error" : "action-text"} role="status">
          {error || notice}
        </span>
        <button type="submit" className="button button-primary" disabled={!dirty || busy}>
          {busy ? "Renaming…" : `Rename ${count} ${count === 1 ? "item" : "items"}`}
        </button>
      </footer>
    </form>
  );
}

/** "For example, acme.prod.token becomes acme-corp.prod.token." from the
 * first item under the branch, once a different name is typed. */
function renameExample(path: string, name: string, items: BranchItem[] | null): ReactNode {
  const first = items?.[0]?.key;
  if (!first || !name || name === path) return null;
  const rest = first.slice(path.length);
  return (
    <>
      For example, <code>{first}</code> becomes <code>{name + rest}</code>.{" "}
    </>
  );
}

/** One line of counts; parts that are zero are left out. */
function Summary({ items }: { items: BranchItem[] }) {
  const now = Date.now();
  const secret = items.filter((i) => i.secret).length;
  const expired = items.filter((i) => i.expired).length;
  const soon = items.filter(
    (i) => !i.expired && i.expiresAt !== null && i.expiresAt - now <= SOON_DAYS * DAY_MS,
  ).length;
  const stale = items.filter((i) => i.lastUsedAt === null || now - i.lastUsedAt > STALE_DAYS * DAY_MS).length;
  const parts = [`${items.length} ${items.length === 1 ? "item" : "items"}`];
  if (secret) parts.push(`${secret} secret`);
  if (expired) parts.push(`${expired} expired`);
  if (soon) parts.push(`${soon} ${soon === 1 ? "expires" : "expire"} within ${SOON_DAYS} days`);
  if (stale) parts.push(`${stale} not used in ${STALE_DAYS} days`);
  return <p className="lead branch-summary">{parts.join(" · ")}</p>;
}

function BranchRow({
  item,
  path,
  copied,
  onOpen,
  onCopy,
}: {
  item: BranchItem;
  path: string;
  copied: boolean;
  onOpen: (key: string) => void;
  onCopy: (key: string) => void;
}) {
  // The part below the branch, so long keys stay readable: `staging.api_url`
  // under `acme`. The branch's own item shows as its full key.
  const rest = item.key.length > path.length ? item.key.slice(path.length + 1) : item.key;
  const when = item.expired
    ? "expired"
    : item.expiresAt !== null
      ? `expires ${fromNow(item.expiresAt)}`
      : item.lastUsedAt !== null
        ? `used ${fromNow(item.lastUsedAt)}`
        : "never used";
  // Two lines: key, type and Copy on top; value and dates below. The open
  // button covers the whole row (a button cannot hold the Copy button), and
  // the text sits over it without taking clicks.
  return (
    <li className={item.expired ? "branch-item expired" : "branch-item"}>
      <button type="button" className="branch-open" onClick={() => onOpen(item.key)} aria-label={`Open ${item.key}`} />
      <span className="branch-line">
        <span className="branch-key" title={item.key}>
          {rest}
        </span>
        {item.kind !== "text" && <span className="badge">{typeLabel(item.kind)}</span>}
      </span>
      <button
        type="button"
        className={copied ? "button button-small branch-copy copied" : "button button-small branch-copy"}
        onClick={() => onCopy(item.key)}
        aria-label={copied ? `Copied ${item.key}` : `Copy ${item.key}`}
      >
        {copied ? <CheckIcon /> : <CopyIcon />}
        {copied ? "Copied" : "Copy"}
      </button>
      <span className={item.preview === null ? "branch-preview masked" : "branch-preview"}>
        {item.preview ?? MASK}
      </span>
      <span className={item.expired ? "branch-when warn" : "branch-when"}>{when}</span>
    </li>
  );
}
