# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/) (before 1.0, minor versions may break
things).

## [Unreleased]

### Added

- Notes: paste a screenshot or a copied picture and it shows in the note. It
  is saved as a file in the notes folder's `attachments` folder (not
  encrypted, like notes) and the note keeps a Markdown line pointing to it.
  Click the image to edit that line, or Ctrl+click to open the image in your
  image viewer. Images from the web are never loaded.

## [0.9.0] - 2026-12-29

### Added

- Settings: choose a light or dark theme, or keep following Windows (the
  default). It changes every window at once.
- Notes: a note in its own window can be pinned on top of other apps, like a
  sticky note, with Ctrl+P or the pin button in its header. The other apps work
  as usual. Maximizing the window unpins it.

### Changed

- Notes: opening a note in its own window, called pinning until now, is
  **Ctrl+D** or the "Open in window" button. In the window, Ctrl+P no longer
  closes it: it pins the note on top, and **Ctrl+W** closes it. Notes pinned in
  earlier versions come back as ordinary windows.
- Notes: a note window can be made as small as 240×160.

### Fixed

- Notes: when a note could not be saved, opening it in its own window dropped
  the unsaved text from the popup. It now stays there with the error.
- Host names with a port, like `smtp.example.com:587`, were sometimes taken for
  tokens and masked. They are plain text now.

## [0.8.1] - 2026-12-27

### Added

- Notes: web links are underlined, and Ctrl+click opens one in the default
  browser. Only http and https links open, so a note cannot start a program
  or open a file.
- Notes: type `/` at the start of a line for a menu of blocks: headings,
  checklist, bulleted and numbered lists, quote, code block, table and
  divider.
- Notes: a heading right above a checklist shows how many of its boxes are
  ticked (2/4), with a ring that fills.
- Notes: tables (`| Host | Port |` with a `| --- | --- |` row) are drawn as
  tables, and shown as text to edit while the cursor is in them.
- Notes: `~~strikethrough~~` and `==highlight==`, with Ctrl+Shift+X and
  Ctrl+Shift+H.
- Notes: the header shows when the note was last edited and its word count,
  and the notes list is grouped by Today, Yesterday, Previous 7 days and
  Earlier.

### Fixed

- Notes: a ticked checkbox showed no tick (a dark square) on some Windows
  versions. The tick and the progress ring are now drawn so every version
  shows them.

### Changed

- Notes: headings have clearer spacing, quotes and code blocks are rounded
  cards, code blocks have a title bar with a Copy icon, and selected text is
  tinted.

## [0.8.0] - 2026-12-20

### Added

- Saving a value you copied (or selected) also removes it from Windows
  clipboard history (Win+V), so the plain copy does not stay there once the
  value is in the vault. The save confirmation says so (#11).
- Settings, Security: **Delete expired items** deletes an item 1, 7, 30 or
  90 days after it expires, when tuck is unlocked. Off by default; turning
  it on says how many items it deletes now and asks first. The management
  window shows what was deleted with **Undo**, and item details say when an
  expired item will go (#24).

### Changed

- Notes look more modern: formatted notes use the UI font with more line
  spacing (code and key chips stay monospace), headings have a size scale,
  checkboxes are rounded with a drawn tick, quotes and code blocks are soft
  cards, and the notes list shows bold titles in roomier rows.

## [0.7.0] - 2026-12-20

### Added

- Settings: **Choose…** next to the vault file and the notes folder opens
  the Windows file or folder dialog, instead of typing a path. A vault file
  picked or typed is checked to be a KDBX 4 vault before it is used.
- Settings: **Move…** moves the vault and its backups to another folder
  (a synced one, say), and tuck keeps using it there at once. Every file is
  copied and checked before the old ones are deleted, so a failed move
  changes nothing.

## [0.6.0] - 2026-12-17

### Added

- Settings: edit the abbreviation table. Search, Abbreviations, Edit…
  lists the built-in rows (pw for password, db for database, ...) and
  your own. Add the words your vault uses (stg for staging, prod for
  production), mark a word secret so keys with it are saved as secrets,
  turn a built-in row off or copy it to change it, and try a word to see
  what it finds. Search, close matches, save suggestions and the secrets
  nudge use the table at once. Built-in rows added in later versions still
  arrive, marked new (docs/decisions/0011).
- Settings, Security: choose how long a copied value stays on the
  clipboard: 10 seconds to 5 minutes (30 seconds by default). It is kept in
  the vault, and copy confirmations say the time ("clears in 2 min").

### Fixed

- A damaged abbreviation table in the vault no longer stops search and
  saving: the built-in table is used instead.

## [0.5.0] - 2026-12-16

### Added

- Search: close matches. When a search finds little, a "Close matches"
  section lists items one typo away (`postgers` finds postgres), that use a
  shorter word (`production` finds stripe.prod), that have the dotted words
  in another order, or that match all but one of three or more words. The
  letters that matched loosely are underlined. With only close matches,
  nothing is selected, so Enter never uses a guess; ↓ picks one
  (docs/decisions/0010).
- Save: key suggestions follow the words your vault already uses. A new
  segment close to one in use gets a correction ("stripe.prod. · instead
  of production · 12 items"), and after a parent and `.` the box suggests
  the fields sibling items have (acme.prod has client_secret, so
  acme.staging. offers it) and fields that fit the value (url, host,
  password). Enter still saves exactly what you typed; → takes a
  suggestion and keeps `*`, `@2h` and `#alias` (docs/decisions/0009).
- Search learns from what you pick. Copying or pasting a result records the
  words you typed and the item; next time, items you picked for those words
  (or the start of them, in any order) come first, marked "picked for …". An
  exact key still wins, every match still shows, and old picks fade after a
  month or so. The history is kept encrypted in the vault; Settings, Search
  history, Forget drops it (docs/decisions/0009).
- Settings: "Enter pastes" swaps Enter and Shift+Enter in Search.
- Save: the save hotkey takes the text selected in the app you are in, so
  you don't have to copy it first. tuck reads it through Windows UI
  Automation, which keeps it off the clipboard; in apps that don't allow that
  it presses Ctrl+Insert and puts your clipboard back. Without a selection
  the clipboard is used as before. Settings can turn it off
  (docs/decisions/0008-save-from-selection.md).

### Changed

- Search: among equally good matches, the item you use most, fading with
  time, comes first instead of the one used last.
- Search: auto-paste (Shift+Enter) also copies the value, as Enter does
  (kept out of clipboard history, cleared after 30 seconds), instead of
  putting the previous clipboard text back. When an app takes the focus
  back but not into its field, the value is one Ctrl+V away. Opened from
  the tray, it copies and closes.
- Search: words separated by spaces are the way to search, in any order
  (`stripe sec`, `pw postgres`). Several words now match together, each on
  its own part of the key, and rank exactly as the dotted query
  (`postgres.pw`) does; an item where they only match one by one (both in
  one part, or in a comment) comes after those. The search box, its hint and
  the getting-started guide teach spaces; dots still keep the order.
- Settings: redesigned. Settings are grouped by what they change (Hotkeys,
  Search, Save box, Notes, Security, App), one row each with a plain
  sentence on what it does, and on/off settings are switches. The master
  password form opens from a Change… button.
- Popup and management window retouched: keyboard focus in the tree marks
  the selected row instead of framing the whole list; the item count moves
  to the left of the sidebar footer; an item's Secret setting is a switch;
  the comment box is full width; the branch rename shows a real key from the
  branch as its example; the Ctrl+Tab hint says what it does; shorter search
  placeholders; clearer empty-state wording.

## [0.4.0] - 2026-12-13

### Added

- Notes: Markdown formatted as you type, with the marks hidden: headings,
  bullets (dot, ring, square by level), numbered lists (1, a, i by level),
  checkboxes (click or Ctrl+Enter to tick), quotes, rules, bold, italic,
  inline code and code blocks. Inline marks show next to the cursor;
  Backspace at the start of a list item or heading makes it plain text.
  Enter continues a list, Tab makes a sub point and Shift+Tab moves it back;
  `[] ` makes a checkbox. Tab and Shift+Tab indent and outdent selected
  lines, Ctrl+B and Ctrl+I toggle bold and italic, Alt+Up and Alt+Down move
  lines. Shift+Enter continues a quote or adds a line inside a list item;
  Ctrl+Enter works on all selected lines. Empty headings and quotes show a
  hint. A button in the notes header and a setting turn the formatting off;
  the helpers work either way.
- Notes: code blocks. Enter keeps the indent and closes a new fence;
  pasted code is fitted to the block (Ctrl+Z brings back the paste as it
  was); Ctrl+Shift+F lays out JSON, keeping numbers as written; a Copy
  button on the block's bar, or Ctrl+Shift+C, copies it, kept out of
  clipboard history. Removing a block's opening fence removes its closing
  fence too, and Backspace at the start of the code removes both.
- Notes: vault keys as chips. Type `@` or `[[` to pick a key from the vault;
  it shows as a chip, and clicking it copies the value. Backspace selects a
  chip before removing it. The file keeps `[[key]]`, and a secret moved to
  the vault from a note now leaves a chip (older `→ vault:` pointers show as
  chips too).
- Save: `#name` after the key adds an alias, another name search finds the
  item by (`stripe.test.secret_key #billing #pay`). Works in the popup, Quick
  add and when saving from a note. Replacing an item adds to its aliases.
- Search: `#billing` keeps only items with an alias starting with "billing".
  Plain `billing` still finds aliases too.

### Changed

- Notes: the text field is now a CodeMirror editor. Files are still saved
  exactly as typed; the formatting and chips are only drawn over the text.
- Tags, planned for 0.4.0, are dropped: an alias several items share does
  the same job (docs/decisions/0006-aliases-not-tags.md).

## [0.3.4] - 2026-12-12

### Added

- Settings: change the master password. It needs the current one; the rolling
  backups, which still open with the old password, are replaced by one backup
  under the new password.
- Manage: undo a delete. After deleting an item, a bar offers Undo (Ctrl+Z)
  until anything else is saved; it brings the item back exactly as it was.
- Settings: a tip under the hotkeys suggests one-handed hotkeys such as
  Ctrl+` (the key under Esc), and says what they take away from other apps.

## [0.3.3] - 2026-12-11

0.3.2 was tagged but never built or released (the tag was on a commit that
still said 0.3.1). Its change, the first-run guide, is part of this release.

### Added

- First run: while the vault is empty, the popup and the management window show
  a short "Get started" guide with your own hotkeys, and the create-vault form
  says a forgotten master password cannot be recovered.

### Fixed

- Popup: an Esc that goes back (from the shortcut list, or keeping a pasted
  secret in a note) no longer also closes the popup right after. One press
  does one thing, even held down; press Esc again to close.
- Popup and note windows: clicking a message, a legend or empty space no longer
  takes focus from the field, so Esc does what that field says (for example,
  keeping a pasted secret in the note) instead of closing the popup.

### Changed

- Copying an item no longer rewrites the vault file each time. Each write runs
  the key derivation again (about half a second and 64 MiB); last-used times
  are now saved after 30 seconds without use, when the vault locks, or when
  tuck quits.
- The hidden popup asks WebView2 to trim its memory until the next hotkey
  opens it.
- Search does less work per keystroke in large vaults, the popup no longer
  loads the management window's code, and the app binary is about a third
  smaller.

## [0.3.1] - 2026-12-09

### Added

- Save: when the key already exists, Ctrl+R shows the value it would replace
  for 10 seconds (the whole value, also for a secret), so you can check it
  before overwriting.
- Manage: selecting a branch shows its items at a glance (type, preview or
  masked secret, last used, expiry) with a Copy button on each row, a summary
  (secrets, expired, expiring soon, unused for 90 days) and **Add item here**.

### Changed

- The app's description in Windows (installer and Store package) says what it is
  for: "Save and find keys, IPs, commands and notes with one hotkey."

## [0.3.0] - 2026-12-09

### Added

- Notes: a plain text scratchpad in the popup, saved as you type as Markdown
  files in `Documents\tuck\notes`. Ctrl+Alt+N (or Notes in the tray menu)
  opens the last edited note; Ctrl+N starts a new one. Notes work while the
  vault is locked and are not encrypted, which the view says (ADR 0005). The
  notes hotkey can be changed in Settings.
- The notes list: Ctrl+L in Notes lists every note, newest first, with a box
  that filters by title and text. Enter opens a note; Del moves it to the
  `deleted` folder in the notes folder, after asking.
- Secrets in notes: pasting a secret (a token, a password line, a connection
  string with a password) into a note offers to move it into the vault, leaving
  `→ vault: <key>` in its place. The note is not saved until you choose.
- The notes folder can be changed in Settings, at once.
- Pinned notes: Ctrl+P in Notes (or the pin button) opens the note in its own
  window, with a taskbar button and an entry in Alt+Tab. Closing the window
  (or Ctrl+P there) saves the note and unpins it. The notes list marks pinned
  notes, and Enter on one brings its window to the front.
- Pinned notes reopen when tuck starts, at the size and place their windows
  had. Quitting keeps them pinned; closing a note's window unpins it.
- Popup views: Search and Save are now views of one popup, named in a strip at
  the top. Ctrl+Tab and Ctrl+Shift+Tab switch between them, and so do the
  hotkeys while the popup is open. Each view keeps what was typed until the
  popup closes.
- Ctrl+/ (or clicking "Shortcuts") lists every shortcut of the current view,
  those for all views and the hotkeys.
- Save and add another: Ctrl+Shift+Enter in the Save view saves the item and
  keeps the popup open, with the value cleared and the key left at its parent
  (`acme.staging.`), so several items can be saved in a row.
- A glossary in the spec: each word (item, key, value, shortcut, hotkey, ...)
  means one thing.

### Changed

- While the vault opens, a turning ring replaces the lock and the title says
  "Opening your vault…", so the wait is easy to see.
- Deleting a note asks in red, with the note outlined, so it is not missed.
- While a note has changes not saved yet, its note icon turns into a small
  grey ring, instead of the words Saved, Editing and Saving.
- Quick add in the management window has more room under the help text and the suggested keys.
- Starting tuck yourself (the first run, the Start menu) now opens the popup,
  so it is clear tuck is running: the create-vault form on the first run.
  Starting at Windows sign-in still stays in the tray.
- An item's "note" is now called its comment, so "note" only means a note in
  the Notes view. Vaults are unchanged: it is still KeePass's Notes field.
- The legends at the bottom of the popup show at most three shortcuts, only
  those that apply right then (Reveal when a hidden secret is selected, Replace
  when the key exists); the shortcut list has the rest.
- Settings names the hotkeys after the views they open: Search, Save and Notes.

### Fixed

- Changing a hotkey in Settings when config.json could not be written kept the
  new hotkey until restart; the old one is now restored and the error shown.

## [0.2.1] - 2026-12-08

### Fixed

- Pinned note windows no longer delay the idle lock each time they get the
  focus.
- Two quick pastes into a note (a secret, then plain text) could save the
  secret to the note file while the move-to-vault bar was still showing.
- Pinning the same note twice in quick succession could open two windows on
  one file.
- An edit that also renames an item stored two versions in its history.
  Renaming a branch now keeps each item's old key in its history, like a
  single rename.
- A copy or paste that worked could show an error when tuck could not record
  the use (the vault file locked by sync).
- Changing one hotkey in Settings hid the warning about another hotkey that
  could not be registered at startup.
- Settings could not record a function key on its own (F9) as a hotkey.
- Clicking a suggested key in the save popup dropped a leading `*` or `!`.
- An alias that is not shaped like a key (`billing db`) could never be found.
- Locking from the popup or the management window showed nothing when it
  failed. The "in OneDrive" note warning missed a notes path typed in other
  letter case. The "Replaces" line in the save popup is masked as other
  secrets are.
- Creating a vault: pressing Enter after typing the master password twice did
  nothing, so a new vault could not be created from the keyboard. Enter in the
  first field now moves to the second, and Enter there creates the vault.

## [0.2.0] - 2026-12-07

Release candidate for 1.0, for a week of testing.

### Added

- Quick add in the management window: save items one after another without the
  save hotkey; the key keeps its parent between saves.
- Start with Windows (on by default, in Settings), once a vault exists.
- Only one copy of tuck runs; starting it again opens the running copy's popup.
- A small error log with an "Open log folder" button in Settings. It never holds
  values or key names.
- The tuck icon.
- THIRD-PARTY-NOTICES.txt, installed next to tuck.exe: the licenses of the
  libraries tuck includes.
- A Microsoft Store (MSIX) package, built by the release workflow and signed by
  Microsoft when published, so tuck installs on machines that block unsigned
  programs. In the Store build, Start with Windows uses a startup task. See
  docs/RELEASING-STORE.md.
- The release workflow can be run by hand to build both packages without a release.
- A run by hand can also rehearse the release job (no attestation, no release),
  and docs/RELEASE-CHECKLIST.md lists the manual test of an installer.
- Editing or renaming an item keeps its previous version in the vault's KeePass
  history (up to 10), so an overwritten value can be recovered in KeePassXC.

### Changed

- New vaults are created in `Documents\tuck`, outside the app data folder that the
  uninstaller can delete.
- Copying an item no longer rotates the vault's five rolling backups, so they keep
  real edits.
- If config.json has an error, tuck starts with default settings and shows the
  problem instead of not starting.
- Release builds are made by a build job without write access, then attested and
  drafted by a separate job.
- Values that hold a secret among other text are now secret: URLs with a
  password (`smtp://user:pw@host`), `.env` lines, JSON and commands with a
  secret-named field (`DB_PASSWORD=`, `"clientSecret"`, `--token=`, `mysql -p…`).
- When a search word could match more than one part of a key, the best match is
  used, so items rank where they should.
- `@` durations are limited to 100 years.
- The popup and management windows get only the app permissions they use.
- CI and releases fail if `Cargo.lock` is out of date. A release tag also
  fails without a CHANGELOG section for its version, or with only some of the
  Store identity variables set.
- The `secret:` type filter is now `token:`, so the type is not confused with
  the secret flag (`*`). Vaults are unchanged: the type is still stored as
  `secret`.
- Badges and the type picker show readable type names (`PEM key`, `IP address`,
  `Env lines`); filter chips keep the filter names.
- Wording: items are "expired", not "stale"; messages say "the item with the
  key …"; errors start with a capital letter; Windows Hello errors no longer
  repeat "Windows Hello"; unlocking shows "Opening vault…"; the discard and
  delete buttons read "Discard" and "Delete".

### Fixed

- Locking from the popup now also locks an open management window.
- A Windows lock during an unlock no longer leaves the vault open.
- A value put back on the clipboard after auto-paste is now cleared like any copy.
- A failed save no longer leaves a temporary copy of the vault behind.
- Settings errors no longer quote stored key names.
- A very long expiry (such as `@99999w`), a token expiring after year 9999, or
  such a date in the vault no longer crashes tuck; dates are capped at the end
  of 9999.
- Pasting a URL into the search box searches for it instead of reporting
  "unknown filter https:".
- An address like `user:pw@example.com` is no longer shown as an email.
- The last-used time of an item survives a reopen when it is set on insert.
- A KDBX 3 vault is refused at unlock with a clear message instead of failing on
  the first save.
- Keys repeated in another case in a file edited in KeePassXC no longer make
  items unreachable; the later copies are ignored.
- Quitting tuck clears a value it copied from the clipboard, instead of leaving
  it there when the 30-second timer stops with the app.
- Two auto-pastes in quick succession no longer leave the first value on the
  clipboard.
- A change in the management window or save box whose save fails (the file is
  locked or changed on disk) is undone, instead of showing as done until the
  next unlock.
- A `config.json` without `vault_path`, or with a relative one, uses the vault
  folder in Documents instead of the folder tuck was started from.
- Restarting from Settings (after changing the vault) starts tuck again instead
  of quitting.
- Turning on Start with Windows shows why when Windows refuses it (for example,
  tuck turned off in Windows startup apps) instead of showing it as on.
- F5, Ctrl+P, the page's find bar, Alt+Left and the right-click page menu no
  longer act on tuck's windows like on a web page.
- Pressing Enter right after typing in the save box uses what was typed, not
  the check from a keystroke before.
- After a failed save, the key field keeps focus.
- Reopening the popup right after a save no longer closes it again.
- A hotkey of Shift plus a letter is refused: it would block typing that
  capital everywhere.
- Faint text (placeholders, paths, counts) is easier to read in both themes,
  and the popup's fields have names for screen readers.

## [0.1.0]

First pre-release, for Windows 10 and 11. Not audited; do not store real secrets yet.

### Added

- Quick save: copy a value, press Ctrl+Alt+J, type a dotted key such as
  `stripe.test.secret_key`, Enter. `*` / `!` mark a value secret or not, `@2h` or
  `@2027-03-31` sets an expiry.
- Find: Ctrl+Alt+K opens a popup with per-segment fuzzy search (`postgres.pw` finds
  `postgres.local.password`), an abbreviation table, ranked results and filters
  (`ip:`, `url:`, `cmd:`, `*` secrets, `@` expiring).
- Copy (auto-cleared after 30 seconds and kept out of clipboard history), auto-paste
  into the previous window (Shift+Enter), and reveal (Ctrl+R).
- Type detection for IPs, URLs, emails, JWTs, connection strings, keys, commands,
  JSON and `.env` lines; JWTs take their expiry from the `exp` claim.
- Encrypted KeePass KDBX 4 vault with a master password, unlock presets, locking on
  sleep, Windows lock and idle time, and optional Windows Hello quick unlock.
- Management window (tray menu or Ctrl+O): tree of keys, edit in place, rename,
  delete, and settings.

[Unreleased]: https://github.com/kishanDoshi8/tuck/compare/v0.9.0...HEAD
[0.9.0]: https://github.com/kishanDoshi8/tuck/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/kishanDoshi8/tuck/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/kishanDoshi8/tuck/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/kishanDoshi8/tuck/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/kishanDoshi8/tuck/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/kishanDoshi8/tuck/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/kishanDoshi8/tuck/compare/v0.3.4...v0.4.0
[0.3.4]: https://github.com/kishanDoshi8/tuck/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/kishanDoshi8/tuck/compare/v0.3.1...v0.3.3
[0.3.1]: https://github.com/kishanDoshi8/tuck/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/kishanDoshi8/tuck/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/kishanDoshi8/tuck/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/kishanDoshi8/tuck/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kishanDoshi8/tuck/releases/tag/v0.1.0
