// A dotted key with the characters the query matched in bold, so the user
// can see why a result is listed. Positions come from tuck-core's
// search::match_positions, one list per segment. A close match also
// underlines what a looser rule matched (a typo, a longer word), so the
// reason it is listed is visible.

interface Props {
  keyText: string;
  highlights: number[][];
  /** Positions matched by a looser rule, underlined; per segment. */
  loose?: number[][];
}

export function HighlightedKey({ keyText, highlights, loose }: Props) {
  const segments = keyText.split(".");
  return (
    <span className="key">
      {segments.map((segment, index) => {
        const marked = new Set(highlights[index] ?? []);
        const underlined = new Set(loose?.[index] ?? []);
        return (
          <span key={index}>
            {index > 0 && <span className="key-dot">.</span>}
            {[...segment].map((char, position) =>
              marked.has(position) ? (
                <b key={position} className={underlined.has(position) ? "match loose" : "match"}>
                  {char}
                </b>
              ) : (
                char
              ),
            )}
          </span>
        );
      })}
    </span>
  );
}
