# tuck

A keyboard-first, encrypted vault for the credentials, IDs, commands and links
developers need rarely but urgently. Save in two seconds, find in three, months later.

> Beta: the v1 features are done and being tested on Windows 10 and 11. Not
> independently audited; see [SECURITY.md](SECURITY.md). Keep a backup of your vault file.

![The tuck search popup: typing "pg" lists every postgres item, with secrets masked and other values previewed](docs/screenshots/1-search.png)

## Why

API keys, OAuth client IDs, database passwords, server IPs, SSH commands, test
accounts: developers collect dozens of them, spread across files, notes and apps.
Most are needed every few weeks or months, and then urgently. tuck keeps them in one
encrypted place you reach with a hotkey, without opening a password manager.

## How it works

**Save.** Copy a value, press **Ctrl+Alt+J**, type a dotted key, Enter.

```
stripe.test.secret_key               plain key (detection decides type and secret flag)
*acme.prod.tax_id                    * = mark as secret (before or after the key)
!shop.test.order_ref                 ! = mark as not secret
acme.staging.access_token @2h        @ = expires in 2 hours (m, h, d, w)
acme.prod.cert @2027-03-31           @ = expires on a date
```

Keys read as `topic.context.field`: `github.work.token`, `postgres.local.password`,
`aws.dev.access_key_id`.

**Find.** Press **Ctrl+Alt+K**, type a few letters per segment, Enter to copy or
Shift+Enter to paste straight into the app you were in.

```
stripe.sec       -> stripe.test.secret_key, stripe.live.secret_key
postgres.pw      -> postgres.local.password
ip:postgres      -> only IP addresses under postgres
*stripe          -> only secrets under stripe
@                -> items that expire, soonest first, expired ones last
```

You don't need to remember your own names: search also matches abbreviations
(`pw`, `tok`, `cid`), types, aliases and comments.

**Notes.** Press **Ctrl+Alt+N** for a scratchpad: rough steps, a half-finished
command, a list of hosts. It saves as you type, as plain Markdown files.

```
Deploy staging
1. ssh deploy@203.0.113.7
2. → vault: acme.staging.db_password      a pasted secret, moved to the vault
```

The hotkeys are views of one popup: Ctrl+Tab switches between Search, Save and
Notes, and **Ctrl+/** lists every shortcut.

## Features

### Saving

- One hotkey and a key; the `*`, `!` and `@` modifiers set secret and expiry.
- The type is detected: JWT, PEM key, connection string, URL, IP (with port),
  email, UUID, JSON, env line, command, secret, text. JWTs expire on their own.
- Ctrl+Shift+Enter saves and keeps the popup open on the same parent
  (`acme.staging.`), for several values in a row.

### Finding

- Per-segment fuzzy search with a built-in abbreviation table.
- Filters by type (`ip:`, `url:`), secrets (`*`) and expiry (`@`).
- Secrets are masked in results; Ctrl+R reveals one for 10 seconds.
- Expired items are dimmed, never deleted automatically.

### Security and clipboard

- One encrypted KeePass (KDBX 4) file with a master password and five rolling
  backups. KeePassXC opens it too.
- Unlock presets lock on Windows lock, sleep or idle time; Windows Hello can unlock
  again quickly.
- Copied values stay out of Win+V history and cloud clipboard, and are cleared
  after 30 seconds. Auto-paste leaves your clipboard as it was.

### Notes

- Plain `.md` files in `Documents\tuck\notes`, saved as you type. Not encrypted, and
  the view says so; they work while the vault is locked.
- Ctrl+L lists and filters every note. Pasting a secret offers to move it into the
  vault instead.
- Ctrl+P pins a note in its own window, in Alt+Tab and the taskbar. Pinned notes
  reopen where they were when tuck starts.

### Managing the vault

- The management window (tray menu, or Ctrl+O on a result) shows a tree of keys
  with a filter.
- Edit in place, rename items and whole branches, delete, and see earlier versions.
- Quick add keeps the parent between saves. Settings has a hotkey recorder.

### Runs in the background

- Lives in the tray and starts with Windows; starting it again opens the running copy.
- A small error log that never holds values or key names.
- No network code at all: no cloud, sync or telemetry.

## How it differs

| | Clipboard managers (Win+V, PowerToys, Raycast) | Password managers (KeePassXC, 1Password) | Text expanders (Espanso) | tuck |
|---|---|---|---|---|
| What goes in | everything you copy | what you file in a form | snippets you define | only what you save |
| Save effort | none | high (form, fields, folders) | medium | one hotkey + a key |
| Optimized for | what you copied recently | website logins | repeated text | rare, urgent dev values |
| Encrypted at rest | partly | yes | usually not | yes, whole vault (KDBX 4) |
| Keeps values out of Win+V / cloud clipboard | no | some | no | yes |

It is not a replacement for your password manager. It is where the stuff that never
makes it into one goes.

**Non-goals:** no cloud, no sync, no mobile app, no browser extension, no team
sharing, no custom crypto, no AI in v1.

## Install

Windows 10 or 11, either way (not both: they are separate apps with separate
settings):

- **[Microsoft Store](https://apps.microsoft.com/detail/9nl0ssqdcn3h)**: signed by
  Microsoft, updates on its own, and installs on work laptops that block unsigned
  programs; IT can deploy it with Intune. A new version reaches the Store after
  Microsoft's review, usually a few days after the GitHub release.
- **Installer**: download `tuck_<version>_x64-setup.exe` from
  [Releases](https://github.com/kishanDoshi8/tuck/releases). It installs for the
  current user in `%LOCALAPPDATA%\tuck`, no administrator rights needed. It is not
  code-signed yet, so Windows SmartScreen warns before installing ("Windows
  protected your PC"): choose **More info**, then **Run anyway**.

tuck uses the Microsoft Edge WebView2 runtime, which Windows 10 and 11 normally
have; if it is missing, the installer downloads it from Microsoft.

<details>
<summary>Checking the installer download</summary>

Compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\tuck_*_x64-setup.exe -Algorithm SHA256
```

or, with the GitHub CLI, confirm it was built by this repository's release workflow:

```powershell
gh attestation verify (Get-Item .\tuck_*_x64-setup.exe) --repo kishanDoshi8/tuck
```

</details>

<details>
<summary>Where things live</summary>

| What | Where |
|---|---|
| Vault (new installs) | `Documents\tuck\vault.kdbx`, plus `vault.backup-1.kdbx` … `-5` |
| Notes | `Documents\tuck\notes`, one `.md` file per note; deleted notes go to `notes\deleted` |
| Settings | `config.json` in `%APPDATA%\dev.tuck.app` (also editable in Manage, Settings) |
| Pinned notes | `pinned-notes.json`, next to `config.json` |
| Error log | `%LOCALAPPDATA%\dev.tuck.app\logs` (Manage, Settings, Open log folder) |

The Store version keeps settings and the log in its package folder
(`%LOCALAPPDATA%\Packages\…\LocalCache`) and removes them when uninstalled.

Upgrading keeps everything. Uninstalling (Settings, Apps) removes the app and its
startup entry but never the vault or notes in Documents; ticking "delete application
data" also removes the settings and the log.

</details>

## Screenshots

All values shown are fake.

![The save popup: a kubectl command from the clipboard saved as k8s.prod.restart_api, detected as a command, expiring in 30 days](docs/screenshots/2-save.png)

![Filtering by type: "ip:" lists only IP addresses](docs/screenshots/3-filter.png)

![The management window: a tree of keys on the left, the selected item's value, type, aliases, comment and history on the right](docs/screenshots/4-manage.png)

## Roadmap

Next, in 0.4.0:

- Live Markdown in notes: headings, lists and code shown as you type.
- Vault keys in notes shown as chips, so `acme.staging.db_password` in a note
  stands out and can be copied from there.
- `#tags` on items, several per key (`stripe.test.secret_key #billing #payments`),
  searchable and shown in KeePassXC. Tags would replace aliases, which move over on
  their own.

Later, if people want it: splitting JSON and `.env` values into items, an editable
abbreviation table, templates, import/export (`.env`, CSV, Postman), a `tuck find`
CLI, macOS. Full list in [docs/SPEC.md](docs/SPEC.md#scope-v1-vs-later); vote or
comment on the [issues](https://github.com/kishanDoshi8/tuck/issues).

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

See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and tests, and
[docs/SPEC.md](docs/SPEC.md) for the design.

## License

[MIT](LICENSE)
