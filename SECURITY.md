# Security

**Status: pre-alpha, not audited. Do not store real secrets in it yet.**

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting
("Security" tab -> "Report a vulnerability") once the repository is public.
<!-- TODO: enable private vulnerability reporting on GitHub, or add a contact here. -->

## Threat model (draft)

This is a working draft and will change as the design settles.

### What we protect

- Values in the vault (credentials, tokens, IDs, commands, links) and their keys,
  since keys alone can reveal what systems you have access to.
- Values while they pass through the clipboard and the auto-type path.
- The master password.

### Attackers in scope

| Attacker | Example | Planned mitigation |
|---|---|---|
| Someone with the vault file | stolen laptop disk, backup, synced folder | KDBX 4 encryption (AES-256 or ChaCha20, Argon2 key derivation) via the `keepass` crate |
| Clipboard history | Win+V history, other clipboard managers | mark clipboard data with `ExcludeClipboardContentFromMonitorProcessing` / `CanIncludeInClipboardHistory = 0` |
| Cloud clipboard sync | Windows "sync across devices" | `CanUploadToCloudClipboard = 0`; prefer auto-type for secrets |
| Values left on the clipboard | pasting into the wrong window hours later | auto-clear after a timeout, only if the clipboard still holds our value |
| Shoulder surfing / screen sharing | popup shows the value | secrets masked in the UI by default |
| Leaks through our own code | secrets in logs, crash dumps, `Debug` output, error messages | redacted `Debug`, no logging of values, review rule in CONTRIBUTING |
| Stale secrets | values kept long after they are useful | optional expiry (`@2h`) |
| Malicious dependency | compromised crate | few dependencies, ask-before-adding policy, lockfile committed, no network code |

### Out of scope

- Malware or an administrator with code execution in your unlocked session. It can read
  the clipboard, inject keystrokes, read process memory or log the master password.
  No local password manager can defend against this.
- Physical attacks on an unlocked, running machine.
- Weak master passwords (we can encourage, not enforce).

### Known limitations and open questions

- Rust does not guarantee secrets are wiped from memory (copies, reallocations, swap).
  We plan to use zeroing where practical, but memory hygiene is best-effort.
- Auto-type can type into the wrong window if focus changes.
- How long to keep the vault unlocked; lock on sleep / screen lock?
- Whether keys (not just values) need to be hidden from the UI in some contexts.
- macOS clipboard has no equivalent of the Windows exclusion formats beyond conventions
  such as `org.nspasteboard.ConcealedType`.
