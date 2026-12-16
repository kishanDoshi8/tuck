import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  checkSave,
  errorText,
  hide,
  parentOf,
  reveal,
  saveItem,
  setShowKeyTips,
  startValue,
  typeLabel,
  utcOffsetSeconds,
  type SaveCheck,
  type ValueSource,
} from "../shared/api";
import { Hint, Kbd, ShortcutsHint } from "../shared/Kbd";
import { SaveIcon } from "../shared/icons";
import { withKey } from "../shared/saveInput";

/** How long the "Saved" line stays before the popup closes. */
const DONE_MS = 900;
/** How long Ctrl+R shows the value being replaced, as in Search. */
const REVEAL_MS = 10_000;
const MASK = "••••••••••••";
const PLAIN_KIND = "text";

/** Key used in the tips until the user has typed one. */
const SAMPLE_KEY = "github.work.token";

interface Props {
  showTips: boolean;
  /** On screen and in charge of the keyboard (see Popup). */
  active: boolean;
  /** Changes when the view should focus its field again. */
  focusKey: number;
  onShowShortcuts: () => void;
}

/**
 * Quick save (docs/SPEC.md, "Saving"): the selected or copied text is the
 * value; the user types a key with optional modifiers and presses Enter.
 */
export function SaveView({ showTips: initialShowTips, active, focusKey, onShowShortcuts }: Props) {
  const [showTips, setShowTips] = useState(initialShowTips);
  const [input, setInput] = useState("");
  const [value, setValue] = useState("");
  // Where the untouched value came from; null once it is edited. Only a
  // clipboard value clears the clipboard after saving: selected and typed
  // values never touch it.
  const [source, setSource] = useState<ValueSource | null>(null);
  const [editingValue, setEditingValue] = useState(false);
  const [check, setCheck] = useState<SaveCheck | null>(null);
  const [suggestion, setSuggestion] = useState(0);
  const [error, setError] = useState("");
  const [done, setDone] = useState("");
  // The line shown after "save and add another", until the next keystroke.
  const [saved, setSaved] = useState("");
  // Items saved with "save and add another" since the view opened.
  const [savedCount, setSavedCount] = useState(0);
  const [busy, setBusy] = useState(false);
  // The value of the item a save would replace, after Ctrl+R; dropped after
  // 10 seconds or when the key changes.
  const [oldValue, setOldValue] = useState<{ key: string; value: string } | null>(null);
  const keyRef = useRef<HTMLInputElement>(null);
  const valueRef = useRef<HTMLTextAreaElement>(null);
  // The timer that closes the popup after a save. Cleared when the view goes
  // away, so it cannot close a popup the user reopened in the meantime.
  const closeTimer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(closeTimer.current), []);

  useEffect(() => {
    startValue().then(
      (start) => {
        setValue(start?.text ?? "");
        setSource(start?.source ?? null);
      },
      (e) => setError(errorText(e)),
    );
  }, []);

  useEffect(() => {
    // After a save the key exists, so a fresh check would report it as an
    // item to replace while the "Saved" line is showing.
    if (done) return;
    let current = true;
    checkSave(input, value).then(
      (result) => {
        if (current) {
          setCheck(result);
          setSuggestion(0);
        }
      },
      (e) => {
        if (current) setError(errorText(e));
      },
    );
    return () => {
      current = false;
    };
  }, [input, value, done]);

  useEffect(() => {
    if (!oldValue) return;
    const timer = window.setTimeout(() => setOldValue(null), REVEAL_MS);
    return () => window.clearTimeout(timer);
  }, [oldValue]);

  const existingKey = check?.existing?.key ?? null;
  useEffect(() => {
    setOldValue((shown) => (shown && shown.key === existingKey ? shown : null));
  }, [existingKey]);

  useEffect(() => {
    if (editingValue) {
      valueRef.current?.focus();
      valueRef.current?.select();
    } else {
      keyRef.current?.focus();
    }
  }, [editingValue]);

  // Coming back to this view: focus where the user was, without selecting
  // the value again.
  useEffect(() => {
    if (!active) return;
    if (editingValue) valueRef.current?.focus();
    else keyRef.current?.focus();
    // Only on becoming active: the effect above handles Tab between the key
    // and the value, and selects the value then.
  }, [active, focusKey]);

  /**
   * Saves the item. Then the popup closes, or with `another` (Ctrl+Shift+Enter)
   * it stays open for the next item: the value is cleared and the key keeps
   * its parent (docs/SPEC.md, "Saving").
   */
  async function save(overwrite: boolean, another = false) {
    if (busy) return;
    if (!value.trim()) {
      setError("The value is empty. Press Tab to type one.");
      return;
    }
    setBusy(true);
    // The check shown can be a keystroke behind (it runs after each change),
    // so decide on a fresh one for exactly what will be saved.
    let fresh: SaveCheck;
    try {
      fresh = await checkSave(input, value);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
      return;
    }
    setCheck(fresh);
    const refusal = !fresh.key
      ? (fresh.error ?? "Type a key, e.g. stripe.test.secret_key")
      : fresh.existing && !overwrite
        ? `${fresh.existing.key} already exists. Ctrl+Enter replaces it.`
        : "";
    if (refusal) {
      setError(refusal);
      setBusy(false);
      return;
    }
    setError("");
    try {
      const outcome = await saveItem({
        input,
        value,
        overwrite,
        fromClipboard: source === "clipboard",
        utcOffsetSeconds: utcOffsetSeconds(fresh.expiryDate),
      });
      setValue("");
      const note = outcome.clipboardNote ? ` · ${outcome.clipboardNote}` : "";
      if (another) {
        // Later values are typed, so they never touch the clipboard.
        setSource(null);
        setInput(parentOf(outcome.key));
        setSaved(`Saved ${outcome.key}${note}. Type the next key and value.`);
        setSavedCount((n) => n + 1);
        setEditingValue(false);
        keyRef.current?.focus();
        setBusy(false);
      } else {
        setDone(`Saved ${outcome.key}${note}`);
        closeTimer.current = window.setTimeout(() => void hide(), DONE_MS);
      }
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  }

  /**
   * Ctrl+R: shows the value a save would replace, so it can be checked first
   * (docs/SPEC.md, "Saving"). Uses the same reveal command as Search.
   */
  function showOldValue() {
    const key = check?.existing?.key;
    if (!key || done) return;
    reveal(key).then(
      (value) => setOldValue({ key, value }),
      (e) => setError(errorText(e)),
    );
  }

  function isReveal(event: KeyboardEvent) {
    return event.ctrlKey && !event.shiftKey && !event.altKey && event.key.toLowerCase() === "r";
  }

  /** Puts a suggested key in the box, keeping the modifiers, with the
   * caret after the key so typing goes on from there. */
  function takeSuggestion(key: string) {
    const { text, caret } = withKey(input, key);
    setInput(text);
    requestAnimationFrame(() => keyRef.current?.setSelectionRange(caret, caret));
  }

  function acceptSuggestion() {
    const choice = check?.suggestions[suggestion];
    if (!choice) return false;
    takeSuggestion(choice.key);
    return true;
  }

  function onKeyKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    const suggestions = check?.suggestions ?? [];
    const caretAtEnd = event.currentTarget.selectionStart === input.length;
    // Ctrl+Tab switches views (Popup), so it is not Tab here.
    if (isReveal(event)) {
      event.preventDefault();
      showOldValue();
    } else if (event.key === "Tab" && !event.shiftKey && !event.ctrlKey) {
      event.preventDefault();
      setEditingValue(true);
    } else if (event.key === "ArrowDown" && suggestions.length > 0) {
      event.preventDefault();
      setSuggestion((i) => Math.min(i + 1, suggestions.length - 1));
    } else if (event.key === "ArrowUp" && suggestions.length > 0) {
      event.preventDefault();
      setSuggestion((i) => Math.max(i - 1, 0));
    } else if (event.key === "ArrowRight" && caretAtEnd && suggestions.length > 0) {
      if (acceptSuggestion()) event.preventDefault();
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (event.ctrlKey && event.shiftKey) void save(false, true);
      else void save(event.ctrlKey);
    }
  }

  function onValueKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (isReveal(event)) {
      event.preventDefault();
      showOldValue();
    } else if (event.key === "Tab" && !event.ctrlKey) {
      event.preventDefault();
      setEditingValue(false);
    } else if (event.key === "Enter" && event.ctrlKey && event.shiftKey) {
      event.preventDefault();
      void save(false, true);
    } else if (event.key === "Enter" && !event.shiftKey) {
      // Shift+Enter adds a line break; Enter saves, as in the key field.
      event.preventDefault();
      void save(event.ctrlKey);
    }
  }

  const secret = check?.secret ?? false;
  const firstLine = value.split(/\r?\n/)[0] ?? "";
  const shownValue = secret ? MASK : firstLine + (value.includes("\n") ? " …" : "");
  const suggestions = check?.suggestions ?? [];
  // Saving and adding another refuses an existing key, so its hint goes.
  const replacing = Boolean(check?.existing) && !done;
  const oldShown = oldValue !== null && oldValue.key === check?.existing?.key ? oldValue.value : null;
  // A hidden secret: the legend offers Ctrl+R in place of Tab while replacing.
  const oldHidden = replacing && check?.existing?.preview === null && oldShown === null;
  const message = done || error || saved || (input.trim() ? check?.error : "") || "";

  return (
    <section className="palette">
      <div className="search-bar">
        <SaveIcon />
        <input
          ref={keyRef}
          placeholder="Save as… e.g. stripe.test.secret_key, *acme.prod.token @2h"
          value={input}
          onChange={(e) => {
            setInput(e.target.value);
            setError("");
            setSaved("");
          }}
          onKeyDown={onKeyKeyDown}
          onFocus={() => setEditingValue(false)}
          spellCheck={false}
          aria-label="Key to save the value under"
          // Read-only rather than disabled while saving: a disabled field
          // loses focus, and after an error the user could not type on.
          readOnly={busy}
        />
      </div>

      {suggestions.length > 0 && !editingValue && (
        <ul className="suggestions">
          {suggestions.map((item, index) => (
            <li
              key={item.key}
              className={[index === suggestion ? "selected" : "", item.kind].join(" ").trim()}
              onMouseDown={(e) => {
                e.preventDefault();
                setSuggestion(index);
                takeSuggestion(item.key);
              }}
            >
              <span className="key">{item.key}</span>
              <span className="suggestion-note">{item.note}</span>
              {index === suggestion && <Kbd>→</Kbd>}
            </li>
          ))}
        </ul>
      )}

      <div className="save-body">
        <div className="field-label">
          Value
          {source && <span className="field-source">from {source}</span>}
        </div>
        {editingValue ? (
          <textarea
            ref={valueRef}
            className="value-editor"
            value={value}
            onChange={(e) => {
              setValue(e.target.value);
              setSource(null);
              setSaved("");
            }}
            onKeyDown={onValueKeyDown}
            spellCheck={false}
            aria-label="Value"
            rows={4}
          />
        ) : (
          <div
            className={value ? "value-preview" : "value-preview empty"}
            onClick={() => setEditingValue(true)}
          >
            {value ? (
              <span className={secret ? "preview masked" : "preview"}>{shownValue}</span>
            ) : (
              <span className="preview">
                {savedCount > 0
                  ? "Press Tab to type the next value."
                  : "Clipboard has no text. Press Tab to type a value."}
              </span>
            )}
          </div>
        )}

        <div className="chips">
          {check && check.kind !== PLAIN_KIND && <span className="badge">{typeLabel(check.kind)}</span>}
          {secret && <span className="badge">secret</span>}
          {check?.expiry && <span className="badge">{check.expiry}</span>}
          {check?.aliases.map((alias) => (
            <span key={alias} className="badge">
              #{alias}
            </span>
          ))}
        </div>

        {check?.existing && !done && (
          <div className="existing">
            <span className="field-label">Replaces</span>
            <span className="key">{check.existing.key}</span>
            <span
              className={
                oldShown !== null
                  ? "preview revealed"
                  : check.existing.preview === null
                    ? "preview masked"
                    : "preview"
              }
            >
              {oldShown ?? check.existing.preview ?? MASK}
            </span>
          </div>
        )}

        {!editingValue && showTips && (
          <KeyTips
            typedKey={check?.key ?? null}
            onHide={() => {
              setShowTips(false);
              setShowKeyTips(false).catch((e) => setError(errorText(e)));
            }}
          />
        )}
      </div>

      {message && (
        <p
          className={error || (!done && !saved && check?.error) ? "status status-error" : "status"}
          role="status"
        >
          {message}
        </p>
      )}

      {/* At most three shortcuts, only those that apply; Ctrl+/ lists the
          rest (docs/SPEC.md, "Popup views"). */}
      <footer className="legend">
        {replacing ? (
          <Hint keys={["Ctrl", "↵"]} label="Replace" />
        ) : (
          <>
            <Hint keys={["↵"]} label="Save" />
            <Hint keys={["Ctrl", "⇧", "↵"]} label="Save and add another" />
          </>
        )}
        {oldHidden ? (
          <Hint keys={["Ctrl", "R"]} label="Show old value" />
        ) : suggestions.length > 0 && !editingValue ? (
          <Hint keys={["→"]} label="Use suggestion" />
        ) : (
          <Hint keys={["Tab"]} label={editingValue ? "Back to key" : "Edit value"} />
        )}
        <ShortcutsHint onClick={onShowShortcuts} />
      </footer>
    </section>
  );
}

/**
 * A few save box options in plain words (docs/SPEC.md, "Inline modifiers"),
 * shown with the key being typed so the effect is easy to picture.
 */
function KeyTips({ typedKey, onHide }: { typedKey: string | null; onHide: () => void }) {
  const key = typedKey ?? SAMPLE_KEY;
  const tips = [
    { example: `${key}*`, meaning: "Hide the value (a password or token)" },
    { example: `${key}!`, meaning: "Always show the value" },
    { example: `${key} @2h`, meaning: "Mark it expired in 2 hours (or @30d)" },
    { example: `${key} @2027-03-31`, meaning: "Mark it expired after a date" },
    { example: `${key} #billing`, meaning: "Add another name to find it by" },
  ];
  return (
    <section className="tips">
      <header className="tips-header">
        <h2>Key tips</h2>
        <button
          type="button"
          className="tips-hide"
          tabIndex={-1}
          onMouseDown={(e) => e.preventDefault()}
          onClick={onHide}
          title="Turn on again in Manage, Settings"
        >
          Hide tips
        </button>
      </header>
      <p className="tips-intro">
        Name keys with dots, from general to specific: <code>{SAMPLE_KEY}</code>. Add to the end:
      </p>
      <dl>
        {tips.map((tip) => (
          <div key={tip.meaning} className="tip">
            <dt>{tip.example}</dt>
            <dd>{tip.meaning}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
