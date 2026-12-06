# tuck

> Pre-alpha. Not audited. **Do not store real secrets in it yet.**

A keyboard-first, encrypted vault for the credentials, IDs, commands and links
developers need rarely but urgently. Save in two seconds, find in three, months later.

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
`aws.dev.access_key_id`. Paste a JSON object or `.env` lines under `acme.staging` and
each field becomes its own item (`acme.staging.client_id`, `acme.staging.token_url`...).

**Find:** press a hotkey, type a few letters per segment, Enter to copy or
Shift+Enter to paste it straight into the app you were in.

```
stripe.sec       -> stripe.test.secret_key, stripe.live.secret_key
postgres.pw      -> postgres.local.password
ip:postgres      -> only IP addresses under postgres
*stripe          -> only secrets under stripe
@                -> items that expire, stale ones first
```

You don't need to remember your own names: search also matches abbreviations
(`pw`, `tok`, `cid`), types, aliases and notes.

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

## Planned for v1

- Quick save with global hotkey, dotted keys and `*` / `!` / `@` modifiers
- JSON and `.env` values split into linked child items
- Per-segment fuzzy search with an editable abbreviation table and `type:` filters
- Deterministic type detection: JWT, PEM key, connection string, URL, IP (with port),
  email, UUID, JSON, env lines, command, secret, text
- JWT auto-expiry; expired items marked stale, never deleted automatically
- Masked secrets in results; reveal for 10 seconds
- Encrypted KDBX 4 vault, master password, auto-lock
- Clipboard hygiene: excluded from Win+V history and cloud sync, auto-clear, auto-paste
- Management window: vault tree with filter, edit in place, rename items and branches,
  expiring filter, settings, hotkey recorder

Later: templates with `{{name}}` blanks, `#tags`, import/export (`.env`, CSV, Postman),
a `tuck find` CLI, macOS. Full list in [docs/SPEC.md](docs/SPEC.md#scope-v1-vs-later).

## Non-goals

No cloud, no sync, no mobile app, no browser extension, no team sharing, no custom
crypto, no AI in v1.

## Status

Pre-alpha. Saving, searching, the encrypted vault, locking and the management window
work on Windows. Nothing has been security-reviewed. See [SECURITY.md](SECURITY.md)
for the threat model.

## Install

Windows 10 or 11: download `tuck_<version>_x64-setup.exe` from
[Releases](https://github.com/kishanDoshi8/tuck/releases). It installs for the
current user, no administrator rights needed.

Builds are not code-signed yet, so Windows SmartScreen warns before installing
("Windows protected your PC"): choose **More info**, then **Run anyway**. To check
the download, compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .	uck_0.1.0_x64-setup.exe -Algorithm SHA256
```

or, with the GitHub CLI, confirm it was built by this repository's release workflow:

```powershell
gh attestation verify .	uck_0.1.0_x64-setup.exe --repo kishanDoshi8/tuck
```

## Building

Requires Rust (stable, MSVC toolchain on Windows) and, for the app, Node.js.

```sh
cargo build --workspace
cargo test --workspace
cargo run -p tuck-cli -- --help

# desktop app (dev mode, fake data only)
cd app
npm install
npm run tauri dev
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and
[docs/SPEC.md](docs/SPEC.md) for the design.

## License

[MIT](LICENSE)
