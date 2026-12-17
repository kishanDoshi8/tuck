// The abbreviation table editor (docs/decisions/0011), shown in place of the
// settings page. Built-in rows can be turned off or copied; your own rows are
// edited in place. Nothing is saved until Save (Ctrl+S); the rules are
// checked in Rust, which returns a reason per row.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  abbreviationTable,
  errorText,
  saveAbbreviations,
  type AbbreviationRow,
  type BuiltInAbbreviation,
} from "../shared/api";
import { Kbd } from "../shared/Kbd";

/** One of your rows as typed: words separated by commas or spaces. */
interface Draft {
  shorts: string;
  expansions: string;
  secret: boolean;
}

interface Props {
  onClose: () => void;
  onDirty: (dirty: boolean) => void;
}

const words = (text: string) =>
  text
    .split(/[\s,]+/)
    .map((word) => word.trim().toLowerCase())
    .filter(Boolean);

const toDraft = (row: AbbreviationRow): Draft => ({
  shorts: row.shorts.join(", "),
  expansions: row.expansions.join(", "),
  secret: row.secret,
});

const isBlank = (draft: Draft) => !draft.shorts.trim() && !draft.expansions.trim();

export function AbbreviationsEditor({ onClose, onDirty }: Props) {
  const [builtIn, setBuiltIn] = useState<BuiltInAbbreviation[] | null>(null);
  const [off, setOff] = useState<Set<string>>(new Set());
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [unreadable, setUnreadable] = useState(false);
  // Problems from the last save attempt, by index into `drafts`.
  const [problems, setProblems] = useState<Map<number, string>>(new Map());
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  // A secret built-in row waiting for "turn off" to be confirmed.
  const [confirmOff, setConfirmOff] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<"reset" | "discard" | null>(null);
  const [tryWord, setTryWord] = useState("");
  const bodyRef = useRef<HTMLDivElement>(null);
  const focusLast = useRef(false);

  async function load() {
    try {
      const table = await abbreviationTable();
      setBuiltIn(table.builtIn);
      setOff(new Set(table.builtIn.filter((row) => !row.on).map((row) => row.id)));
      setDrafts(table.rows.map(toDraft));
      setUnreadable(table.unreadable);
      setProblems(new Map());
      setDirty(false);
    } catch (e) {
      setError(errorText(e));
    }
  }

  useEffect(() => {
    void load();
  }, []);

  useEffect(() => {
    onDirty(dirty);
    if (dirty) setNotice("");
  }, [dirty, onDirty]);
  // Leaving the editor clears the window's unsaved-changes guard.
  useEffect(() => () => onDirty(false), [onDirty]);

  // A row added or copied: focus its first field.
  useEffect(() => {
    if (!focusLast.current) return;
    focusLast.current = false;
    const fields = bodyRef.current?.querySelectorAll<HTMLInputElement>(".own-row input[data-field]");
    fields?.[fields.length - 2]?.focus();
  }, [drafts]);

  function change(update: () => void) {
    update();
    setDirty(true);
    setConfirm(null);
  }

  function editDraft(index: number, patch: Partial<Draft>) {
    change(() => setDrafts((all) => all.map((draft, i) => (i === index ? { ...draft, ...patch } : draft))));
    setProblems((all) => {
      const next = new Map(all);
      next.delete(index);
      return next;
    });
  }

  function addRow(draft: Draft = { shorts: "", expansions: "", secret: false }) {
    focusLast.current = true;
    change(() => setDrafts((all) => [...all, draft]));
  }

  function removeRow(index: number) {
    change(() => setDrafts((all) => all.filter((_, i) => i !== index)));
    setProblems(new Map());
  }

  function setBuiltInOn(row: BuiltInAbbreviation, on: boolean) {
    if (!on && row.secret && confirmOff !== row.id) {
      // New items named this way would be saved unmasked: ask first.
      setConfirmOff(row.id);
      return;
    }
    setConfirmOff(null);
    change(() =>
      setOff((all) => {
        const next = new Set(all);
        if (on) next.delete(row.id);
        else next.add(row.id);
        return next;
      }),
    );
  }

  function copyToMine(row: BuiltInAbbreviation) {
    setConfirmOff(null);
    change(() => setOff((all) => new Set(all).add(row.id)));
    addRow(toDraft(row));
  }

  function reset() {
    change(() => {
      setOff(new Set());
      setDrafts([]);
    });
    setProblems(new Map());
    setNotice("Reset to the built-in table. Save to keep it.");
  }

  async function save() {
    if (!dirty || busy) return;
    // Blank rows (added and never filled) are dropped, not refused.
    const kept = drafts.map((draft, index) => ({ draft, index })).filter(({ draft }) => !isBlank(draft));
    const rows = kept.map(({ draft }) => ({
      shorts: words(draft.shorts),
      expansions: words(draft.expansions),
      secret: draft.secret,
    }));
    setBusy(true);
    setError("");
    try {
      const found = await saveAbbreviations([...off], rows);
      if (found.length > 0) {
        setProblems(new Map(found.map((problem) => [kept[problem.row].index, problem.message])));
        setError(found.length === 1 ? "One row needs a change." : `${found.length} rows need a change.`);
      } else {
        await load();
        setNotice("Saved. Search uses the new table at once.");
      }
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  function back() {
    if (dirty) setConfirm("discard");
    else onClose();
  }

  // Ctrl+S saves and Esc goes back (asking first with unsaved changes), from
  // anywhere in the editor.
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void save();
      } else if (event.key === "Escape") {
        event.preventDefault();
        if (confirm) setConfirm(null);
        else if (confirmOff) setConfirmOff(null);
        else back();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  /** Enter moves to the next field, as in a form filled from the keyboard. */
  function nextField(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    const fields = [...(bodyRef.current?.querySelectorAll<HTMLInputElement>("input[data-field]") ?? [])];
    fields[fields.indexOf(event.currentTarget) + 1]?.focus();
  }

  if (!builtIn) {
    return <section className="details settings">{error && <p className="status-error">{error}</p>}</section>;
  }

  return (
    <section className="details settings abbreviations" aria-label="Abbreviations">
      <div className="details-body" ref={bodyRef}>
        <button type="button" className="link back-link" onClick={back}>
          ← Settings
        </button>
        <h1 className="page-title">Abbreviations</h1>
        <p className="lead">
          Short forms search understands: <code>pw</code> finds <code>postgres.local.password</code>.
          Words are matched whole inside a key part (<code>sec</code> finds <code>secret_key</code>),
          ignoring case. Close matches and the save box use them too.
        </p>
        {unreadable && (
          <p className="status-error">
            The table stored in the vault could not be read, so the built-in one is in use. Saving
            replaces it.
          </p>
        )}

        <TryWord
          word={tryWord}
          onChange={setTryWord}
          builtIn={builtIn.filter((row) => !off.has(row.id))}
          own={drafts.filter((draft) => !isBlank(draft))}
        />

        <section className="settings-section" aria-labelledby="abbrev-own">
          <h2 id="abbrev-own">Your rows</h2>
          <p className="settings-description">
            Separate several words with commas. A short form can be in one row only. Secret: keys
            with these words are saved as secrets; items already saved keep their setting.
          </p>
          <div className="settings-card">
            {drafts.length === 0 && (
              <p className="setting-note">
                None yet. Add the words your vault uses, such as <code>stg</code> for staging.
              </p>
            )}
            {drafts.map((draft, index) => {
              const problem = problems.get(index);
              const oneLetter = words(draft.shorts).some((word) => word.length === 1);
              return (
                <div key={index} className={problem ? "own-row invalid" : "own-row"}>
                  <label className="abbrev-field">
                    <span className="field-name">Short forms</span>
                    <input
                      data-field
                      value={draft.shorts}
                      placeholder="stg"
                      spellCheck={false}
                      aria-invalid={problem ? true : undefined}
                      onChange={(e) => editDraft(index, { shorts: e.target.value })}
                      onKeyDown={nextField}
                    />
                  </label>
                  <label className="abbrev-field">
                    <span className="field-name">Stands for</span>
                    <input
                      data-field
                      value={draft.expansions}
                      placeholder="staging"
                      spellCheck={false}
                      onChange={(e) => editDraft(index, { expansions: e.target.value })}
                      onKeyDown={nextField}
                    />
                  </label>
                  <label className="abbrev-field own-secret">
                    <span className="field-name">Secret</span>
                    <input
                      type="checkbox"
                      role="switch"
                      className="switch"
                      checked={draft.secret}
                      onChange={(e) => editDraft(index, { secret: e.target.checked })}
                    />
                  </label>
                  <button
                    type="button"
                    className="button button-small"
                    aria-label={`Delete row ${index + 1}`}
                    onClick={() => removeRow(index)}
                  >
                    Delete
                  </button>
                  {problem && <p className="row-problem status-error">{problem}</p>}
                  {!problem && oneLetter && (
                    <p className="row-problem">One letter matches a lot of keys.</p>
                  )}
                </div>
              );
            })}
            <div className="own-add">
              <button type="button" className="button" onClick={() => addRow()}>
                Add row
              </button>
            </div>
          </div>
        </section>

        <section className="settings-section" aria-labelledby="abbrev-built-in">
          <h2 id="abbrev-built-in">Built in</h2>
          <p className="settings-description">
            Turn a row off if it gets in the way. To change one, copy it to your rows: the built-in
            row turns off and your copy is used.
          </p>
          <div className="settings-card">
            {builtIn.map((row) => {
              const on = !off.has(row.id);
              return (
                <div key={row.id} className={on ? "built-in-row" : "built-in-row off"}>
                  <div className="setting-text">
                    <span className="abbrev-words">
                      <code>{row.shorts.join(", ")}</code>
                      <span className="abbrev-arrow">→</span>
                      <code>{row.expansions.join(", ")}</code>
                      {row.secret && <span className="badge">secret</span>}
                      {row.new && <span className="badge badge-new">new</span>}
                    </span>
                    {confirmOff === row.id && (
                      <span className="setting-help status-error">
                        New items named {row.expansions[0]} will be saved unmasked unless you add{" "}
                        <code>*</code>.{" "}
                        <button type="button" className="link" onClick={() => setBuiltInOn(row, false)}>
                          Turn off
                        </button>{" "}
                        <button type="button" className="link" onClick={() => setConfirmOff(null)}>
                          Keep
                        </button>
                      </span>
                    )}
                  </div>
                  <div className="setting-control">
                    <button type="button" className="button button-small" onClick={() => copyToMine(row)}>
                      Copy to my rows
                    </button>
                    <input
                      type="checkbox"
                      role="switch"
                      className="switch"
                      aria-label={`Use ${row.shorts.join(", ")}`}
                      checked={on}
                      onChange={(e) => setBuiltInOn(row, e.target.checked)}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      </div>

      {confirm ? (
        <footer className="action-bar danger">
          <span className="action-text">
            {confirm === "reset"
              ? "Delete your rows and turn every built-in row back on?"
              : "Leave without saving your changes to the table?"}
          </span>
          <button type="button" className="button" onClick={() => setConfirm(null)} autoFocus>
            {confirm === "reset" ? "Cancel" : "Keep editing"}
          </button>
          <button
            type="button"
            className="button button-danger"
            onClick={() => {
              if (confirm === "reset") {
                setConfirm(null);
                reset();
              } else {
                onDirty(false);
                onClose();
              }
            }}
          >
            {confirm === "reset" ? "Reset" : "Discard"}
          </button>
        </footer>
      ) : (
        <footer className="action-bar">
          <button type="button" className="button" onClick={() => setConfirm("reset")}>
            Reset to built-in…
          </button>
          <span className={error ? "action-text status-error" : "action-text"} role="status">
            {error || notice || (dirty ? "Unsaved changes" : "")}
          </span>
          <button
            type="button"
            className="button button-primary"
            onClick={() => void save()}
            disabled={!dirty || busy}
          >
            {busy ? "Saving…" : "Save"}
            <Kbd>Ctrl</Kbd>
            <Kbd>S</Kbd>
          </button>
        </footer>
      )}
    </section>
  );
}

/** "Try a word": which row a word belongs to, in the table as edited. */
function TryWord({
  word,
  onChange,
  builtIn,
  own,
}: {
  word: string;
  onChange: (word: string) => void;
  builtIn: AbbreviationRow[];
  own: Draft[];
}) {
  const typed = word.trim().toLowerCase();
  const rows: { row: AbbreviationRow; mine: boolean }[] = [
    ...builtIn.map((row) => ({ row, mine: false })),
    ...own.map((draft) => ({
      row: { shorts: words(draft.shorts), expansions: words(draft.expansions), secret: draft.secret },
      mine: true,
    })),
  ];
  const found = typed
    ? rows.find(({ row }) => row.shorts.includes(typed) || row.expansions.includes(typed))
    : undefined;
  let result = "";
  if (typed && found) {
    const { row, mine } = found;
    const others = [...row.shorts, ...row.expansions].filter((w, i, all) => w !== typed && all.indexOf(w) === i);
    result =
      `${mine ? "Your row" : "Built in"}: ${typed} also finds ${others.join(", ") || "only itself"}` +
      (row.secret ? ". Keys with it are saved as secrets." : ".");
  } else if (typed) {
    result = "No row has this word. Search still finds it by its letters.";
  }
  return (
    <div className="try-word">
      <label className="abbrev-field">
        <span className="field-name">Try a word</span>
        <input
          value={word}
          placeholder="stg"
          spellCheck={false}
          aria-label="Try a word"
          onChange={(e) => onChange(e.target.value)}
        />
      </label>
      <p className="try-result" role="status">
        {result}
      </p>
    </div>
  );
}
