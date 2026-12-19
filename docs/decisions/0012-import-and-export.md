# 0012. Import and export by branch

- Status: proposed
- Date: 2026-12-17

## Context

A vault fills one quick save at a time. That is right for the value found in a
chat today, but wrong for the two moments that decide whether someone keeps
using tuck:

- **Starting:** a project's `.env` file holds ten values at once. Saving them one
  by one is the chore tuck promises to remove.
- **Using them together:** an app needs `acme.staging.*` as a `.env` file or a
  JSON config. Today that means copying each value and pasting it into an
  editor: ten copies, ten clipboard clears.

Issue #17 asks for import and export of `.env`, CSV and API client
environments. The maintainer's idea for export is **per parent segment, with a
format option**: select `acme.staging`, export as `KEY=value`, JSON, and so on.

That idea fits the key model well. A branch already means "one service in one
environment" (`acme.staging`, `stripe.test`), which is exactly what a `.env`
file or a config file holds. The questions it leaves open are how keys become
variable names, what happens to secrets once they are in a plain file, and what
the reverse direction looks like.

Constraints from the project rules:

- The web frontend never receives secret values, except through reveal and the
  save box. A bulk import or export must not become a third way.
- Copying and writing values happen in Rust.
- No network code.

## Decision

Export and import work on a **branch**, from the branch overview in the
management window. Rust reads and writes the values; the window sees keys,
types and previews, as it does today.

### Export

**Branch overview, Export…** opens a short form:

- **Format:**
  - **`.env` lines:** `DB_PASSWORD=…`. The name is the key below the branch,
    segments joined with `_` and upper-cased, `-` becoming `_`
    (`acme.staging.auth.client-id` from `acme.staging` gives
    `AUTH_CLIENT_ID`). Values that need it are double-quoted, with `\n`, `"` and
    `\` escaped, so multi-line values (a PEM key) survive. An item's comment is
    written as a `#` line above it.
  - **JSON:** nested by segment below the branch
    (`{"auth": {"client_id": "…"}}`), values as strings. This matches config
    files such as `appsettings.json`.
  - **CSV:** one row per item with `key,value,type,secret,expires,aliases,comment`
    (the key relative to the branch). The lossless format, and the one import
    reads back.
- **Which items:** every item at or below the branch, as the overview lists
  them. A checkbox **Leave out expired items** (on by default: an expired token
  in a config file fails later and less clearly).
- **Where:** **Save as file…** (a save dialog; `acme-staging.env` suggested) or
  **Copy** (one clipboard copy of the whole text, kept out of clipboard history
  and cleared after the clear time, like any copy). Copy covers the common case
  of pasting into an editor without leaving a plain file behind.

**Before anything is written**, the form shows what will be in it: the names
or keys it produces, how many values are secret, how many are left out. Two
cases stop the export with the rows named:

- **Name clashes:** two keys that give one `.env` name (`auth.token` and
  `auth_token` both give `AUTH_TOKEN`). The user renames one.
- **Item and branch at once** in JSON: `acme.staging.db` and
  `acme.staging.db.port` cannot both be in nested JSON. `.env` and CSV have no
  such problem, and the form says so.

**Secrets in a plain file.** An export with secret values asks for the master
password again (or Windows Hello, where the unlock preset uses it) right before
writing, and says plainly: "N secrets will be written unencrypted to the file
you choose." Reveal shows one value for 10 seconds; an export writes them all
for good, so it gets a stronger check than reveal. An export without secrets
asks nothing.

**No whole-vault plain export.** The branch must be a real branch; the root is
not offered. The vault file itself is the portable copy: other KeePass apps
open it, and can export from there. A plain dump of everything is the one file
an attacker wants, and nobody needs it for daily work.

### Import

**Branch overview, Import here…** (and **Import…** under the tree, into a
branch the user types) reads `.env` lines, JSON or tuck's CSV:

- **Source:** **From file…** (an open dialog) or **From clipboard**. Rust reads
  either; the text never goes to the window.
- **Keys:** `.env` names are lowercased under the target branch
  (`DB_PASSWORD` into `acme.staging` gives `acme.staging.db_password`). JSON
  nests become segments; arrays stay whole values, as SPEC plans for structured
  values. CSV keys are relative to the target branch. Names that are not valid
  key segments are fixed where it is obvious (spaces and dots to `_`) and listed
  otherwise.
- **Preview** before anything is saved: one row per item with the key, the
  detected type, secret or not (the secret-by-name rule and type detection, as
  in the save box), a one-line preview for non-secrets and dots for secrets,
  and **new** or **exists**. For existing keys one choice for all: **Skip** (the
  default) or **Replace** (the old value stays in the item's history).
- **Import** saves once. A bar then offers **Undo**, the same one-step undo as
  delete: it puts the vault back as it was before the import.
- Comments, aliases, expiry and the secret flag come from CSV when present; for
  `.env` and JSON they follow the save box rules.

### File dialogs

Export to file, import from file and issue #8 (choosing or moving the vault
file and notes folder) all need the Windows file dialogs. They are built once,
for all three: #8 added them (`platform/dialog.rs`, open dialogs for a file or
a folder); export adds a save dialog next to them.

## Alternatives considered

- **Export the whole vault** (or any selection across branches): flexible, but
  the result rarely fits a single app's config, and it is the plain dump the
  decision above avoids. Selecting a branch covers real use.
- **Variable names with the branch prefix** (`ACME_STAGING_DB_PASSWORD`): unique
  across exports, but nobody's app reads those names. The branch is the
  context; the names below it are what the app expects. A prefix option can
  come later if asked for.
- **Flat JSON with dotted keys** (`{"auth.client_id": …}`): never clashes, but
  few config loaders read it. Nested JSON with the clash check serves the usual
  case.
- **Show the export text in the window to copy:** simple, but sends every
  secret to the web view, which the security rules forbid. Copy happens in
  Rust instead.
- **Import by pasting into a text box in the window:** the same problem in the
  other direction. From clipboard is read in Rust.
- **More formats now** (YAML, shell `export` lines, API client environment
  files): each is small once the first three exist. Wait for requests; see open
  questions.

## Consequences

- A project's `.env` file goes into the vault in one step, under the right
  branch, with secrets marked; and comes back out as a file or one paste.
- Secret values reach a plain file only after a fresh password or Hello check,
  with the count shown. The clipboard path keeps the usual hygiene.
- `tuck-core` gains the format writers and readers (pure: items in, text out,
  text in, items out), the name mapping with clash detection, and the import
  plan (new, exists, invalid), all unit-tested. `store` gains a bulk save with
  one-step undo, reusing the delete undo.
- The app gains export and import commands that read and write files and the
  clipboard, a re-authentication step before a secret export, the Windows file
  dialogs (shared with #8), and the Export and Import forms in the branch
  overview. Browser tests cover the forms; Rust tests the formats.
- SPEC changes when this is accepted: a new "Import and export" part, the
  branch overview, the security model (exports are plain files), and the scope
  table.

## Open questions

- **File dialogs:** settled by #8: the Windows dialogs through the `windows`
  crate (already a dependency; COM calls in `platform/`), so no new dependency.
  `tauri-plugin-dialog` stays the alternative if they grow hard to maintain.
- **API client environment files** (issue #17): a known JSON shape with
  `secret` marked per value. Worth adding as a fourth format once the first
  three exist, if people ask. User-facing text would describe it by kind, not
  by product name.
- **CSV from password managers:** reading the common `name, url, username,
  password, notes` columns into `<name>.url`, `<name>.username`,
  `<name>.password` would help people moving over. Later, with its own preview
  rules.
- Whether **Copy** in export should be limited in size (a branch of 200 items
  as one clipboard text). Probably not; noted for testing.

## Related

- [ADR 0001](0001-use-kdbx.md): the vault file is the full, portable copy.
- [ADR 0006](0006-aliases-not-tags.md): aliases, carried by CSV.
- [ADR 0011](0011-editable-abbreviation-table.md): the secret-by-name rule used
  by import.
- Issues #17 (import and export) and #8 (file and folder pickers).
