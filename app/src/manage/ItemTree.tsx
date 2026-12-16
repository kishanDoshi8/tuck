// Left pane: the filter box (same grammar and chips as the popup) and the
// vault as a tree of key segments. ↓ in the filter box moves into the tree
// and ↑ on its first row moves back; in the tree ←/→ close and open branches.
import { useEffect, useMemo, useRef, type KeyboardEvent, type RefObject } from "react";
import { typeLabel, type TreeItem } from "../shared/api";
import { ChevronIcon, ClockIcon, GearIcon, LockIcon, PlusIcon, SearchIcon } from "../shared/icons";
import { buildTree, pathId, visibleRows, type TreeNode, type TreeRow } from "./tree";

/** The fallback type; not worth a badge. */
const PLAIN_KIND = "text";

interface Props {
  items: TreeItem[];
  filters: string[];
  query: string;
  onQuery: (query: string) => void;
  error: string;
  loaded: boolean;
  selected: string | null;
  onSelect: (path: string) => void;
  open: Set<string>;
  onOpen: (path: string, open: boolean) => void;
  settingsOpen: boolean;
  onSettings: () => void;
  addOpen: boolean;
  onAdd: () => void;
  onLock: () => void;
  filterRef: RefObject<HTMLInputElement | null>;
}

export function ItemTree(props: Props) {
  const { items, query, selected, open, onSelect, onOpen } = props;
  const nodes = useMemo(() => buildTree(items), [items]);
  // While filtering, every match is shown; branches open and close again
  // when the filter is cleared.
  const filtering = query.trim() !== "";
  const rows = useMemo(() => visibleRows(nodes, open, filtering), [nodes, open, filtering]);
  const selectedIndex = rows.findIndex(
    (row) => selected !== null && pathId(row.node.path) === pathId(selected),
  );
  const treeRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    treeRef.current?.querySelector(".tree-row.selected")?.scrollIntoView({ block: "nearest" });
  }, [selected, rows]);

  function move(by: number) {
    if (rows.length === 0) return;
    const from = selectedIndex < 0 ? (by > 0 ? -1 : rows.length) : selectedIndex;
    const to = Math.min(Math.max(from + by, 0), rows.length - 1);
    onSelect(rows[to].node.path);
  }

  /** ↓ in the filter box: continue in the tree, from the selected row (while
   * filtering, the best match), or the first row if none is selected. */
  function enterTree(event: KeyboardEvent) {
    if (event.key !== "ArrowDown" || rows.length === 0) return false;
    event.preventDefault();
    if (selectedIndex < 0) move(1);
    treeRef.current?.focus();
    return true;
  }

  /** Keys in the tree. ↑ on the first row goes back up to the filter box, so
   * ↓ and ↑ move between the two without a shortcut to remember. */
  function navigate(event: KeyboardEvent): boolean {
    const current: TreeRow | undefined = rows[selectedIndex];
    if (event.key === "ArrowDown") move(1);
    else if (event.key === "ArrowUp" && selectedIndex <= 0) props.filterRef.current?.focus();
    else if (event.key === "ArrowUp") move(-1);
    else if (event.key === "Home") move(-rows.length);
    else if (event.key === "End") move(rows.length);
    else if (event.key === "ArrowRight" && current) {
      const node = current.node;
      if (node.children.length === 0) return true;
      if (!filtering && !open.has(pathId(node.path))) onOpen(node.path, true);
      else onSelect(node.children[0].path);
    } else if (event.key === "ArrowLeft" && current) {
      const node = current.node;
      if (!filtering && node.children.length > 0 && open.has(pathId(node.path))) {
        onOpen(node.path, false);
      } else if (current.depth > 0) {
        onSelect(node.path.split(".").slice(0, -1).join("."));
      }
    } else return false;
    event.preventDefault();
    return true;
  }

  const expiringOn = /(^|\s)@(\s|$)/.test(query);
  function toggleExpiring() {
    props.onQuery(
      expiringOn
        ? query.replace(/(^|\s)@(?=\s|$)/, "").trim()
        : `${query.trim()} @`.trim(),
    );
  }

  return (
    <aside className="sidebar">
      <div className="search-bar">
        <SearchIcon />
        {props.filters.map((name) => (
          <span key={name} className="filter-chip">
            {name}
          </span>
        ))}
        <input
          ref={props.filterRef}
          autoFocus
          placeholder="Filter, e.g. stripe sec or ip:"
          value={query}
          onChange={(e) => props.onQuery(e.target.value)}
          onKeyDown={(e) => {
            if (!enterTree(e) && e.key === "Escape" && query) {
              e.preventDefault();
              props.onQuery("");
            }
          }}
          spellCheck={false}
          aria-controls="vault-tree"
        />
        <button type="button" className="icon-button" onClick={props.onLock} title="Lock the vault">
          <LockIcon />
        </button>
      </div>

      <div
        id="vault-tree"
        className="tree"
        role="tree"
        aria-label="Vault items"
        tabIndex={0}
        ref={treeRef}
        onKeyDown={(e) => navigate(e)}
      >
        {rows.map(({ node, depth }) => (
          <Row
            key={node.path}
            node={node}
            depth={depth}
            isOpen={filtering || open.has(pathId(node.path))}
            isSelected={selectedIndex >= 0 && rows[selectedIndex].node === node}
            onSelect={() => onSelect(node.path)}
            onToggle={() => !filtering && onOpen(node.path, !open.has(pathId(node.path)))}
          />
        ))}
        {props.loaded && rows.length === 0 && !props.error && (
          <p className="tree-empty">
            {filtering ? "Nothing matches this filter." : "Nothing saved yet. Use Add below, or the save hotkey in any app."}
          </p>
        )}
        {props.error && <p className="tree-empty status-error">{props.error}</p>}
      </div>

      <footer className="sidebar-footer">
        <span className="count" aria-live="polite">
          {items.length} {items.length === 1 ? "item" : "items"}
        </span>
        <button
          type="button"
          className={expiringOn ? "toggle on" : "toggle"}
          onClick={toggleExpiring}
          aria-pressed={expiringOn}
          title="Show items that expire (the @ filter); expired ones are listed last"
        >
          <ClockIcon />
          Expiring
        </button>
        <button
          type="button"
          className={props.addOpen ? "toggle on" : "toggle"}
          onClick={props.onAdd}
          aria-pressed={props.addOpen}
          title="Add items one after another"
        >
          <PlusIcon />
          Add
        </button>
        <button
          type="button"
          className={props.settingsOpen ? "toggle on" : "toggle"}
          onClick={props.onSettings}
          aria-pressed={props.settingsOpen}
        >
          <GearIcon />
          Settings
        </button>
      </footer>
    </aside>
  );
}

interface RowProps {
  node: TreeNode;
  depth: number;
  isOpen: boolean;
  isSelected: boolean;
  onSelect: () => void;
  onToggle: () => void;
}

function Row({ node, depth, isOpen, isSelected, onSelect, onToggle }: RowProps) {
  const item = node.item;
  const isBranch = node.children.length > 0;
  const marked = new Set(node.highlight);
  return (
    <div
      role="treeitem"
      aria-selected={isSelected}
      aria-expanded={isBranch ? isOpen : undefined}
      className={[
        "tree-row",
        isSelected ? "selected" : "",
        item?.expired ? "expired" : "",
        item ? "" : "branch-only",
      ].join(" ")}
      style={{ paddingLeft: 8 + depth * 16 }}
      onClick={onSelect}
      onDoubleClick={onToggle}
    >
      <span
        className={isBranch ? (isOpen ? "twisty open" : "twisty") : "twisty none"}
        onClick={(e) => {
          e.stopPropagation();
          onToggle();
        }}
      >
        {isBranch && <ChevronIcon />}
      </span>
      <span className="tree-name">
        {[...node.name].map((char, i) =>
          marked.has(i) ? (
            <b key={i} className="match">
              {char}
            </b>
          ) : (
            char
          ),
        )}
      </span>
      <span className="tree-meta">
        {item?.expired && <span className="badge badge-warn">expired</span>}
        {item && item.kind !== PLAIN_KIND && <span className="badge">{typeLabel(item.kind)}</span>}
        {item?.secret && (
          <span className="secret-mark" title="Secret">
            <LockIcon />
          </span>
        )}
        {isBranch && <span className="tree-count">{node.count}</span>}
      </span>
    </div>
  );
}
