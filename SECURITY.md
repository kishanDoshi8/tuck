# Security

**Status: beta. The code has had internal security reviews, but no independent audit. Keep a backup of your vault, and weigh that before storing high-value
secrets.**

## Supported versions

Only the latest release gets security fixes.

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting:
the repository's **Security** tab, then **Report a vulnerability**
([direct link](https://github.com/kishanDoshi8/tuck/security/advisories/new)).

## Security model

Summary of [docs/SPEC.md](docs/SPEC.md#security-model); the spec wins if they differ.

- **One encrypted file:** the whole vault is a KeePass KDBX 4 file behind a master
  password. Nothing is stored in plaintext, secret or not.
- **No custom crypto:** KDBX 4's Argon2id key derivation and ChaCha20 encryption, via
  the `keepass` crate. The vault also opens in KeePassXC.
- **Atomic writes:** write a temp file, then rename it over the vault, after copying
  the previous file to one of five rolling backups. If another program changed the
  file since it was opened, the save is refused instead of overwriting it.
- **Memory:** keys and decrypted values wiped with `zeroize`. The UI receives keys and
  metadata, and for items that are not secret a one-line preview (the first line, at
  most 120 characters). A full value reaches the frontend only when it is revealed (Ctrl+R) or
  fetched to edit in the management window, and as the selected or clipboard text
  shown in the save box. Copy and auto-paste go from the vault to the clipboard in Rust.
- **Selected text:** only when the save hotkey opens the popup, tuck asks
  Windows UI Automation for the selection in the focused control, to fill the
  save box. In apps that don't answer, it presses Ctrl+Insert there and puts
  the previous clipboard text back; that copy may stay in clipboard history,
  as any copy would. Nothing is read when the setting is off.
- **Search history:** which item was picked for which search words, so search
  can put it first next time. Stored inside the encrypted vault, never in
  config.json or the log; Settings can forget it.
- **Log:** a small local error log (startup, locks, internal errors). It never holds
  values or key names.
- **Start with Windows:** a per-user `HKCU\...\Run` value named `tuck`, removed by the
  uninstaller. The Microsoft Store build uses the startup task declared in its
  package instead, which Windows removes with the package.
- **App permissions:** the windows may only call tuck's own commands, listen to its
  events, close the management window and pinned note windows, and set a note
  window's title; no file system, shell, network or other Tauri plugin APIs.
- **Unlock policy:** presets; the default (Balanced) asks for the master password once per Windows sign-in and at least every 14 days, uses Windows Hello after Windows lock or sleep, and has no idle timeout. See docs/SPEC.md and docs/decisions/0002-unlock-policy.md.
- **No network access.**
- **Notes:** the notes view stores plain Markdown files in
  `Documents\tuck\notes`. They are **not encrypted** and not part of the vault, by
  design (docs/decisions/0005-plaintext-notes.md), and the view says so. Note
  text is never logged. A secret pasted into a note is offered a move into the
  vault, and the note is not saved until the user chooses; a secret typed by
  hand is not noticed.

## Threat model

### What we protect

- Values in the vault (credentials, tokens, IDs, commands, links) and their keys,
  since keys alone reveal which systems you have access to.
- Values while they pass through the clipboard and the auto-paste path.
- The master password.

### Protects against

| Threat | Example | Mitigation |
|---|---|---|
| Someone reading the vault file | stolen disk, backup, synced folder | KDBX 4 (Argon2id + ChaCha20) |
| Clipboard history | Win+V history, clipboard managers | `ExcludeClipboardContentFromMonitorProcessing` on every copy |
| Cloud clipboard sync | Windows "sync across devices" | the same format, which also covers cloud sync |
| Value captured on quick save | you copied it before pressing the save hotkey | after saving: clear the clipboard and delete the Win+V history entries with the same text (from 0.8.0); or type short values into the popup |
| Values left on the clipboard | pasting into the wrong window later | auto-clear after 30 s by default (10 s to 5 min in Settings, never off), only if the clipboard still holds our value; auto-paste is a copy too, cleared the same way |
| Shoulder surfing / screen sharing | popup shows the value | secrets masked; reveal is explicit and lasts 10 s |
| Wrong environment | `stripe.test` vs `stripe.live` | close matches are both shown; the fully resolved key is always visible before copying |
| Leaks through our own code | logs, crash dumps, `Debug` output, error messages | redacted `Debug`, no logging of values, review rule in CONTRIBUTING |
| Malicious dependency | compromised crate | few dependencies, ask-before-adding policy, committed lockfile, no network code; release builds run without write tokens, actions pinned to commit SHAs |
| Tampered download | modified installer | SHA256SUMS.txt and a GitHub build attestation on every release |

### Does not protect against

- Malware running as the user while the vault is unlocked (it can read the clipboard,
  inject keystrokes, read process memory).
- Keyloggers capturing the master password.
- Values the user copied elsewhere before saving.
- Weak master passwords (we can encourage, not enforce).
- Anything written in notes: anyone who can read your files can read them, and
  they are synced if the notes folder is in a synced folder (the view names
  OneDrive when it notices it).
- Old values after an edit: the previous versions of an item (up to 10) stay in
  the vault's KeePass history, encrypted like the rest of the file, so a value can
  be recovered after an accidental overwrite. A delete can be undone until anything
  else is saved or the vault locks: until then the vault as it was before the delete
  stays in memory, like the open vault. To remove a leaked value for good,
  delete the item and save it again, or clear its history in KeePassXC. The rolling
  backups next to the vault also keep earlier versions.
- **Changing the master password** (Settings) needs the current one, and deletes the
  rolling backups, which still open with the old password; one backup of the new file
  is kept. Copies made elsewhere (a cloud folder's version history, other backups)
  still open with the old password.

### Known limitations and open questions

- Memory wiping is best-effort: Rust can leave copies behind (reallocations, swap, the
  OS clipboard, the webview). Values passed to and from the webview (a revealed value,
  the save box text, the master password while unlocking) are not wiped.
- An item's comment is stored inside the encrypted file but is not a protected
  field, and is shown in full in the management window; do not put secrets in
  comments.
- The installer is not code-signed yet, so Windows SmartScreen warns about it. The
  Microsoft Store package (once published) is signed by Microsoft.
- Windows Hello quick unlock keeps the master password in memory (encrypted for this
  process with `CryptProtectMemory`) while the app runs. Hello is a consent check: code
  running as the user could decrypt it without passing Hello.
- Auto-paste can paste into the wrong window if focus changes. Like a copy, it
  leaves the value on the clipboard for up to the clear time (30 seconds by default), where another program
  reading the clipboard could read it.
- Can a Tauri app call `GetHistoryItemsAsync` / `DeleteItemFromHistory` reliably, and
  must the popup be in the foreground? (spike in the spec)
- macOS has no equivalent of the Windows exclusion formats beyond conventions such as
  `org.nspasteboard.ConcealedType`.
