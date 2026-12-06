// A dotted key with the characters the query matched in bold, so the user
// can see why a result is listed. Positions come from tuck-core's
// search::match_positions, one list per segment.

interface Props {
  keyText: string;
  highlights: number[][];
}

export function HighlightedKey({ keyText, highlights }: Props) {
  const segments = keyText.split(".");
  return (
    <span className="key">
      {segments.map((segment, index) => {
        const marked = new Set(highlights[index] ?? []);
        return (
          <span key={index}>
            {index > 0 && <span className="key-dot">.</span>}
            {[...segment].map((char, position) =>
              marked.has(position) ? (
                <b key={position} className="match">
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
