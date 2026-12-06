// Keyboard hints for the legend and result rows.

export function Kbd({ children }: { children: string }) {
  return <kbd className="kbd">{children}</kbd>;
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
