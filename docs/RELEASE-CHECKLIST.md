# Release checklist

A manual test of the installer before a release is published, on Windows 10 or
11 (step 2 of CONTRIBUTING.md, "Releasing"). Use a fresh Windows user or a
virtual machine, and only fake data: keys like `stripe.test.secret_key`, values
like `fake-password-123` and `https://example.com`. Takes about 30 minutes.

Write down anything that fails, then fix it and rehearse again before tagging.

## Install

- [ ] The installer's SHA-256 matches `SHA256SUMS.txt` from the same run.
- [ ] It installs (SmartScreen warns: "More info", "Run anyway") and tuck starts
      with its tray icon.
- [ ] `THIRD-PARTY-NOTICES.txt` is in the install folder, next to `tuck.exe`.
- [ ] The first unlock creates a vault in `Documents\tuck` with a fake master
      password.
- [ ] The create form says a forgotten password cannot be recovered; after
      creating, Search shows "Get started" with the real hotkeys, and it is gone
      after the first save.

## Save and find

- [ ] Copy `fake-password-123`, press Ctrl+Alt+J, type `demo.local.password`,
      Enter: the item is saved as a secret and the clipboard is cleared.
- [ ] Save `https://example.com` as `demo.docs.url @2h #docs`: it shows the type
      URL, the expiry and `#docs`; the item has the alias `docs`.
- [ ] Select `fake-password-789` in Notepad (don't copy it), press Ctrl+Alt+J:
      the save box shows it, and Win+V history does not. With the setting off
      in Settings, the clipboard is used instead.
- [ ] In the save box, type `demo.locl.`: a suggestion offers `demo.local.`
      ("instead of locl"); → takes it and keeps `*` and `@2h` typed after the
      key. Enter without → saves exactly what was typed.
- [ ] Ctrl+Alt+K, `demo.pw` finds `demo.local.password`; `url:`, `*` and `#doc`
      filter as expected.
- [ ] Enter copies the value; it is not in Win+V history and is cleared after
      30 seconds.
- [ ] Shift+Enter pastes into the window that was in front (Notepad); the value
      is also on the clipboard (Ctrl+V pastes it again) and is cleared after 30
      seconds. In an app that loses its field focus (an API client built on a
      browser engine), Ctrl+V after Shift+Enter pastes the value.
- [ ] Settings, "Enter pastes": Enter now pastes and Shift+Enter copies; the
      legend and the Ctrl+/ list say so. Opened from the tray, Enter copies.
- [ ] Ctrl+R reveals a secret for about 10 seconds.
- [ ] Search `demo`, pick the second result with ↓ and Enter. Search `demo`
      again: that item is first, marked "picked for demo". Settings, Search
      history, Forget: the order is back as before.
- [ ] Search `demo pasword`: no main results, a Close matches section lists
      `demo.local.password` with the loosely matched letters underlined, and
      nothing is selected (Enter does nothing); ↓ then Enter copies it.
- [ ] Copy `fake-password-456`, Ctrl+Alt+J, type `demo.local.password`: the
      Replaces line is masked; Ctrl+R shows `fake-password-123`, then
      Ctrl+Enter replaces it.

## Views and notes

- [ ] Ctrl+Tab and Ctrl+Shift+Tab switch between Search, Save and Notes, and
      each keeps what was typed; the hotkey of the view showing closes the popup.
- [ ] Ctrl+/ lists the shortcuts; Esc goes back to the view and the popup
      stays open; a second Esc closes it.
- [ ] Task Manager, tuck's WebView2 processes: their memory drops a few
      seconds after the popup hides, and the hotkey still opens it at once.
- [ ] In Save, Ctrl+Shift+Enter saves and stays open with the key at its
      parent (`demo.local.`); a second value saves the same way.
- [ ] Ctrl+Alt+N opens Notes while the vault is locked, and it says Not
      encrypted. Typing saves within a second: the file appears in
      `Documents\tuck\notes` and opens in Notepad.
- [ ] Ctrl+N starts a new note. Ctrl+L lists both, the filter finds one by a
      word of its text, and Del (asking first) moves one to `notes\deleted`.
- [ ] Paste `DB_PASSWORD=fake-password-123` into a note: the bar offers to move
      it. Ctrl+Enter, `demo.local.db_password`, Enter: the item is in the vault
      and the note shows the chip `demo.local.db_password`. The file holds
      `[[demo.local.db_password]]`, never the password.
- [ ] In a note, type `@demo` and pick a key with Enter: it shows as a chip.
      Clicking it copies the value (Win+V history does not show it). Backspace
      after it selects it first, then removes it.
- [ ] Type `# Plan`, `- one`, Enter, `1. a`, Enter, Tab, `[] done`, Ctrl+Enter:
      a heading, a bullet, a numbered sub point shown as `a.` and a ticked
      box, with no Markdown marks showing. The header button turns formatting
      off and on; Notepad shows the same text (`1.`, not `a.`).
- [ ] Type a fence (three backticks and `json`), Enter: the closing fence
      appears. Paste an indented JSON object from an editor: it lines up;
      Ctrl+Z shows it as pasted; Ctrl+Shift+F lays it out. Click Copy on the
      block's bar and paste in Notepad: the code; Win+V history does not show
      it. Ctrl+Shift+C in the block does the same (and opens no developer
      tools). Delete the opening fence line: the closing fence goes too.
- [ ] Type `@` on the last line of a full note: the key list opens above the
      cursor, whole.
- [ ] Ctrl+D opens a note in its own window: it has a taskbar button and is in
      Alt+Tab, and the list marks the note "in window". Ctrl+P in the popup only
      shows the hint about Ctrl+D.
- [ ] Ctrl+P in the window pins it: click and type in a browser, an editor and a
      maximized app, and the note stays on top without taking the focus. The
      popup opens above it. Ctrl+P again: other windows cover it as usual.
- [ ] Maximize a note window and pin it: it goes back to its normal size.
      Maximize it while pinned: it is unpinned.
- [ ] Move and resize two note windows, pin one, quit tuck from the tray, start it
      again: both reopen in the same place and size, only the pinned one on top,
      with nothing typed lost.
- [ ] Ctrl+W in the window (or its X) closes it. After a restart it stays closed.
- [ ] Update from 0.8.1 with a pinned note: it reopens as a window, not on top.

## Manage

- [ ] Ctrl+O opens the management window: edit a value, rename a key, delete an
      item, and save two items with quick add.
- [ ] Delete an item: the bar offers Undo, and Ctrl+Z brings it back with its
      history and an alias it had. Delete again, save another item: the bar goes
      away.
- [ ] Select a branch: its items are listed with secrets masked; Copy on a row
      copies it; **Add item here** opens Quick add with the branch typed in.
- [ ] Settings, Theme: with Windows in dark mode, choose Light: the management
      window, its title bar, an open note window and the popup all turn light at
      once, and are still light after a restart. Set it back to follow Windows:
      they follow a change in Windows.
- [ ] Settings: change a hotkey; Shift plus a letter is refused.
- [ ] Settings, Security, Clear the clipboard after: choose 10 s. Copy an
      item: the notice says "clears in 10 s" and the clipboard is empty 10
      seconds later. Set it back to 30 s.
- [ ] Save `demo.old.token` with `@1m` and wait two minutes. Settings,
      Security, Delete expired items: turn it on with 1 day: nothing is
      asked. Its details say when it will be deleted. Edit its expiry to
      `2020-01-01`, then lock and unlock: it is gone, and the management
      window says "Deleted the expired item" with Undo, which brings it
      back. Turn the setting off.
- [ ] Copy `fake-history-value-123` in Notepad, press Ctrl+Alt+J, save it as
      `demo.local.history`: the confirmation says "removed from clipboard
      history", and Win+V no longer lists it. Repeat by selecting it instead
      of copying. With clipboard history off, saving works and says nothing
      about history.
- [ ] Settings, Notes folder, Choose…: the folder dialog opens in the notes
      folder; pick another: the path changes and a new note is written there.
      Set it back.
- [ ] Settings, Vault file, Move…: pick an empty folder, confirm. The vault
      and its backups are there and gone from the old folder; tuck stays
      unlocked, saving works, and after a restart it opens from the new place.
      Move… again to a folder that has a `vault.kdbx`: refused, nothing moved.
      Move it back.
- [ ] Settings, Vault file, Choose…: picking a text file renamed to `.kdbx` is
      refused; picking another vault offers the restart. Choose the old one
      again.
- [ ] Settings, Abbreviations, Edit…: add `stg` for `staging`, Ctrl+S. In the
      popup, `demo stg` finds an item under `demo.staging`. Adding `pw` again
      is refused with the reason on the row. Lock and unlock: the row is
      still there.
- [ ] Settings, Master password: a wrong current password is refused. Change it to
      `fake-password-456`: only `vault.backup-1` is left next to the vault, lock
      (tray) and unlock with the new password; the old one is refused.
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
