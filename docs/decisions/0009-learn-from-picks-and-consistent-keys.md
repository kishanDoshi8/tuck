# 0009. Learn from picks in search; suggest consistent keys when saving

- Status: accepted
- Date: 2026-12-16

## Context

Search finds an item only through words its key, aliases, comment or value
contain. Skipped segments, prefixes, subsequences and the abbreviation table
forgive a lot, but they still need the words that were used when saving. In
daily use the hard part is not the field (`password`, `token`) but the other
segments: was it `pg` or `postgres`, `prod` or `production`, `gh.work` or
`github.work`?

Two things make this worse over time:

- **Search does not adapt.** Recency only breaks ties, and nothing remembers
  that `db` has meant `postgres.local.password` the last twenty times.
- **Nothing keeps keys consistent.** The save box suggests existing parents
  while their prefix is typed, but `postgres.production.pass` next to
  `postgres.prod.password` is saved without a word. Each spelling saved makes
  the vault harder to search.

These attack the same problem from both ends: search learns the words the user
actually types, and saving steers new keys towards the words already in the
vault. Neither changes what a key is ([ADR 0006](0006-aliases-not-tags.md) keeps
keys and aliases as they are), and neither needs a model or network access.

## Decision

### 1. Learn from picks

**What is recorded.** Using an item from a search result (Enter, Shift+Enter,
Ctrl+Enter) records a *pick*: the query's text terms and the item. Filters
(`ip:`, `*`, `@`, `#alias`) are not part of it; they apply as always. An empty
query records nothing (recent use already covers it), and neither does using
an item from anywhere but the search results.

**Normalized query.** Lowercase, terms split on spaces, terms sorted, so
`Stripe sec` and `sec stripe` are one query. Dots stay inside terms
(`stripe.sec` is one term).

**Stored per pick:** the normalized query, the item's KDBX entry UUID (so a
rename keeps it), a count and the time of the last pick.

**Where:** in the vault, as one JSON value in the database's custom data
(`tuck.picks`), next to the abbreviation table. Queries reveal what is in the
vault, so they are encrypted with it; they never go to config.json or the log.
Other KeePass apps keep custom data they do not know. Picks are written with
the next usage save (SPEC, "Clipboard rules for every copy": deferred, batched,
no extra key derivation and no backup rotation).

**Limits:**
- At most 500 picks; the least recently picked is dropped first.
- A pick's weight halves every 30 days without a new pick, so old habits fade.
- Deleting an item drops its picks.
- Settings gets "Forget search history", which drops them all.

**Which picks apply.** A pick applies to the current query when every term of
the current query is a prefix of a different term of the pick's query, and the
current query has at least two characters. So `pg` uses the picks made for
`pg` and `pgpw`, but not those made for `p`. A longer stored query gives a
smaller boost: the boost is scaled by the share of the pick's query typed so
far.

**Ranking.** The list starts with an exact key match, if there is one; typing a
whole key always wins. Next come items with picks that apply, strongest first,
each with a small marker that says why ("picked for *pg* before"). Then the
other results, ordered as today. One change there: frecency (KDBX usage count
weighted by last use) replaces plain recency as the tie-break after tier and
penalty. The tier rules and the "fewer skipped segments first" rule stay as
they are, so results stay predictable.

**An item a pick brings in.** A pick can point to an item whose text no longer
matches the query. That happens with an item picked from close matches (see
"Related"), or with a query that only ever matched an alias since removed. The
pick is still evidence, so the item shows among the learned results, with the
same marker. Filters still remove it.

**Nothing is chosen silently.** Learning only reorders. Both `stripe.test` and
`stripe.live` still show when both match, with their keys in full, and the
first row is selected as it is today.

### 2. Consistent keys when saving

All of this is in `tuck-core` as pure functions over the existing keys, the
abbreviation table and the detected type. The save box, Quick add and the
note's "move to vault" key field show the results.

**Segment suggestions.** When a segment of the key being typed is complete
(followed by `.`, or when Tab or Enter is pressed), and it is not a segment
the vault already uses in that place, the suggestion list offers the closest
segments that are used there. "In that place" means:
- the **topic** (first segment): first segments of other keys;
- a **middle segment**: children of the same parent first, then segments at
  the same depth under other topics (`prod` under `aws` suggests `prod` for
  `stripe.production`);
- the **field** (last segment): last segments of other keys, and the names in
  the abbreviation table.

**What "close" means:**
- the same abbreviation-table entry (`pass` and `password`);
- one is a prefix of the other, at least three characters (`prod` and
  `production`);
- edit distance at most 1 for segments up to five characters, 2 for longer
  ones (`pasword`);
- the same words in another order (`key_secret` and `secret_key`).

Each suggestion shows how often the vault uses it ("`production` · 12 items").
↑/↓ and → take it, as with parent suggestions today. **Enter saves the key as
typed**: suggestions never block a save and never change a key on their own.

**Field suggestions.** After a parent and a `.`, the list suggests field
names, best first:
1. fields that **sibling parents have and this one lacks**: with
   `acme.prod.{client_id, client_secret, token_url}` and
   `acme.staging.client_id`, typing `acme.staging.` suggests `client_secret`
   and `token_url`. If the value is a secret, secret-sounding names come first.
2. fields **typical for the detected type** (built-in table in `tables.rs`):
   URL → `url`; email → `email`; IP or host:port → `host`; JWT or token →
   `token`; connection string → `url`; secret text → `password`, `secret`.

**Topic hint for a new key.** A first segment no key uses yet, with a close
existing topic, gets one line in the suggestion list: "New topic. You have
`postgres` (8 items)." It does not block anything.

## Alternatives considered

- **Synonym groups for every segment** (`pg = postgres`, `prod = production`):
  fixes words across all items at once and stays a candidate (the planned
  editable abbreviation table could hold them). But it must be written by hand.
  Picks learn the same thing from use, and save-time suggestions stop new
  synonyms appearing in the first place.
- **Out-of-order and typo matching in the main results:** finds more, but mixes
  weak matches with good ones and makes ranking harder to predict. It belongs
  in a clearly separate "close matches" section instead (see "Related").
- **Rewriting keys automatically** (normalizing `pass` to `password` on save):
  surprising, and wrong for keys that follow another tool's names on purpose.
- **A local model to name and find items:** stays an opt-in "Later" item. This
  ADR needs no model and gives the same results every time.
- **Storing picks in config.json:** simpler, but queries reveal what the vault
  holds, and config.json is not encrypted.

## Consequences

- The more tuck is used, the less exact the queries have to be. A habit can
  also put the wrong environment first (`stripe.test` picked often, `stripe.live`
  needed today). The marker and the full key on each row keep that visible.
- The vault grows by a small JSON value (500 picks, roughly 50 kB at most) and
  changes a little more often. Picks are saved with usage, so there are no
  extra key derivations and no backup churn.
- New keys follow the existing names more closely, which makes every later
  search easier. Keys already saved inconsistently stay as they are; a segment
  rename across items belongs with the planned bulk edits.
- `tuck-core` gains the picks model, the segment and field suggesters, and a
  type-to-field table in `tables.rs`. All of it is pure and unit-tested, and
  the save box needs only a new kind of row in its existing suggestion list.
- SPEC changes when this is accepted: "Searching" (ranking, picks), "Saving"
  (suggestions), "Data model" (picks in the vault), "Security model" (search
  history is stored, encrypted), "Clipboard rules" (picks saved with usage),
  and Settings ("Forget search history").

## Related

- **Search with spaces first.** Spaces already mean "these words, in any order"
  (`stripe sec`, `sec stripe`); dots mean "these segments, in this order". Hints,
  docs and examples will lead with spaces; dots stay for precise queries.
  Learning works the same for both.
- **Close matches, never a dead end** ([ADR 0010](0010-close-matches.md)). When the main results are
  few or none, a section below them lists items found by looser rules:
  segments out of order, one typo, a synonym. They are labeled as possibly far
  off, shown dimmer, and never selected on their own. Picking one records a
  pick, so the next time the same query finds that item among the main results.
