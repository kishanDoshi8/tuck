// Keyboard hints for the legend and result rows.

export function Kbd({ children }: { children: string }) {
  return <kbd className="kbd">{children}</kbd>;
}

/**
 * The legend's last hint, Ctrl+/ for the shortcut list. A button too, so
 * the list can be found with the mouse.
 */
export function ShortcutsHint({ onClick }: { onClick: () => void }) {
  return (
    <button
      type="button"
      className="legend-right hint-button"
      // Keep keyboard focus in the view's text field.
      onMouseDown={(event) => event.preventDefault()}
      onClick={onClick}
    >
      <Hint keys={["Ctrl", "/"]} label="Shortcuts" />
    </button>
  );
}

/** A key hint: one or more keys followed by what they do. */
export function Hint({ keys, label }: { keys: string[]; label: string }) {
  return (
    <span className="hint-item">
      {keys.map((key) => (
        <Kbd key={key}>{key}</Kbd>
      ))}
      <span className="hint-label">{label}</span>
    </span>
  );
}
