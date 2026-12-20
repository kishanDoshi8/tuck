// Right pane for one item: every field, edited in place, saved only with
// the Save button (or Ctrl+S). The value is masked or a one-line preview;
// the full value arrives only through reveal(), when the user asks to see
// or edit it, and is dropped when this pane goes away.
import { useEffect, useRef, useState, type RefObject } from "react";
import {
  clearTime,
  copy,
  deleteItem,
  errorCode,
  errorText,
  getItem,
  KINDS,
  reveal,
  typeLabel,
  updateItem,
  utcOffsetSeconds,
  type ExpiryChange,
  type ItemDetails as Details,
} from "../shared/api";
import { Kbd } from "../shared/Kbd";
import { expiryDate, formatTime, fromNow } from "../shared/format";

const REVEAL_MS = 10_000;
const NOTICE_MS = 2_500;
const MASK = "••••••••••••";

interface Props {
  itemKey: string;
  /** Bumped when the vault changed elsewhere; reloads unless there are edits. */
  version: number;
  /** Items below this key, for the "rename branch" link; 0 if none. */
  childCount: number;
  onSaved: (key: string) => void;
  onDeleted: () => void;
  onDirty: (dirty: boolean) => void;
  onLocked: () => void;
  onRenameBranch: () => void;
}

/** The form's fields, as typed. */
interface Form {
  key: string;
  /** A type picked by hand; null keeps the saved one. */
  kind: string | null;
  secret: boolean;
  expiry: ExpiryChange;
  aliases: string;
  comment: string;
}

function formOf(details: Details): Form {
  return {
    key: details.key,
    kind: null,
    secret: details.secret,
    expiry: { change: "keep" },
    aliases: details.aliases.join(", "),
    comment: details.comment ?? "",
  };
}

/** Editing the value: what reveal() returned, and the text now. */
interface ValueEdit {
  original: string;
  text: string;
}

export function ItemDetails(props: Props) {
  const { itemKey, version, onDirty, onLocked } = props;
  const [details, setDetails] = useState<Details | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const [valueEdit, setValueEdit] = useState<ValueEdit | null>(null);
  const [revealed, setRevealed] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const expiryRef = useRef<HTMLInputElement>(null);

  const dirty =
    !!details &&
    !!form &&
    (form.key !== details.key ||
      form.kind !== null ||
      form.secret !== details.secret ||
      form.expiry.change !== "keep" ||
      form.aliases !== details.aliases.join(", ") ||
      form.comment !== (details.comment ?? "") ||
      (valueEdit !== null && valueEdit.text !== valueEdit.original));
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;

  useEffect(() => onDirty(dirty), [dirty, onDirty]);
  // Leaving this item (or closing the window) is never "dirty" afterwards.
  useEffect(() => () => onDirty(false), [onDirty]);

  function fail(e: unknown) {
    if (errorCode(e) === "locked") onLocked();
    else setError(errorText(e));
  }

  // Load on a new item; on a change elsewhere only if nothing is being edited,
  // so another window's save never wipes what the user typed here.
  const loadedKey = useRef<string | null>(null);
  useEffect(() => {
    const isNewItem = loadedKey.current !== itemKey;
    if (!isNewItem && dirtyRef.current) return;
    let current = true;
    getItem(itemKey).then(
      (found) => {
        if (!current) return;
        loadedKey.current = itemKey;
        setDetails(found);
        setForm(formOf(found));
        setError("");
        if (isNewItem) {
          setValueEdit(null);
          setRevealed(null);
          setConfirmDelete(false);
        }
      },
      (e) => current && fail(e),
    );
    return () => {
      current = false;
    };
    // Only these two decide when to load; fail reads props that stay the
    // same while the pane is shown.
  }, [itemKey, version]);

  // A revealed value is shown for 10 seconds, as in the popup.
  useEffect(() => {
    if (revealed === null) return;
    const timer = setTimeout(() => setRevealed(null), REVEAL_MS);
    return () => clearTimeout(timer);
  }, [revealed]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), NOTICE_MS);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    if (form?.expiry.change === "set") expiryRef.current?.focus();
  }, [form?.expiry.change]);

  async function onReveal() {
    if (!details) return;
    try {
      setRevealed(await reveal(details.key));
    } catch (e) {
      fail(e);
    }
  }

  async function onEditValue() {
    if (!details) return;
    try {
      const value = await reveal(details.key);
      setValueEdit({ original: value, text: value });
      setRevealed(null);
    } catch (e) {
      fail(e);
    }
  }

  async function onCopy() {
    if (!details) return;
    try {
      const seconds = await copy(details.key, false);
      setNotice(`Copied · clears in ${clearTime(seconds)}`);
    } catch (e) {
      fail(e);
    }
  }

  function discard() {
    if (!details) return;
    setForm(formOf(details));
    setValueEdit(null);
    setError("");
  }

  async function save() {
    if (!details || !form || !dirty || busy) return;
    const expiry: ExpiryChange =
      form.expiry.change === "set" ? { change: "set", text: form.expiry.text } : form.expiry;
    const date = expiry.change === "set" ? expiryDate(expiry.text) : null;
    setBusy(true);
    setError("");
    try {
      const savedKey = await updateItem(details.key, {
        key: form.key,
        kind: form.kind,
        secret: form.secret,
        expiry,
        aliases: form.aliases.split(","),
        comment: form.comment,
        value: valueEdit && valueEdit.text !== valueEdit.original ? valueEdit.text : null,
        utcOffsetSeconds: utcOffsetSeconds(date),
      });
      // Load what was saved (the backend cleans some fields) right here. The
      // vault-changed event cannot be relied on for this: Rust sends it
      // before the command returns, so it arrives while the form still
      // counts as edited and the reload above skips it.
      const saved = await getItem(savedKey);
      loadedKey.current = saved.key;
      dirtyRef.current = false;
      setDetails(saved);
      setForm(formOf(saved));
      setValueEdit(null);
      props.onSaved(saved.key);
      setNotice("Saved");
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (!details) return;
    setBusy(true);
    try {
      await deleteItem(details.key);
      props.onDeleted();
    } catch (e) {
      fail(e);
      setBusy(false);
    }
  }

  // Shortcuts for the whole window while this pane is shown. Delete only
  // when focus is not in a text field, where it deletes characters.
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      const inField = event.target instanceof HTMLInputElement ||
        event.target instanceof HTMLTextAreaElement ||
        event.target instanceof HTMLSelectElement;
      const letter = event.key.toLowerCase();
      if (event.ctrlKey && letter === "s") {
        event.preventDefault();
        void save();
      } else if (event.ctrlKey && letter === "r") {
        event.preventDefault();
        void onReveal();
      } else if (event.key === "Delete" && !inField) {
        event.preventDefault();
        setConfirmDelete(true);
      } else if (event.key === "Escape" && confirmDelete) {
        event.preventDefault();
        setConfirmDelete(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!details || !form) {
    return <section className="details">{error && <p className="status-error">{error}</p>}</section>;
  }

  const set = (change: Partial<Form>) => setForm({ ...form, ...change });
  const kind = form.kind ?? details.kind;
  const valueChanged = valueEdit !== null && valueEdit.text !== valueEdit.original;

  return (
    <section className="details" aria-label={`Item ${details.key}`}>
      <div className="details-body">
        <header className="details-header">
          <input
            className="key-input"
            value={form.key}
            onChange={(e) => set({ key: e.target.value })}
            spellCheck={false}
            aria-label="Key"
          />
          {details.expired && <span className="badge badge-warn">expired</span>}
        </header>

        <div className="value-box">
          {valueEdit ? (
            <textarea
              className="value-editor"
              value={valueEdit.text}
              onChange={(e) => setValueEdit({ ...valueEdit, text: e.target.value })}
              rows={Math.min(Math.max(valueEdit.text.split("\n").length, 3), 12)}
              spellCheck={false}
              autoFocus
              aria-label="Value"
            />
          ) : (
            <pre
              className={[
                "value-shown",
                revealed !== null ? "revealed" : "",
                revealed === null && details.preview === null ? "masked" : "",
              ].join(" ")}
            >
              {revealed ?? details.preview ?? MASK}
            </pre>
          )}
          <div className="value-actions">
            {valueEdit ? (
              <>
                {valueChanged && form.kind === null && (
                  <span className="hint">The type is detected again on save.</span>
                )}
                <button type="button" className="button" onClick={() => setValueEdit(null)}>
                  Undo value edit
                </button>
              </>
            ) : (
              <>
                {revealed !== null ? (
                  <span className="hint">Hides in 10 s</span>
                ) : (
                  <button type="button" className="button" onClick={() => void onReveal()}>
                    Reveal <Kbd>Ctrl</Kbd>
                    <Kbd>R</Kbd>
                  </button>
                )}
                <button type="button" className="button" onClick={() => void onCopy()}>
                  Copy
                </button>
                <button type="button" className="button" onClick={() => void onEditValue()}>
                  Edit value
                </button>
              </>
            )}
          </div>
        </div>

        <div className="fields">
          <label className="field">
            <span className="field-name">Type</span>
            <select value={kind} onChange={(e) => set({ kind: e.target.value === details.kind ? null : e.target.value })}>
              {KINDS.map((name) => (
                <option key={name} value={name}>
                  {typeLabel(name)}
                </option>
              ))}
            </select>
          </label>

          <label className="field field-check">
            <span className="field-name">Secret</span>
            <span className="field-switch">
              <input
                type="checkbox"
                role="switch"
                className="switch"
                checked={form.secret}
                onChange={(e) => set({ secret: e.target.checked })}
              />
              <span className="field-help">Hidden in lists and previews until you reveal it</span>
            </span>
          </label>

          <div className="field">
            <span className="field-name">Expires</span>
            <ExpiryField
              expiresAt={details.expiresAt}
              deletesAt={details.deletesAt}
              expiry={form.expiry}
              onChange={(expiry) => set({ expiry })}
              inputRef={expiryRef}
            />
          </div>

          <label className="field">
            <span className="field-name">Aliases</span>
            <input
              value={form.aliases}
              onChange={(e) => set({ aliases: e.target.value })}
              placeholder="Other names search should match, e.g. db, pg"
              spellCheck={false}
            />
          </label>

          <label className="field field-top">
            <span className="field-name">Comment</span>
            <textarea
              value={form.comment}
              onChange={(e) => set({ comment: e.target.value })}
              rows={3}
              placeholder="Where it came from, what it is for"
            />
          </label>
        </div>

        <dl className="times">
          <dt>Created</dt>
          <dd>{formatTime(details.createdAt)}</dd>
          <dt>Updated</dt>
          <dd>{formatTime(details.updatedAt)}</dd>
          <dt>Last used</dt>
          <dd>
            {details.lastUsedAt === null
              ? "Never"
              : `${formatTime(details.lastUsedAt)} (${fromNow(details.lastUsedAt)})`}
          </dd>
        </dl>

        {props.childCount > 0 && (
          <p className="branch-link">
            {props.childCount} more {props.childCount === 1 ? "item is" : "items are"} under{" "}
            <code>{details.key}</code>.{" "}
            <button type="button" className="link" onClick={props.onRenameBranch}>
              Rename the whole branch
            </button>
          </p>
        )}
      </div>

      {confirmDelete ? (
        <footer className="action-bar danger">
          <span className="action-text">
            Delete <code>{details.key}</code>? You can undo it until you save anything else.
          </span>
          <button type="button" className="button" onClick={() => setConfirmDelete(false)}>
            Cancel
          </button>
          <button type="button" className="button button-danger" onClick={() => void remove()} disabled={busy} autoFocus>
            Delete
          </button>
        </footer>
      ) : (
        <footer className="action-bar">
          <button type="button" className="button" onClick={() => setConfirmDelete(true)}>
            Delete…
          </button>
          <span className={error ? "action-text status-error" : "action-text"}>
            {error || notice || (dirty ? "Unsaved changes" : "")}
          </span>
          {dirty && (
            <button type="button" className="button" onClick={discard}>
              Discard
            </button>
          )}
          <button
            type="button"
            className="button button-primary"
            onClick={() => void save()}
            disabled={!dirty || busy}
          >
            {busy ? "Saving…" : "Save changes"}
            <Kbd>Ctrl</Kbd>
            <Kbd>S</Kbd>
          </button>
        </footer>
      )}
    </section>
  );
}

interface ExpiryProps {
  expiresAt: number | null;
  /** When automatic deletion deletes it, if that is on. */
  deletesAt: number | null;
  expiry: ExpiryChange;
  onChange: (expiry: ExpiryChange) => void;
  inputRef: RefObject<HTMLInputElement | null>;
}

/** Keep, remove, or set an expiry with the save box grammar. */
function ExpiryField({ expiresAt, deletesAt, expiry, onChange, inputRef }: ExpiryProps) {
  if (expiry.change === "set") {
    return (
      <span className="expiry">
        <input
          ref={inputRef}
          value={expiry.text}
          onChange={(e) => onChange({ change: "set", text: e.target.value })}
          placeholder="30m, 2h, 7d, 1w or 2027-03-31"
          spellCheck={false}
        />
        <button type="button" className="button" onClick={() => onChange({ change: "keep" })}>
          Cancel
        </button>
      </span>
    );
  }
  if (expiry.change === "clear") {
    return (
      <span className="expiry">
        <span className="expiry-text">Never (removed on save)</span>
        <button type="button" className="button" onClick={() => onChange({ change: "keep" })}>
          Undo
        </button>
      </span>
    );
  }
  return (
    <span className="expiry">
      <span className="expiry-text">
        {expiresAt === null ? "Never" : `${formatTime(expiresAt)} (${fromNow(expiresAt)})`}
      </span>
      <button type="button" className="button" onClick={() => onChange({ change: "set", text: "" })}>
        {expiresAt === null ? "Set" : "Change"}
      </button>
      {expiresAt !== null && (
        <button type="button" className="button" onClick={() => onChange({ change: "clear" })}>
          Remove
        </button>
      )}
      {deletesAt !== null && (
        <span className="expiry-deletes">Deleted automatically {fromNow(deletesAt)} (Settings, Security).</span>
      )}
    </span>
  );
}
