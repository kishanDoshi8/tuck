# 0014. Images in notes are files in the notes folder, shown only from there

- Status: accepted
- Date: 2026-12-31

## Context

Developers paste screenshots into their rough notes: an error dialog, a
console, a diagram from a call. Notes are plain Markdown files outside the
vault ([ADR 0005](0005-plaintext-notes.md)), drawn by CodeMirror over the
unchanged text ([ADR 0007](0007-notes-editor-and-key-chips.md)). An image
has to live somewhere, and the page has to show it without breaking two
rules: no network code, and the files stay readable in other editors.

## Decision

- A pasted image (the clipboard has an image and no text) is saved as a file
  in `notes/attachments`, named from the time (`2026-12-31-101500.png`), and
  the note gets `![](attachments/NAME)` on a line of its own. That is
  ordinary Markdown with a relative path, so other editors and Markdown
  previews show the same image.
- The app takes only PNG, JPEG, GIF and WebP, recognised by their bytes, up
  to 10 MB. The name is tuck's own, so a pasted file never chooses where it is
  written.
- The page shows only a line that is wholly an image in `attachments/`, with
  a name of ASCII letters, digits, `-`, `_` and `.`. It asks the app for the
  bytes (a raw IPC response, no JSON), which checks the name again and that
  the file is an image, and shows them as a `blob:` URL. The content security
  policy allows `img-src 'self' blob:` and nothing more.
- Images with a web address are not loaded, so a note cannot make a network
  request, which would also tell its author that the note was opened.
- Deleting a note moves its images to `deleted/attachments` unless another
  note still refers to them, the same way deleted notes are kept.

## Alternatives considered

- **Base64 in the note** (`![](data:image/png;base64,…)`): one file, but a
  screenshot becomes a megabyte of text in the note, slow to edit and search,
  and over the 1 MB editing limit after one or two pastes.
- **A folder per note** (`attachments/<note name>/`): tidier, but a note's
  name is its creation time, and copying an image line to another note would
  point across folders anyway. One flat folder keeps the links short.
- **Images in the vault** (KDBX attachments): encrypted, but notes are not,
  and the files would no longer be readable in other editors.
- **Serving the folder through Tauri's asset protocol:** less code, but it
  opens a file-serving scope to the page; the command reads one checked name
  at a time.
- **Loading web images when asked:** would need network access and a
  consent step; not worth it for rough notes.

## Consequences

- Images are not encrypted and are not checked for secrets: a screenshot of a
  token stays a plain file. Each paste says the image is not encrypted.
- Copying a note's text copies the Markdown line, not the picture; text
  copied with pictures from elsewhere pastes as text only.
- With formatting off, the line shows as Markdown text.
- Deleting an image's line leaves the file, so undo works; files no note
  refers to stay in `attachments` until their note is deleted.
- Showing an image reads it into memory once per note view; images of up to
  10 MB keep that small. The page keeps the 40 most recent images loaded.
