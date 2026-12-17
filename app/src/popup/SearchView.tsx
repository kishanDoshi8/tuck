import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  clearTime,
  copy,
  errorCode,
  errorText,
  lock,
  openManager,
  pasteValue,
  reveal,
  search,
  type ItemSummary,
  typeLabel,
} from "../shared/api";
import { HighlightedKey } from "../shared/HighlightedKey";
import { GettingStarted, type Hotkeys } from "../shared/GettingStarted";
import { Hint, Kbd, ShortcutsHint } from "../shared/Kbd";
import { LockIcon, SearchIcon } from "../shared/icons";

const REVEAL_MS = 10_000;
const NOTICE_MS = 2_000;
const MASK = "••••••••••••";
/** The fallback type when nothing specific was detected; not worth a chip. */
const PLAIN_KIND = "text";

interface Props {
  /** On screen and in charge of the keyboard (see Popup). */
  active: boolean;
  /** Changes when the view should focus its search box again. */
  focusKey: number;
  onLocked: () => void;
  onShowShortcuts: () => void;
  /** For the first-time guide while the vault is empty. */
  hotkeys: Hotkeys;
  /** Enter pastes and Shift+Enter copies (the enter_pastes setting). */
  enterPastes: boolean;
}

interface Revealed {
  key: string;
  value: string;
}

/** Loading shorter than this shows nothing instead of a skeleton. */
const SKELETON_DELAY_MS = 150;
const SKELETON_WIDTHS = [46, 62, 38];

export function SearchView({ active, focusKey, onLocked, onShowShortcuts, hotkeys, enterPastes }: Props) {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<ItemSummary[]>([]);
  // Close matches (docs/SPEC.md, "Close matches"): listed after the main
  // results, and reached with the same selection index past them.
  const [close, setClose] = useState<ItemSummary[]>([]);
  // Filters the backend found in the query, shown as chips.
  const [filters, setFilters] = useState<string[]>([]);
  // False until the first results arrive; "empty" text waits for them.
  const [loaded, setLoaded] = useState(false);
  // Skeleton rows only if loading takes long enough to notice, so a fast
  // search shows no flash at all.
  const [slow, setSlow] = useState(false);
  // Keyboard selection: what Enter acts on, and the only row with key hints.
  // -1 is nothing: with only close matches, Enter must not use a guess.
  const [selected, setSelected] = useState(0);
  // Mouse hover is a lighter highlight and never moves the selection.
  const [hovered, setHovered] = useState<number | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [revealed, setRevealed] = useState<Revealed | null>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (active) inputRef.current?.focus();
  }, [active, focusKey]);

  useEffect(() => {
    // Searched again on coming back to this view: an item saved meanwhile
    // shows up.
    if (!active) return;
    // Ignore results of a query the user has already typed past.
    let current = true;
    search(query).then(
      (found) => {
        if (current) {
          setItems(found.items);
          setClose(found.close);
          setFilters(found.filters);
          setSelected(found.items.length > 0 ? 0 : -1);
          setError("");
          setLoaded(true);
        }
      },
      (e) => {
        if (!current) return;
        if (errorCode(e) === "locked") {
          onLocked();
        } else {
          // Results of an earlier query would look like answers to this one.
          setItems([]);
          setClose([]);
          setFilters([]);
          setError(errorText(e));
        }
      },
    );
    return () => {
      current = false;
    };
  }, [query, onLocked, active]);

  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), SKELETON_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);

  // A revealed value is dropped after 10 seconds (docs/SPEC.md, Ctrl+R).
  useEffect(() => {
    if (!revealed) return;
    const timer = setTimeout(() => setRevealed(null), REVEAL_MS);
    return () => clearTimeout(timer);
  }, [revealed]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), NOTICE_MS);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    listRef.current
      ?.querySelector("li.selected")
      ?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  async function run(action: () => Promise<unknown>, done?: string) {
    try {
      await action();
      setError("");
      if (done) setNotice(done);
    } catch (e) {
      // The vault locked by itself (sleep, idle) while the popup was open.
      if (errorCode(e) === "locked") onLocked();
      else setError(errorText(e));
    }
  }

  // Main results, then close matches: one list for the keyboard.
  const rows = [...items, ...close];

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    const item = rows[selected] as ItemSummary | undefined;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setSelected((i) => Math.min(i + 1, rows.length - 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setSelected((i) => Math.max(i - 1, 0));
    } else if (event.key === "Tab") {
      // Keep focus in the search box; Ctrl+Tab switches views (Popup).
      event.preventDefault();
    } else if (event.key === "Enter" && item) {
      event.preventDefault();
      if (event.ctrlKey) {
        void run(async () => {
          const seconds = await copy(item.key, false, query);
          setNotice(`Copied ${item.key} · clears in ${clearTime(seconds)}`);
        });
      } else if (event.shiftKey !== enterPastes) {
        void run(() => pasteValue(item.key, query));
      } else {
        void run(() => copy(item.key, true, query));
      }
    } else if (event.ctrlKey && event.key.toLowerCase() === "o") {
      // Open the management window on the selected item. Marked as handled
      // so the popup's own Ctrl+O (no item) does not run as well.
      event.preventDefault();
      void run(() => openManager(item?.key ?? null));
    } else if (event.ctrlKey && event.key.toLowerCase() === "r" && item) {
      event.preventDefault();
      void run(async () => setRevealed({ key: item.key, value: await reveal(item.key) }));
    }
  }

  const selectedItem = rows[selected] as ItemSummary | undefined;
  // An empty query lists every item, so no results for it means an empty
  // vault: the first-time guide shows in place of the list.
  const vaultEmpty = loaded && !error && rows.length === 0 && query.trim() === "";

  async function onLock() {
    setRevealed(null);
    // A failure shows like any other; onLocked only once it worked.
    await run(async () => {
      await lock();
      onLocked();
    });
  }

  /** One result row; `index` counts main results, then close matches. */
  function renderRow(item: ItemSummary, index: number) {
    const isSelected = index === selected;
    const isRevealed = revealed?.key === item.key;
    const preview = isRevealed ? revealed.value : (item.preview ?? MASK);
    const isClose = index >= items.length;
    const classes = [
      isSelected ? "selected" : "",
      isClose ? "close" : "",
      !isSelected && index === hovered ? "hovered" : "",
      item.expired ? "expired" : "",
    ].join(" ");
    return (
      <li
        key={item.key}
        className={classes.trim() || undefined}
        onMouseEnter={() => setHovered(index)}
        onMouseLeave={() => setHovered(null)}
        onClick={() =>
          void run(() => (enterPastes ? pasteValue(item.key, query) : copy(item.key, true, query)))
        }
      >
        <div className="row-main">
          <HighlightedKey keyText={item.key} highlights={item.highlights} loose={item.loose} />
          <span
            className={[
              "preview",
              item.preview === null && !isRevealed ? "masked" : "",
              isRevealed ? "revealed" : "",
            ].join(" ")}
          >
            {preview}
          </span>
        </div>
        <div className="row-meta">
          {item.pickedFor && (
            <span className="picked" title={`You picked this for “${item.pickedFor}” before`}>
              picked for <span className="picked-query">{item.pickedFor}</span>
            </span>
          )}
          {item.unmatched && (
            <span className="picked" title={`Nothing in this item matched “${item.unmatched}”`}>
              no match for <span className="picked-query">{item.unmatched}</span>
            </span>
          )}
          {item.expired && <span className="badge badge-warn">expired</span>}
          {item.kind !== PLAIN_KIND && <span className="badge">{typeLabel(item.kind)}</span>}
          {isSelected && (
            <span className="row-keys" title="Paste into the app you came from">
              {!enterPastes && <Kbd>⇧</Kbd>}
              <Kbd>↵</Kbd>
            </span>
          )}
        </div>
      </li>
    );
  }

  return (
    <section className="palette">
      <div className="search-bar">
        <SearchIcon />
        {filters.map((name) => (
          <span key={name} className="filter-chip">
            {name}
          </span>
        ))}
        <input
          ref={inputRef}
          placeholder="Search, e.g. stripe sec or pg pw"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
          spellCheck={false}
          aria-label="Search"
        />
        <button
          type="button"
          className="icon-button"
          onClick={onLock}
          title="Lock the vault"
          aria-label="Lock the vault"
        >
          <LockIcon />
        </button>
      </div>

      {query.trim() === "" && !vaultEmpty && <FilterHint />}

      <ul className="results" ref={listRef} hidden={vaultEmpty}>
        {items.map((item, index) => renderRow(item, index))}
        {close.length > 0 && (
          <li className="close-heading" aria-hidden="true">
            Close matches <span className="close-note">might not be what you meant</span>
          </li>
        )}
        {close.map((item, index) => renderRow(item, items.length + index))}
        {!loaded && slow && <SkeletonRows />}
        {loaded && rows.length === 0 && !error && !vaultEmpty && <li className="empty">No matches</li>}
      </ul>
      {vaultEmpty && (
        <GettingStarted hotkeys={hotkeys}>
          <p>
            Or try it now: <Kbd>Ctrl</Kbd> <Kbd>Tab</Kbd> switches to Save.
          </p>
        </GettingStarted>
      )}

      {(error || notice) && (
        <p className={error ? "status status-error" : "status"} role="status">
          {error || notice}
        </p>
      )}

      {/* At most three keys, only those that apply; Ctrl+/ lists the rest
          (docs/SPEC.md, "Popup views"). */}
      <footer className="legend">
        {!selectedItem && close.length > 0 && <Hint keys={["↓"]} label="to pick a close match" />}
        {selectedItem && <Hint keys={["↵"]} label={enterPastes ? "Paste" : "Copy"} />}
        {selectedItem && <Hint keys={["⇧", "↵"]} label={enterPastes ? "Copy" : "Paste"} />}
        {selectedItem?.secret && revealed?.key !== selectedItem.key && (
          <Hint keys={["Ctrl", "R"]} label="Reveal" />
        )}
        <ShortcutsHint onClick={onShowShortcuts} />
      </footer>
    </section>
  );
}

/** With an empty query: how to search, and the filters, since nothing else
 * shows they exist. */
function FilterHint() {
  return (
    <p className="filter-hint">
      Words in any order: <code>stripe sec</code>, <code>pw pg</code>
      <br />
      Filter: <code>ip:</code> <code>url:</code> <code>email:</code> <code>cmd:</code> by type
      <span className="sep">·</span>
      <code>*</code> secrets
      <span className="sep">·</span>
      <code>@</code> expiring
      <span className="sep">·</span>
      <code>#name</code> alias
    </p>
  );
}

/** Placeholder rows shown while the first results load. */
function SkeletonRows() {
  return (
    <>
      {SKELETON_WIDTHS.map((width) => (
        <li key={width} className="skeleton" aria-hidden="true">
          <span className="skeleton-line" style={{ width: `${width}%` }} />
          <span className="skeleton-line short" style={{ width: `${width / 2}%` }} />
        </li>
      ))}
    </>
  );
}
