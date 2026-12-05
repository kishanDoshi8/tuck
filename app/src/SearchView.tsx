import { useEffect, useState, type KeyboardEvent } from "react";
import { copy, errorText, lock, search, type ItemSummary } from "./api";

interface Props {
  onLocked: () => void;
}

export function SearchView({ onLocked }: Props) {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<ItemSummary[]>([]);
  const [selected, setSelected] = useState(0);
  const [error, setError] = useState("");

  useEffect(() => {
    // Ignore results of a query the user has already typed past.
    let current = true;
    search(query).then(
      (found) => {
        if (current) {
          setItems(found);
          setSelected(0);
          setError("");
        }
      },
      (e) => {
        if (current) setError(errorText(e));
      },
    );
    return () => {
      current = false;
    };
  }, [query]);

  async function copyItem(index: number) {
    const item = items[index];
    if (!item) return;
    try {
      await copy(item.key);
    } catch (e) {
      setError(errorText(e));
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setSelected((i) => Math.min(i + 1, items.length - 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setSelected((i) => Math.max(i - 1, 0));
    } else if (event.key === "Enter") {
      event.preventDefault();
      void copyItem(selected);
    }
  }

  async function onLock() {
    await lock();
    onLocked();
  }

  return (
    <section className="search">
      <div className="search-bar">
        <input
          autoFocus
          placeholder="Search, e.g. stripe.sec or pg.pw"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
          spellCheck={false}
        />
        <button type="button" onClick={onLock} title="Lock the vault">
          Lock
        </button>
      </div>
      {error && <p className="error">{error}</p>}
      <ul className="results">
        {items.map((item, index) => (
          <li
            key={item.key}
            className={index === selected ? "selected" : undefined}
            onMouseEnter={() => setSelected(index)}
            onClick={() => void copyItem(index)}
          >
            <span className="key">{item.key}</span>
            <span className="meta">
              {item.expired && <span className="expired">expired</span>}
              {item.secret && <span title="secret">•••</span>}
              <span>{item.kind}</span>
            </span>
          </li>
        ))}
        {items.length === 0 && !error && (
          <li className="empty">{query ? "No matches" : "The vault is empty"}</li>
        )}
      </ul>
    </section>
  );
}
