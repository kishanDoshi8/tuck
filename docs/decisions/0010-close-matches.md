# 0010. Close matches: never a dead end in search

- Status: proposed
- Date: 2026-12-16

## Context

Search is strict on purpose. Every word must match a key segment by prefix, an
abbreviation or scattered letters, or match an alias, a comment or a non-secret
value ([ADR 0003](0003-own-search-scorer.md), SPEC "Searching"). That keeps the
ranking predictable: what is on top is there for a reason the user can see.

The cost is the dead end. One wrong letter or one wrong word and the popup says
**No matches**, months after saving, when the user needs the value now:

- **A typo:** `postgers pw` finds nothing, although `postgres.local.password`
  is right there.
- **A word the vault spells differently:** `production` when the key says
  `prod`, `password` when it says `pass`. A query word must be the start of a
  key word, so the longer word never matches the shorter one.
- **One word too many:** `stripe sec prod` when only `stripe.test.secret_key`
  and `stripe.live.secret_key` exist. Two of three words fit; the third kills
  every result.
- **Dots in the wrong order:** `pw.postgres`. Dots keep order (spaces do not),
  so the query matches nothing.

ADR 0009 made search learn from picks and steer new keys towards existing
words, which makes these rarer. It does not help the first time, and it cannot
fix keys saved before. It deliberately left looser matching out of the main
results ("mixes weak matches with good ones") and named this ADR for it.

## Decision

When the main results are few, show a separate **Close matches** section
under them, found by looser rules, clearly marked as possibly off, and never
selected on its own.

### When the section shows

- The query has at least **three** characters of text terms (filters do not
  count). Fewer letters loosely match almost anything.
- The main results, including learned items (ADR 0009), number **fewer than
  three**. With enough good results the section would only add noise.
- At least one close match exists that is not already a main result.

With no main results, the section replaces **No matches**. Filters (`ip:`,
`*`, `@`, `#alias`) apply to close matches exactly as they do to main results:
the looseness is only in the text.

### Looser rules

An item is a close match when every term matches it under the main rules or
one of these, and at least one term needed one:

1. **One typo per word:** a word within one edit of a word of a key segment or
   an alias (two edits for words longer than five letters), as a whole word or
   as its start: `postgers` → `postgres`, `pasword` → `password`. Words under
   three letters are never loosened (`qa` and `ca` are different things). Uses
   the same edit distance as the save box's suggestions (`tuck_core::suggest`).
2. **The key's word is shorter:** a key word of at least three letters that the
   query word starts with: `production` → `prod`, `password` → `pass`. Also
   through the abbreviation table, in both directions.
3. **One word left over:** with three or more words, all but one match. The
   unmatched word is shown as such ("no match for *prod*"). With two words this
   rule does not apply: one word alone is too weak.
4. **Dots in any order:** a dotted term (`pw.postgres`) is tried as if its
   parts were separate words.

Close matches look only at keys and aliases. Comments and non-secret values
already match by substring under the main rules, and loosening them further
finds mostly noise. Secret values are never searched, as always.

### Ranking and limits

At most **five** close matches, ordered by:

1. how many words needed a looser rule (fewer first), then which rule (dots
   in any order, then a shorter key word, then a typo, then a word left over);
2. the main ranking's tie-breaks: fewer skipped segments, frecency, then
   alphabetical.

Picks (ADR 0009) do not reorder close matches. An item a pick applies to is
already a main result.

### What the popup shows

- A thin heading, **Close matches**, with a short note: "might not be what you
  meant".
- Rows look like main results but dimmer. Letters that matched are bold as
  usual; a loosened word is underlined where it matched (`post`**`gres`**
  underlined for `postgers`), so the reason is visible.
- A row matched with a word left over says which word: "no match for *prod*".
- Keys are always shown in full, so `stripe.test` and `stripe.live` stay
  distinguishable.

### Never chosen silently

- When main results exist, the first main result is selected, as today.
  ↓ moves past the last main result into the close matches.
- When there are only close matches, **nothing is selected**. Enter does
  nothing and the legend says "↓ to pick a close match". One ↓ selects the
  first. A value is never copied or pasted from a guess the user did not
  choose.
- Clicking a close match uses it, as clicking any row does.

### Learning from it

Using a close match records a pick (ADR 0009). Next time, the same query finds
that item among the main results, marked "picked for …". So a typo or a
different word costs one extra key press once, not every time.

## Alternatives considered

- **Loosen the main results instead:** finds more, but a typo-match can then
  outrank an exact one by recency or frecency, and the user cannot tell good
  matches from guesses. ADR 0009 rejected this for the same reason.
- **"Did you mean …?" (rewrite the query):** one suggested query instead of a
  list. Fails with several words (which word to fix?) and hides the item
  behind another step.
- **Always show close matches:** a second list on every search is noise when
  the main results already have the answer, and slower to scan.
- **A general fuzzy matcher** (the approach ADR 0003 decided against): scores
  everything on one scale, with the same mixing problem as loosening the main
  results.
- **A local model or embeddings:** finds meaning, not just spelling, but needs
  a model, gives different results over time and is hard to explain. Stays an
  opt-in "Later" idea.
- **Synonym groups** (`prod = production`): precise, but written by hand. The
  "shorter key word" rule and the abbreviation table cover the common cases,
  and picks learn the rest.

## Consequences

- No query that is close to an item ends in "No matches". The popup shows
  something useful and says plainly that it is a guess.
- Main results do not change: same rules, same ranking, same first row. Users
  who type exact queries never see the section.
- A guess is never copied or pasted without the user choosing it, so a wrong
  environment's secret cannot be pasted by accident.
- Search does more work when main results are few: edit distances over key
  and alias words. With vaults of hundreds to a few thousand items this is
  well under a millisecond per keystroke; it runs only when the section can
  show.
- `tuck-core` gains the close-match rules and ranking (pure, unit-tested,
  sharing the edit distance with `suggest`). Search results gain a section
  marker per row and, for a left-over word, which one. The popup gains the
  section heading, dimmer rows, the empty-selection state and its legend line.
- The management window's filter is unchanged: the tree shows what the text
  matches, and a guess there would hide that.
- SPEC changes when this is accepted: "Searching" (a "Close matches" part:
  when, rules, ranking, display), "Popup views" (selection and legend with
  only close matches), and the example queries in README.

## Open questions

- Thresholds: fewer than three main results, at least three characters, at
  most five close matches. To be tuned in daily use; they are constants, not
  settings.
- Whether a left-over word should be allowed for two-word queries when one
  word is long (say, six letters or more). Left out for now.

## Related

- [ADR 0003](0003-own-search-scorer.md): the main ranking stays as it is.
- [ADR 0009](0009-learn-from-picks-and-consistent-keys.md): picks turn a close
  match into a main result next time; save-time suggestions keep new keys from
  needing close matches at all.
