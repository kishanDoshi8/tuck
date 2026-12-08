# 0005. Keep notes as plain Markdown files, outside the vault

- Status: accepted
- Date: 2026-12-08

## Context

Developers keep rough notes in Notepad because it opens instantly and never asks
anything: a command to try, a list of hosts, half a plan. tuck already runs in the
tray with global hotkeys and a popup that opens in a moment, so a notes view
(Ctrl+Alt+N) can replace Notepad for this, next to the vault the same developer
uses for credentials.

tuck's design principle 4 says everything is encrypted, and the vault needs an
unlock: the master password once per Windows sign-in, or Windows Hello after a lock
(ADR 0002). Notes have to open faster than that to replace Notepad, and rough notes
are exactly where secrets get pasted while debugging: a token, a connection string,
a server address.

## Decision

Notes are plain Markdown files, one per note, in `Documents\tuck\notes`, outside the
vault and not encrypted. The notes view says so. To keep secrets out of them, tuck
checks pasted text with the same rules that mark vault items secret
(`SaveRequest::is_secret` and `is_secret_value` in tuck-core) and offers to move a
secret into the vault, leaving a pointer to its key in the note.

Design principle 4 now reads "everything in the vault is encrypted", with notes as
the one, named exception.

## Alternatives considered

- **Notes inside the vault (KDBX entries):** encrypted and in the vault's backups,
  but every note would need an unlock first, which is what makes a password manager
  too slow for quick notes. KeePassXC would also show every note among the
  credentials.
- **A second encrypted file with no password, protected by Windows (DPAPI):**
  unreadable from another account or a copied disk, but not by other programs
  running as the user, and no longer openable in any editor. It adds a format of
  our own for little protection.
- **One single scratch file:** simpler, but grows without end and loses the list
  and search that make old notes findable.

## Consequences

- Notes open with no unlock and work while the vault is locked.
- Anyone who can read the user's files can read notes; if the notes folder is in
  OneDrive or another synced folder, notes are uploaded in plain text. SECURITY.md
  lists this under "Does not protect against".
- The nudge only covers pastes. A secret typed by hand, or pasted before notes had
  the check, stays in the note.
- Notes can be read, searched, edited and backed up with any tool, and survive
  uninstalling tuck.
- The rule that values reach the web frontend only through reveal does not apply to
  notes, which are not vault values; note text is still never logged.
