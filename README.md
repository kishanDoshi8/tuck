# tuck

> Beta: the v1 features are done and being tested. Not independently audited; see
> [SECURITY.md](SECURITY.md). Keep a backup of your vault file.

A keyboard-first, encrypted vault for the credentials, IDs, commands and links
developers need rarely but urgently. Save in two seconds, find in three, months later.

![The tuck search popup: typing "pg" lists every postgres item, with secrets masked and other values previewed](docs/screenshots/1-search.png)

## The problem

Developers collect dozens of values spread across files, notes and apps: API keys,
OAuth client IDs and secrets, database passwords, server IPs, SSH commands, test
accounts and URLs. Most are needed every few weeks or months, not daily. When they are
needed, finding them means opening several files and copying values one by one.

## The idea

**Save:** copy a value, press a hotkey, type a dotted key, Enter.

```
stripe.test.secret_key               plain key (detection decides type and secret flag)
*acme.prod.tax_id                    * = mark as secret (before or after the key)
!shop.test.order_ref                 ! = mark as not secret
acme.staging.access_token @2h        @ = expires in 2 hours (m, h, d, w)
acme.prod.cert @2027-03-31           @ = expires on a date
```

Keys read as `topic.context.field`: `github.work.token`, `postgres.local.password`,
`aws.dev.access_key_id`. Saving several in a row? The management window has a
quick add pane that keeps the parent (`acme.staging.`) between saves.

**Find:** press a hotkey, type a few letters per segment, Enter to copy or
Shift+Enter to paste it straight into the app you were in.

```
stripe.sec       -> stripe.test.secret_key, stripe.live.secret_key
postgres.pw      -> postgres.local.password
ip:postgres      -> only IP addresses under postgres
*stripe          -> only secrets under stripe
@                -> items that expire, soonest first, expired ones last
```

You don't need to remember your own names: search also matches abbreviations
(`pw`, `tok`, `cid`), types, aliases and comments.

## How it differs

| | Clipboard managers (Win+V, PowerToys, Raycast) | Password managers (KeePassXC, 1Password) | Text expanders (Espanso) | tuck |
|---|---|---|---|---|
| What goes in | everything you copy | what you file in a form | snippets you define | only what you save |
| Save effort | none | high (form, fields, folders) | medium | one hotkey + a key |
| Optimized for | what you copied recently | website logins | repeated text | rare, urgent dev values |
| Encrypted at rest | partly | yes | usually not | yes, whole vault (KDBX 4) |
| Keeps values out of Win+V / cloud clipboard | no | some | no | yes |

It is not a replacement for your password manager. It is where the stuff that never
makes it into one goes. The vault is a standard KeePass file, so KeePassXC can open it.

## Features

- Quick save with a global hotkey, dotted keys and `*` / `!` / `@` modifiers
- Per-segment fuzzy search with a built-in abbreviation table and `type:` filters
- Deterministic type detection: JWT, PEM key, connection string, URL, IP (with port),
  email, UUID, JSON, env lines, command, secret, text
- JWT auto-expiry; expired items dimmed, never deleted automatically
- Masked secrets in results; reveal for 10 seconds
- Encrypted KDBX 4 vault with a master password and five rolling backups
- Unlock presets (Convenient, Balanced, Strict): lock on Windows lock, sleep or idle
  time, with optional Windows Hello quick unlock
- Clipboard hygiene: excluded from Win+V history and cloud sync, auto-clear, auto-paste
- Management window (tray menu, or Ctrl+O on a result): vault tree with filter, edit
  in place, quick add, rename items and branches, delete, expiring filter, settings
  with a hotkey recorder
- Notes (Ctrl+Alt+N): a plain text scratchpad for rough notes, saved as you type as
  Markdown files; no unlock needed, and not encrypted (the view says so); Ctrl+P pins a
  note in its own window, reachable from Alt+Tab and the taskbar
- Runs in the tray: starts with Windows, one running copy, a small error log with no
  values or key names

Later, if people want it: splitting JSON and `.env` values into items, an editable
abbreviation table, templates, `#tags`, import/export (`.env`, CSV, Postman), a
`tuck find` CLI, macOS. Full list in [docs/SPEC.md](docs/SPEC.md#scope-v1-vs-later);
vote or comment on the [issues](https://github.com/kishanDoshi8/tuck/issues).

## Non-goals

No cloud, no sync, no mobile app, no browser extension, no team sharing, no custom
crypto, no AI in v1.

## Status

Beta, Windows 10 and 11. Everything listed under Features works and is being tested
before 1.0. The code has had internal security reviews but no independent audit. See
[SECURITY.md](SECURITY.md) for the threat model and known limitations.

## Screenshots

All values shown are fake.

![The save popup: a kubectl command from the clipboard saved as k8s.prod.restart_api, detected as a command, expiring in 30 days](docs/screenshots/2-save.png)

![Filtering by type: "ip:" lists only IP addresses](docs/screenshots/3-filter.png)

![The management window: a tree of keys on the left, the selected item's value, type, aliases, comment and history on the right](docs/screenshots/4-manage.png)

## Install

Windows 10 or 11: download `tuck_<version>_x64-setup.exe` from
[Releases](https://github.com/kishanDoshi8/tuck/releases). It installs for the
current user in `%LOCALAPPDATA%\tuck`, no administrator rights needed. tuck uses the
Microsoft Edge WebView2 runtime, which Windows 10 and 11 normally have; if it is
missing, the installer downloads it from Microsoft.

A Microsoft Store version, signed by Microsoft, is on its way (see
[docs/RELEASING-STORE.md](docs/RELEASING-STORE.md)). It installs on work laptops
that block unsigned programs, and IT can deploy it with Intune. Install either the
Store version or the installer, not both: they are separate apps with separate
settings.

The installer is not code-signed yet, so Windows SmartScreen warns before installing
("Windows protected your PC"): choose **More info**, then **Run anyway**. To check
the download, compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\tuck_*_x64-setup.exe -Algorithm SHA256
```

or, with the GitHub CLI, confirm it was built by this repository's release workflow:

```powershell
gh attestation verify (Get-Item .\tuck_*_x64-setup.exe) --repo kishanDoshi8/tuck
```

Where things live:

| What | Where |
|---|---|
| Vault (new installs) | `Documents\tuck\vault.kdbx`, plus `vault.backup-1.kdbx` … `-5` |
| Settings | `config.json` in `%APPDATA%\dev.tuck.app` (also editable in Manage, Settings) |
| Error log | `%LOCALAPPDATA%\dev.tuck.app\logs` (Manage, Settings, Open log folder) |

The Store version keeps settings and the log in its package folder
(`%LOCALAPPDATA%\Packages\…\LocalCache`) and removes them when uninstalled.

Upgrading keeps everything. Uninstalling (Settings, Apps) removes the app and its
startup entry but never the vault in Documents; ticking "delete application data"
also removes the settings and the log.

## Building

Requires Rust (stable, MSVC toolchain on Windows) and, for the app, Node.js.

```sh
cargo build --workspace
cargo test --workspace
cargo run -p tuck-cli -- --help

# desktop app (dev mode, fake data only)
cd app
npm ci
npm run tauri dev

# installer, in target/release/bundle/nsis
npm run tauri build -- --bundles nsis
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and
[docs/SPEC.md](docs/SPEC.md) for the design.

## License

[MIT](LICENSE)
