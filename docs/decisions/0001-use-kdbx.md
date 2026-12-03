# 0001. Store the vault as KeePass KDBX 4 via the `keepass` crate

- Status: accepted
- Date: 2026-12-03

## Context

The vault holds credentials and other sensitive values. It must be encrypted at rest,
local-only, and trustworthy. The maintainer is not a cryptographer, and the project is
not audited. Writing our own file format or encryption scheme would be the riskiest
part of the project and the hardest to review.

## Decision

Store all entries in a single KeePass **KDBX 4** file, read and written with the
[`keepass`](https://crates.io/crates/keepass) crate. No custom cryptography: key
derivation (Argon2) and encryption (AES-256 / ChaCha20) are whatever KDBX 4 specifies.
tuck-specific data (kind, expiry, secret flag) goes into standard KDBX fields or custom
string fields, so the file stays a valid KeePass database.

## Alternatives considered

- **Custom format with a crypto library** (e.g. `age`, or AES-GCM + Argon2 directly):
  full control, but we would own format design, versioning and crypto mistakes.
- **SQLCipher:** good for querying, but a C dependency, harder to build on Windows,
  and not readable by any password manager.
- **OS keychain only** (Windows Credential Manager / macOS Keychain): no custom crypto,
  but poor for many small entries, no fuzzy search, not portable between machines.

## Consequences

- Users can open, back up or migrate their vault with KeePassXC and other KeePass tools.
  That is also an exit strategy if this project is abandoned.
- We depend on the `keepass` crate for correctness and security; we should pin it via
  the lockfile, follow its releases, and read its code paths we rely on.
- The whole vault is loaded and saved as one file. Fine for thousands of entries; not a
  database.
- KDBX features we don't use (attachments, history, auto-type sequences) must be
  preserved when re-saving a file edited in another KeePass client, or clearly
  documented if not.
