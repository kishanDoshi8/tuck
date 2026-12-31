# tuck

**Stop messaging yourself passwords.**

Save keys, IPs, commands and quick notes with one hotkey, and find any of them with
a few letters, from whatever app you're in. Secrets are encrypted,
and nothing leaves your PC.

![Demo: a password from a chat is selected and saved with Ctrl+Alt+J as acme.staging.db_password; three weeks later, Ctrl+Alt+K and "stag db" find it and Shift+Enter pastes it into a login form](docs/demo.gif)

[Watch the full video, with sound](https://tuck.kishandoshi.me)

**[Get it from the Microsoft Store](https://apps.microsoft.com/detail/9nl0ssqdcn3h)**, or
install the same app from a terminal:

```powershell
winget install 9NL0SSQDCN3H --source msstore
```

Free and open source, for Windows 10 and 11 ·
[Installer without the Store](https://github.com/kishanDoshi8/tuck/releases) ·
[tuck.kishandoshi.me](https://tuck.kishandoshi.me)

## The problem

The API key is in a chat with yourself, in one of three messaging apps. The server
IP is in a text file. The SSH command is somewhere in your note-taking app, and the test
password is on a sticky note. When you need one, you search four apps. When you get
a new one, you think: *where do I save this?*

tuck is the one place for all of it, a hotkey away. Select something, press
**Ctrl+Alt+J** and give it a name. Weeks later, press **Ctrl+Alt+K**, type a few
letters, and it's on your clipboard. Secrets are encrypted on your PC instead of
sitting in a chat history, and they stay out of Windows clipboard history too.

## How it works

**Save.** Select or copy a value, press **Ctrl+Alt+J**, type a name, Enter. Names
are dotted keys that read as `topic.context.field`:

```
stripe.test.secret_key           tuck works out the type and whether it is secret
*acme.prod.tax_id                * marks it secret
acme.staging.access_token @2h    @ makes it expire, in 2 hours or on a date
stripe.test.secret_key #billing  # adds another name to find it by
```

**Find.** Press **Ctrl+Alt+K** and type a few letters of each part, in any order.
Enter copies, Shift+Enter pastes straight into the app you were in (Settings can
swap the two).

```
stripe sec       -> stripe.test.secret_key, stripe.live.secret_key
pw postgres      -> postgres.local.password
ip:postgres      -> only IP addresses under postgres
postgers pw      -> close match: postgres.local.password
```

You don't need to remember your own names: search also matches abbreviations
(`pw`, `tok`, `cid`; add your own, such as `stg` for staging, in Settings), types
and comments. When it finds little, a **Close matches** section lists items
that are one typo away, or that use a shorter word (`production` finds
`stripe.prod.secret_key`), so a search is never a dead end.

**Notes.** Press **Ctrl+Alt+N** for a scratchpad: rough steps, a half-finished
command, a list of hosts. It saves as you type, as plain Markdown files. Paste a
password into a note and tuck offers to move it into the vault:

```
Deploy staging
1. ssh deploy@203.0.113.7
2. → vault: acme.staging.db_password
```

Ctrl+Tab switches between Search, Save and Notes, and **Ctrl+/** lists every
shortcut. The full grammar is in [docs/SPEC.md](docs/SPEC.md#saving).

> **Beta.** The v1 features are done and being tested. tuck has had internal
> security reviews but no independent audit; see [SECURITY.md](SECURITY.md). Keep a
> backup of your vault file.

## Features

### Saving

- One hotkey and a key; the `*`, `!`, `@` and `#` modifiers set secret, expiry and
  aliases.
- The type is detected: JWT, PEM key, connection string, URL, IP (with port),
  email, UUID, JSON, env line, command, secret, text. JWTs expire on their own.
- Ctrl+Shift+Enter saves and keeps the popup open on the same parent
  (`acme.staging.`), for several values in a row.

### Finding

- Per-segment fuzzy search with an abbreviation table you can extend.
- Filters by type (`ip:`, `url:`), secrets (`*`), expiry (`@`) and alias (`#billing`).
- Secrets are masked in results; Ctrl+R reveals one for 10 seconds.
- Expired items are dimmed and kept, unless you turn on deleting them a few
  days after they expire (with Undo).

### Secrets and clipboard

- One encrypted KeePass (KDBX 4) file with a master password and five rolling
  backups. Other KeePass apps open it too.
- Unlock presets lock on Windows lock, sleep or idle time; Windows Hello can unlock
  again quickly.
- Copied values stay out of Windows clipboard history and cloud clipboard, and are cleared
  after 30 seconds (10 seconds to 5 minutes in Settings). Auto-paste copies too, so a paste that misses is one Ctrl+V
  away.

### Notes

- Plain `.md` files in `Documents\tuck\notes`, saved as you type. Not encrypted, and
  the view says so; they work while the vault is locked.
- Ctrl+L lists and filters every note, grouped by Today, Yesterday and
  earlier. The header shows when a note was edited and its word count.
  Pasting a secret offers to move it into the vault instead.
- Type `@` or `[[` to put a vault key in a note as a chip; click the chip to copy
  the value. The file keeps `[[key]]`.
- Markdown is formatted as you type, with the marks hidden: headings, lists
  and checkboxes (`- `, `1. `, `[] `, `# `), quotes, bold, italic,
  `~~strikethrough~~`, `==highlight==`, code and tables.
  Enter continues a list and Tab makes a sub point. Code blocks get a Copy
  button, keep their indent and fit pasted code to it; Ctrl+Shift+F lays out
  JSON. One click turns the formatting off; the files stay plain Markdown.
- Paste a screenshot and it shows in the note, saved as a file next to your
  notes. Images from the web are never loaded.
- Type `/` at the start of a line for a menu of headings, lists, checklists,
  quotes, code blocks, tables and dividers. A heading right above a checklist shows
  how many of its boxes are ticked (2/4). Ctrl+click a web link to open it in your browser.
- Ctrl+D opens a note in its own window, in Alt+Tab and the taskbar. Ctrl+P there
  pins it on top of other apps, like a sticky note, and Ctrl+W closes it. Open
  windows come back where they were when tuck starts.

### Managing the vault

- The management window (tray menu, or Ctrl+O on a result) shows a tree of keys
  with a filter.
- Edit in place, rename items and whole branches, delete, and see earlier versions.
- Quick add keeps the parent between saves. Settings has a hotkey recorder.

### Runs in the background

- Light or dark, following Windows or your choice in Settings.
- Lives in the tray and starts with Windows; starting it again opens the running copy.
- A small error log that never holds values or key names.
- No network code at all: no cloud, sync or telemetry.

## How it compares

| | Messages to yourself, notepads, note apps | Clipboard managers | Password managers | tuck |
|---|---|---|---|---|
| Saving | easy, but in a different place each time | automatic, everything you copy | a form with fields and folders | one hotkey and a name |
| Finding it later | search and scroll each app | only what you copied recently | open the app, unlock, search | one hotkey, a few letters |
| Secrets | readable in the chat or file, often on every device | usually kept in plain history | encrypted | encrypted, out of clipboard history |
| Built for | conversations and documents | what you just copied | website logins | the values and notes you reach for at work |

tuck doesn't replace your password manager or your notes app. It is the place for
the small things that never made it into either.

**Non-goals:** no cloud, no sync, no mobile app, no browser extension, no team
sharing, no custom crypto, no AI in v1.

## Screenshots

All values shown are fake.

![The tuck search popup: typing "pg" lists every postgres item, with secrets masked and other values previewed](docs/screenshots/01-search.png)

![Save: a kubectl command from the clipboard named k8s.prod.restart_api, detected as a command, expiring in 30 days](docs/screenshots/02-save.png)

![Close matches: the typo "postgers pw" lists both postgres passwords under a Close matches heading](docs/screenshots/03-close-matches.png)

![Notes: a "Deploy staging" note with numbered steps, marked Not encrypted](docs/screenshots/04-notes.png)

![A password pasted into a note: a bar says it looks like a secret and offers to move it to the vault](docs/screenshots/05-secret-in-note.png)

![A note in its own window, listing host IP addresses](docs/screenshots/06-pinned-note.png)

![Filtering by type: "ip:" lists only IP addresses](docs/screenshots/07-filter.png)

![The management window: a tree of keys on the left, the selected item's value, type, aliases, comment and dates on the right](docs/screenshots/08-manage.png)

![Key suggestions while saving: typing acme.prod. suggests the fields acme.staging already has, and acme.prod.url for a URL value](docs/screenshots/09-suggestions.png)

## Install

Windows 10 or 11, either way (not both: they are separate apps with separate
settings):

- **[Microsoft Store](https://apps.microsoft.com/detail/9nl0ssqdcn3h)**: signed by
  Microsoft, updates on its own, and installs on work laptops that block unsigned
  programs; IT can deploy it with Intune. `winget install 9NL0SSQDCN3H --source msstore`
  installs this version; the first time, winget asks you to accept the Store's terms.
  A new version reaches the Store after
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
| Notes open in a window | `pinned-notes.json`, next to `config.json` |
| Error log | `%LOCALAPPDATA%\dev.tuck.app\logs` (Manage, Settings, Open log folder) |

The Store version keeps settings and the log in its package folder
(`%LOCALAPPDATA%\Packages\…\LocalCache`) and removes them when uninstalled.

Upgrading keeps everything. Uninstalling (Settings, Apps) removes the app and its
startup entry but never the vault or notes in Documents; ticking "delete application
data" also removes the settings and the log.

</details>

## Roadmap

0.9.0 pins notes on top of your other apps, like sticky notes, and adds a light
or dark theme setting. 0.8.1 made notes feel like a modern note app: tables, a
`/` menu for headings, lists and code, links that open with Ctrl+click,
checklist progress on headings, and a list grouped by day.

Next (tentative):

- **Later:** export a branch as `.env` lines, JSON or CSV, and import them; drag
  and drop and bulk edits; macOS. Further off: templates, splitting JSON and
  `.env` values into items.

Full list in [docs/SPEC.md](docs/SPEC.md#scope-v1-vs-later); vote or comment on the
[issues](https://github.com/kishanDoshi8/tuck/issues).

## How it's built

- A pure Rust core ([`crates/tuck-core`](crates/tuck-core)): keys, the save grammar,
  type detection, fuzzy search and the vault. A Tauri 2 app with a React and
  TypeScript frontend, which never receives a secret value unless you reveal it.
- The vault is a standard KeePass (KDBX 4) file, read and written with the
  `keepass` crate: no custom cryptography, and no network code anywhere.
- Clipboard history exclusion, auto-paste, Windows Hello and the session lock use
  the Windows APIs directly.
- Design: [docs/SPEC.md](docs/SPEC.md) and the decision records in
  [docs/decisions](docs/decisions). Security model: [SECURITY.md](SECURITY.md).
  Privacy: [PRIVACY.md](PRIVACY.md).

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

See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and tests.

## License

[MIT](LICENSE)
