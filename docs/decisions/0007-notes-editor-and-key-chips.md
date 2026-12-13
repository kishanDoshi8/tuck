# 0007. Notes on CodeMirror 6; vault keys written as `[[key]]`

- Status: accepted
- Date: 2026-12-13

## Context

Notes are plain Markdown files outside the vault ([ADR 0005](0005-plaintext-notes.md)).
For 0.4.0 they get two things a plain text field cannot show: vault keys as chips
(inserted the way a person is mentioned in a chat, removed with two Backspaces) and
optional live Markdown (lists, checkboxes, headings formatted as they are typed).
Both must leave the files readable in any other editor.

## Decision

- **Editor:** CodeMirror 6 (`@codemirror/state`, `view`, `commands`). Its document is
  the file's text, unchanged; chips and formatting are decorations drawn over that
  text. The formatting handles a few line kinds (headings, quotes, rules, list
  items, checkboxes, code fences, bold, italic and inline code) with patterns,
  line by line, so `@codemirror/lang-markdown` and its parser are not needed.
  Marks are hidden with replace decorations: line marks always (the cursor
  steps over them as one, and is kept out of them), inline marks unless the
  cursor is next to them. The text underneath never changes, so turning the
  formatting off, or opening the file elsewhere, shows the Markdown as typed.
  Only the plain editing keys and the Markdown helpers are bound; the notes view
  sees every key first, and the popup keeps its own (Esc, Ctrl+/).
- **Chips in the file:** `[[postgres.local.password]]`. A chip is the key in double
  brackets, nothing else. Typing `@` at the start of a word, or `[[`, opens the key
  list; the inserted text is always the bracket form. The pointer written before
  chips, `→ vault: key`, is shown as a chip and never rewritten.
- **The key list** is a small list in the notes view fed by the existing `search`
  command, not CodeMirror's autocomplete package: one less dependency, and the
  ranking is the same as the search box.

## Alternatives considered

- **Keep the text field:** no dependency, but keys could only be coloured, not shown
  as chips, and no formatting is possible.
- **A rich-text editor (ProseMirror, Lexical and the like):** hides Markdown fully,
  but converts the file to its own document and back, which can reformat notes.
  Larger, too.
- **`@key` in the file:** reads more naturally elsewhere, but `@` also starts other
  things (`@scope/package`, handles). Only a key that exists in the vault could be a
  chip, which is unknown while the vault is locked, and notes open without unlocking.
  The brackets are unambiguous and work locked.

## Consequences

- The frontend bundle grows by about 85 kB gzipped; it loads once at startup.
- Chips need no vault access to show; a chip for a missing key looks the same and
  says so when clicked.
- Other editors show `[[key]]`. Some note apps read double brackets as a link to a
  note of that name, which is harmless.
- Clicking a chip copies through Rust, as Search does, so secret values still never
  reach the web view.
