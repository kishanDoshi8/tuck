import { useEffect, useRef } from "react";
import type { Mode } from "../shared/api";
import { Hint, Kbd } from "../shared/Kbd";
import { SHARED_SHORTCUTS, VIEW_SHORTCUTS, VIEWS, searchShortcuts, type ShortcutRow } from "./views";

interface Props {
  view: Mode;
  /** The global hotkeys from config.json, which can be changed in Settings. */
  hotkeys: Record<Mode, string>;
  /** Enter pastes and Shift+Enter copies in Search (the enter_pastes setting). */
  enterPastes: boolean;
}

/**
 * Every shortcut of the current view and of all views, shown in place of the
 * view by Ctrl+/ (docs/SPEC.md, "Popup views"). The legends stay short
 * because this list has the rest.
 */
export function ShortcutList({ view, hotkeys, enterPastes }: Props) {
  const listRef = useRef<HTMLElement>(null);
  const label = VIEWS.find((v) => v.id === view)?.label ?? "";

  // Focus leaves the view's text field, so typing cannot change it unseen.
  useEffect(() => listRef.current?.focus(), []);

  return (
    <section className="palette shortcut-list" ref={listRef} tabIndex={-1} aria-label="Shortcuts">
      <div className="shortcut-groups">
        <ShortcutGroup title={label} rows={view === "find" ? searchShortcuts(enterPastes) : VIEW_SHORTCUTS[view]} />
        <div>
          <ShortcutGroup title="All views" rows={SHARED_SHORTCUTS} />
          <ShortcutGroup
            title="Hotkeys, anywhere in Windows"
            rows={VIEWS.map((v) => ({ keys: hotkeys[v.id].split("+"), label: `Open ${v.label}` }))}
          />
        </div>
      </div>
      <footer className="legend">
        <Hint keys={["Esc"]} label="Back" />
      </footer>
    </section>
  );
}

function ShortcutGroup({ title, rows }: { title: string; rows: ShortcutRow[] }) {
  return (
    <div className="shortcut-group">
      <h2>{title}</h2>
      <dl>
        {rows.map((row) => (
          <div key={row.label} className="shortcut-row">
            <dt>
              {row.keys.map((key) => (
                <Kbd key={key}>{key}</Kbd>
              ))}
            </dt>
            <dd>{row.label}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
