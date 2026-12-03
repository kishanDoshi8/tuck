# Specification

> Placeholder. Paste the full spec here.
>
> Rule: when a design decision changes, update this file in the same commit, and add an
> ADR in [decisions/](decisions/) if the decision is significant.

## Open decisions referenced from the code

These are questions the stubs in `crates/tuck-core` point to. Answer them here.

- **Keys** (`key.rs`): allowed characters, case sensitivity, max segments and length.
- **Save input** (`parse.rs`): where modifiers may appear, their order, expiry units.
- **Detection** (`detect.rs`): which kinds exist and the precedence when several match.
- **Search** (`search.rs`): segment matching rules, ranking, type filters, abbreviations.
- **Storage** (`store.rs`): mapping of keys to KeePass groups/entries, where kind and
  expiry are stored, unlock and lock behaviour.
