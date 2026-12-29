# Privacy policy

Last updated: 29 December 2026

tuck is a local-only vault for developer credentials and snippets. It does not
collect, send or share any data.

## What tuck stores, and where

Everything stays on your computer:

- **Your vault:** the items you save, encrypted in a KeePass (KDBX 4) file, by
  default `Documents\tuck\vault.kdbx`, plus up to five backups next to it. Only your
  master password opens it.
- **Your notes:** plain Markdown files, by default in `Documents\tuck\notes`. They are
  **not encrypted**: anyone who can read your files can read them. Deleted notes move
  to a `deleted` folder inside it, which tuck never empties.
- **Settings:** `config.json` in tuck's app data folder.
- **Error log:** `tuck.log` in tuck's app data folder, at most about 2 MB. It records
  startup, locks and errors, never your values or key names.

You can delete any of these at any time. Uninstalling tuck removes the app; the vault
and notes in Documents are kept unless you delete them.

If your Documents folder is synced, for example by OneDrive, that service also uploads
the vault (still encrypted) and your notes (readable). tuck does not do this itself;
you can choose other folders in Settings.

## What tuck sends

Nothing. tuck has no network code: no accounts, no sync, no analytics, no telemetry,
no crash reporting and no update checks. Values you copy or paste with tuck go only
to the Windows clipboard and are marked to stay out of clipboard history and cloud
clipboard sync.

When you press the save hotkey, tuck reads the text selected in the app you are in,
to fill in the value. In some apps it does this by pressing the copy shortcut and
then putting your clipboard back. It reads nothing else, and only then; Settings
can turn this off.

## Third parties

tuck itself shares nothing with anyone. Windows components it relies on follow
Microsoft's own privacy terms:

- The **Microsoft Store** and Windows may collect install and crash data under your
  Windows diagnostic data settings, including Windows Error Reporting crash reports.
  These are controlled by Windows, not by tuck; you can limit them in Settings,
  Privacy & security, Diagnostics & feedback.
- **Microsoft Edge WebView2**, which draws tuck's windows, follows your Windows and
  Edge diagnostic data settings. tuck's windows load only tuck's own built-in pages.
- **Windows Hello**, if you turn on quick unlock, is handled entirely by Windows.

See the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement).

## Children

tuck collects no personal data from anyone, including children.

## Changes

Changes to this policy are made in this file; its history is public in this
repository. The same text is published at
<https://tuck.kishandoshi.me/privacy.html>, which the Microsoft Store listing links
to; change both together.

## Contact

Open an issue at <https://github.com/kishanDoshi8/tuck/issues>. For security
problems, see [SECURITY.md](SECURITY.md).
