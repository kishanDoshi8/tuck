# 0006. Aliases, typed with `#`, instead of separate tags

- Status: accepted
- Date: 2026-12-13

## Context

The spec reserved `#tag` in the save box and planned tags with a `#tags` filter
for 0.4.0. Items already have aliases: extra names that free-text search
matches. Comparing the two showed they overlap almost completely:

- An alias that several items share already groups them: typing `billing`
  lists every item with that alias, across topics.
- A tag only helps if you remember it exactly, and then `#billing` is one more
  name to recall. tuck's rule is that search works when you have forgotten your
  own names, which fuzzy free text over aliases already does.
- Keys group by topic and context already, so a cross-cutting label is rarely
  needed.
- Two concepts would cost every user: two fields to fill, and the question
  "alias or tag?" each time.

What aliases lacked was a quick way to add them: only the management window
could, so in practice nobody did.

## Decision

No tags. `#name` after the key in the save box adds an alias (repeatable, any
order with `@`). In search, `#name` is an optional filter that keeps items with
an alias starting with `name`. Aliases stay in the `tuck.aliases` field; nothing
moves.

## Alternatives considered

- **Tags as a second field:** more to learn and fill in for little gain, see
  above.
- **Store aliases in the native KDBX Tags field** (which KeePassXC shows): would
  show them as tags in other KeePass apps, but means migrating `tuck.aliases`
  and tying tuck's meaning to another app's feature. Not worth it now.
- **`#name` as an exact match in search:** stricter, but the list would stay
  empty until the whole name is typed. A prefix narrows while typing.

## Consequences

- Saving an alias takes a few keystrokes, so aliases may actually get used.
- `#` aliases must be shaped like keys (no spaces); aliases with spaces are
  still typed in the management window.
- Showing every item with a given alias in the management window (clicking an
  alias) can come later without new data.
- A search for a value starting with `#` (such as a colour, `#a0b0c0`) is now an
  alias filter; type it without the `#` to search values.
