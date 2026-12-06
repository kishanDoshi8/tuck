# 0003. Score search results with our own small function, not `nucleo`

- Status: accepted
- Date: 2026-12-06

## Context

The spec planned to use the `nucleo` crate for fuzzy scoring within the ranking tiers
(exact, prefix, abbreviation, subsequence, alias or note, value). Keys are short and
dotted, and the tiers already decide most of the order. What is left inside a tier is
a few structural questions: how many key segments the query skipped, whether matches
start at a segment, and how scattered the matched letters are.

## Decision

Rank with a small scorer in `tuck-core/src/search.rs`: the tier first, then a penalty
made of skipped segments, matches not at a segment start, and gaps between matched
letters, then expiry (with `@`), recency and name. No new dependency.

## Alternatives considered

- **`nucleo`:** a fast, well-tested fuzzy matcher (used by the Helix editor). It scores
  one flat string; it knows nothing about our segments, the abbreviation table or the
  tiers, so we would still write the segment logic and only use it for the last
  tie-break. Another dependency to review for a small gain.
- **No scoring inside tiers** (recency only): simplest, but `postgres.pw` would not
  prefer `postgres.password` over `postgres.local.password`.

## Consequences

- The scoring rules are in one file, tested, and easy to change as real use shows
  what feels right.
- Searching scans every item on each keystroke. That is fine for thousands of items
  (try `tuck-cli vault seed`); if it ever is not, `nucleo` or an index can be
  reconsidered.
