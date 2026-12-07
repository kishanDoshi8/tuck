# Release checklist

A manual test of the installer before a release is published, on Windows 10 or
11 (step 2 of CONTRIBUTING.md, "Releasing"). Use a fresh Windows user or a
virtual machine, and only fake data: keys like `stripe.test.secret_key`, values
like `fake-password-123` and `https://example.com`. Takes about 20 minutes.

Write down anything that fails, then fix it and rehearse again before tagging.

## Install

- [ ] The installer's SHA-256 matches `SHA256SUMS.txt` from the same run.
- [ ] It installs (SmartScreen warns: "More info", "Run anyway") and tuck starts
      with its tray icon.
- [ ] `THIRD-PARTY-NOTICES.txt` is in the install folder, next to `tuck.exe`.
- [ ] The first unlock creates a vault in `Documents\tuck` with a fake master
      password.

## Save and find

- [ ] Copy `fake-password-123`, press Ctrl+Alt+J, type `demo.local.password`,
      Enter: the item is saved as a secret and the clipboard is cleared.
- [ ] Save `https://example.com` as `demo.docs.url @2h`: it shows the type URL
      and the expiry.
- [ ] Ctrl+Alt+K, `demo.pw` finds `demo.local.password`; `url:` and `*` filter
      as expected.
- [ ] Enter copies the value; it is not in Win+V history and is cleared after
      30 seconds.
- [ ] Shift+Enter pastes into the window that was in front (Notepad) and leaves
      the clipboard as it was.
- [ ] Ctrl+R reveals a secret for about 10 seconds.

## Manage

- [ ] Ctrl+O opens the management window: edit a value, rename a key, delete an
      item, and save two items with quick add.
- [ ] Settings: change a hotkey; Shift plus a letter is refused.
- [ ] Start with Windows is on; after signing out and in, tuck runs.
- [ ] Windows Hello (if the machine has it) unlocks after Windows lock.
- [ ] "Open log folder" opens a log without values or key names.

## Lock and restart

- [ ] Windows lock (Win+L) locks tuck; unlocking again works.
- [ ] Starting tuck a second time opens the running copy's popup.
- [ ] Quitting from the tray clears a value tuck put on the clipboard.
- [ ] The vault opens in KeePassXC with the same master password, and an
      edited item shows its earlier version in the history.

## Uninstall

- [ ] Uninstalling removes the app and its startup entry, and keeps
      `Documents\tuck`.
- [ ] Installing again opens the same vault.
