# 0011. Editing the abbreviation table

- Status: accepted
- Date: 2026-12-16

## Context

The abbreviation table (SPEC "Abbreviation table") maps short forms to the
words keys use: `pw` to `password`, `db` to `database`, `link` to `url`. Each
row also says whether those words make an item secret by name. Since 0.5.0 it
does more than search:

- **Search** ranks abbreviation matches above scattered letters, and finds
  words that letters alone miss (`link` finds `url`).
- **The secret-by-name rule** marks `postgres.local.password` secret at save,
  and masks JSON, `.env` lines and commands that name a secret inside them.
- **Close matches** ([ADR 0010](0010-close-matches.md)) treat two words in one
  row as the same word (`password` finds `mysql.local.pass`).
- **The notes nudge** offers to move a pasted secret into the vault, using the
  same rule.

The built-in rows are generic. Real vaults have their own words: `stg` and
`staging`, `prod` and `production`, `kc` for a company's single sign-on, a
team's own name for a credential (`passphrase`, `pin`) that should be secret.
SPEC has promised an editable table since v1 ("v1.x, in the management
window"), and the core is ready for it: `Abbreviations` is a value passed to
every rule, and the vault already stores a table in KDBX custom data
(`tuck.abbreviations`).

Two things in today's design need changing before users can edit it:

- **The stored table replaces the built-in one.** Once a user saves any change,
  built-in rows added in later versions never reach them, and nothing says so.
- **An unreadable stored table is an error.** `Vault::abbreviations` fails, and
  with it every search and every save. Search history (`tuck.picks`) is
  ignored when unreadable; the table must not be stricter than that.

No released version writes the table (only tests call `set_abbreviations`), so
its stored form can change without a migration.

## Decision

Users edit the table in Settings. The built-in rows stay built in and can be
turned off; the user's own rows are added to them. The vault stores only the
difference.

### What the user can change

- **Add a row:** short forms, the words they stand for, and the Secret switch.
  This is the main use: `stg` for `staging`, `prod` for `production`.
- **Edit or delete their own rows.**
- **Turn a built-in row off**, or back on. A built-in row cannot be edited in
  place; **Copy to my rows** turns it off and adds an editable copy, so what is
  built in and what is the user's stays clear.
- **Reset:** delete all own rows and turn every built-in row back on, after a
  confirmation.

### Stored form

In KDBX custom data, as now under `tuck.abbreviations`, JSON:

```json
{ "version": 1, "off": ["password"], "rows": [ { "shorts": ["stg"], "expansions": ["staging"], "secret": false } ] }
```

- `off` names built-in rows by a stable id given in `tables.rs` (the row's
  first expansion today, and never changed once released).
- `rows` are the user's rows, in their order.
- The table in use is the built-in rows not turned off, in their order, then
  the user's rows. A built-in row added in a later version is on by default,
  and Settings marks it **New** until the table is next saved.
- An unknown id in `off` is kept and ignored (a row removed in a later version,
  or a vault opened by an older one).
- A stored table that cannot be read (written by a newer version, edited by
  hand) is ignored: the built-in table is used, Settings says the stored one
  could not be read, and saving from Settings replaces it. Never an error for
  search or save.

### Rules for a row

Checked when saving the table in Settings, with the reason shown on the row:

- At least one short form and one expansion. Words are lowercase ASCII letters,
  digits, `_` and `-`, as in keys (upper case is lowered as typed), 1 to 32
  characters. An expansion with `_` names several words that must appear
  together (`api_key`, `client_id`), as built-in rows already do.
- A short form appears in **one row only**, across built-in rows that are on and
  the user's rows. Two meanings for `pw` would make ranking and highlighting
  depend on row order; a duplicate is refused with the row that has it.
- One-letter short forms are allowed (the built-in `u` is one) but Settings
  notes that they match a lot.
- At most 200 rows of the user's own. The table is read on every keystroke of
  search; this keeps it trivially fast and the stored JSON small.

### Secret switch

A row's Secret switch changes what new saves are marked as, never items already
saved: the secret flag is stored per item, and changing it stays a deliberate
act on that item (`*`, `!`, or the switch in its details). Settings says this
under the table. Turning off a secret built-in row (`password`, `secret`,
`token`, `key`) asks first, because new items named that way will be saved
unmasked unless marked with `*`.

### Where it lives in Settings

In the **Search** section, a row "Abbreviations" with a sentence ("Short forms
search understands, like `pw` for password") and an **Edit…** button that opens
the table in place of the settings page, as the master password form does:

- One line per row: short forms, the words, Secret switch. Built-in rows are
  labelled and have an on/off switch and **Copy to my rows**; the user's rows
  have Edit and Delete.
- **Add row** at the bottom; Enter moves through the fields, Ctrl+S saves the
  table, Esc asks before dropping unsaved changes (as item details do).
- A **Try a word** box: type `stg` and it shows the row that matches and the
  words it stands for, or that none does.

Changes apply when saved: search, close matches, save suggestions, the
secret-by-name rule and the notes nudge all read the new table from then on.
Like the rest of the vault, the table is saved with the next vault save, with
rolling backups, and travels with the file.

## Alternatives considered

- **Store the whole table** (today's form): simplest, but built-in rows added
  later never reach anyone who edited once, and a user cannot tell which rows
  are theirs. Rejected.
- **Edit built-in rows in place, store per-row overrides:** every built-in row
  becomes editable, at the cost of a merge rule for each field (what if a
  later version changes a row the user edited?). Turn off plus copy gives the
  same power with no merge rule.
- **Keep the table in config.json:** no unlock needed to edit it, but the rows
  describe what the vault holds (`kc` for the company's sign-on), and SPEC
  keeps anything about the data in the vault, encrypted. Rejected.
- **Learn abbreviations from picks instead of editing:** picks already learn
  which item fits which query ([ADR 0009](0009-learn-from-picks-and-consistent-keys.md)),
  but they cannot mark words secret, and they do nothing for a word never
  searched before. They complement the table; they do not replace it.
- **Import and export the table as a file:** useful for sharing a team's words,
  but not needed to edit it. Later, with import and export of items.

## Consequences

- Users can teach tuck their own words, and mark their own names for
  credentials secret, without waiting for a release. Close matches and save
  suggestions get better with every row.
- Built-in rows keep improving for everyone, edited table or not.
- A broken stored table can no longer stop search or save.
- `tuck-core`: the stored form (built-in ids, `off`, user rows) and building
  the table in use from it, row validation with reasons, and a stable id per
  built-in row in `tables.rs`. `Vault::abbreviations` stops returning an error
  for unreadable data (it reports it alongside the table instead).
- The app: commands to read the table (built-in and own rows, with ids, on/off
  and New) and to save it with validation errors per row; the Settings row and
  the table editor; browser tests for adding, duplicate refusal, turning a
  secret row off and reset.
- SPEC changes when this is accepted: "Abbreviation table" (editing, stored
  form, rules, the secret switch), "Where settings live" (unchanged in
  substance, mention the stored form), the scope table ("Editing the
  abbreviation table" moves from v1.x to its version), "Security model"
  (custom data now holds user-written words).

## Open questions

- Whether the **Try a word** box should also show which items in the vault the
  word would find. Useful, but it is search again in another place; start
  without it.
- Whether some built-in rows should be added now that real use shows gaps
  (`stg`/`staging`, `prod`/`production`, `dev`/`development`, `cfg`/`config`).
  A separate, small change to `tables.rs`; with this ADR, users who disagree
  can turn them off.

## Related

- [ADR 0003](0003-own-search-scorer.md): the abbreviation tier in ranking.
- [ADR 0009](0009-learn-from-picks-and-consistent-keys.md): picks and save
  suggestions, which use the table.
- [ADR 0010](0010-close-matches.md): the "shorter key word" rule reads the
  table.
