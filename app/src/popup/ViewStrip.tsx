import type { Mode } from "../shared/api";
import { Kbd } from "../shared/Kbd";
import { VIEWS } from "./views";

/**
 * The names of the popup's views across the top: shows which one is open and
 * switches on click. Ctrl+Tab does the same from the keyboard.
 */
export function ViewStrip({ current, onPick }: { current: Mode; onPick: (view: Mode) => void }) {
  return (
    <nav className="view-strip" aria-label="Views">
      {VIEWS.map((view) => (
        <button
          key={view.id}
          type="button"
          className={view.id === current ? "view-tab active" : "view-tab"}
          aria-current={view.id === current ? "page" : undefined}
          // Keep keyboard focus in the view's text field.
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => onPick(view.id)}
        >
          {view.label}
        </button>
      ))}
      <span className="view-strip-hint" aria-hidden="true">
        <Kbd>Ctrl</Kbd>
        <Kbd>Tab</Kbd>
        <span className="view-strip-label">switch</span>
      </span>
    </nav>
  );
}
