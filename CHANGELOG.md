# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/) (before 1.0, minor versions may break
things).

## [Unreleased]

### Added

- A Microsoft Store (MSIX) package, built by the release workflow and signed by
  Microsoft when published, so tuck installs on machines that block unsigned
  programs. In the Store build, Start with Windows uses a startup task. See
  docs/RELEASING-STORE.md.
- The release workflow can be run by hand to build both packages without a release.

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

### Changed

- New vaults are created in `Documents\tuck`, outside the app data folder that the
  uninstaller can delete.
- Copying an item no longer rotates the vault's five rolling backups, so they keep
  real edits.
- If config.json has an error, tuck starts with default settings and shows the
  problem instead of not starting.
- Release builds are made by a build job without write access, then attested and
  drafted by a separate job.

### Fixed

- Locking from the popup now also locks an open management window.
- A Windows lock during an unlock no longer leaves the vault open.
- A value put back on the clipboard after auto-paste is now cleared like any copy.
- A failed save no longer leaves a temporary copy of the vault behind.
- Settings errors no longer quote stored key names.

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

[Unreleased]: https://github.com/kishanDoshi8/tuck/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/kishanDoshi8/tuck/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kishanDoshi8/tuck/releases/tag/v0.1.0
