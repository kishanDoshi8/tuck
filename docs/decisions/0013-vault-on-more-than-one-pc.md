# 0013. One vault on more than one PC, through a folder the user syncs

- Status: accepted
- Date: 2026-12-28

## Context

People who use tuck on a work PC and a laptop want the same vault on both. The
project rules out the usual answer: no servers, no accounts, no network code,
nobody's data in our hands.

The vault is already one encrypted file, and many users already have an app that
syncs a folder. Moving the vault there works today, with one weakness: when the
file changed on disk since it was opened, tuck refuses to save
(`StoreError::ChangedOnDisk`) and the user has to lock, unlock and make the
change again. That protects the data, but it is not usable every day on two PCs.

What sync apps do to a file shapes the design:

- They copy whole files, at a time tuck does not control.
- When both PCs changed the file, some keep both versions, the second as a
  **conflict copy** next to the vault. Others keep only the last one written.
- They can hold the file open, or show it before it is complete.

Every KDBX entry has a UUID, a modification time and a history, and the file
records deletions. The `keepass` crate (0.18.6) can merge two versions of a
database with these, behind a feature named `_merge`.

## Decision

The user keeps the vault in a folder they sync with any app they like. **tuck
merges changes from the other PC instead of refusing to save.** It does not
sync, sign in to anything or use the network.

This applies to every vault. There is no "sync mode": tuck cannot reliably tell
whether a folder is synced, and merging is also better than refusing after an
edit in another KeePass app.

### Two files

- **Vault file:** the file the user chose, in the synced folder. Every PC reads
  and writes it.
- **Local copy:** the vault as this PC last had it, in tuck's local app data. It
  is encrypted with the same master password and never synced.

The local copy covers the sync apps that keep only the last file written. If the
other PC's file replaces ours, our changes are still in the local copy, and the
next merge puts them back.

The rolling backups move there too. Next to the vault, two PCs would rotate the
same five file names and cause conflicts of their own.

### When tuck reads the vault file again

- **On unlock.** If the vault file is the one this PC last merged, only the
  local copy is opened: one key derivation, as today. Otherwise both are
  opened and merged.
- **While unlocked**, when the popup opens and on the existing 5-second check:
  size and modification time first, the contents only if those changed. The
  popup shows the items it has and updates them when the merge is done.
- **Before every change**, including automatic deletion of expired items. The
  merge comes first and the change second, so an item deleted, renamed or
  extended on the other PC is seen before the change is made. "This key exists"
  is then the normal save question, not a clash to repair later.

A file that cannot be read may be half written. tuck keeps the vault it has and
tries again; only a file that has stayed the same for two checks is reported.
**tuck never overwrites a vault file it could not read.**

### How versions merge

- **Direction:** the vault file is always the base and this PC's version is
  merged into it. Ties then resolve the same way on every PC. The vault file is
  written only if the merge added something to it; otherwise two PCs could keep
  rewriting the file for each other.
- **Same item changed on both:** the later change wins, by modification time.
  The other version goes into the item's history, recoverable in another
  KeePass app within the history limit. Fields are not combined.
- **Deleted on one, changed on the other:** the later of the two wins. For
  something deleted on both, tuck keeps the later time. The crate keeps the
  earlier one, and an item deleted, brought back by an edit and deleted again
  could then return from a third PC.
- **Same vault only:** the root group's UUID must match. Two vaults created
  separately are not merged. The crate also assumes a shared root and would
  panic without one, so tuck checks before calling it.
- **Same key added on both PCs** while apart gives two items with one key, which
  tuck does not allow. If value and details are equal, the older item stays and
  the other is deleted. Otherwise the older keeps the key, and the other gets
  the next free `_2`, `_3` ending. "Older" is by creation time, then UUID, so
  every PC picks the same one. tuck names the renamed keys in a message. The
  rename is dated one second after the version it replaces, not now: with a fast
  clock on one PC, a rename dated now would lose the next merge, and the PCs
  would keep saving over each other.

### Changes to what the vault stores

- **Use counts, last use and picks** stop causing writes to the vault file. They
  are saved to the local copy, and reach the vault file with the next real
  change. When merging, tuck keeps the higher count and the later last use, and
  joins picks by query and item, keeping the one used last. The crate does none
  of this, so tuck does it afterwards.
- **Turning a setting off is stored, not removed.** The crate reads a missing
  setting as "never set" and copies it back from the other version. For **Delete
  expired items** that would turn deletion on again. Off becomes a stored value;
  versions of tuck before this change already read an unknown value as off.
- **Forget search history** stores when it was done, and older picks are dropped
  in every merge. Unlike a pick, forgetting is a reason to write the vault file.
- **A setting is dated after the value it replaces**, for the same reason as the
  rename above: a fast clock on one PC must not undo a later change.
- **Undo of a delete** puts back only the deleted items, with a modification
  time later than the deletion. Putting back the whole earlier vault, as before
  this change, would drop changes merged since, and the next merge would delete
  the items again. An item that another PC's later edit has already brought back
  stays as edited. If its key was taken meanwhile, the rule for equal keys above
  applies.
- **The abbreviation table** is one stored value: the later edit wins whole.

### Conflict copies

tuck looks in the vault's folder for `.kdbx` files whose name starts with the
vault's name, that open with the current key and have the same root UUID. It
asks before using one, because it may be a copy the user made on purpose:

> Another copy of this vault is in the folder: `vault-LAPTOP.kdbx`.
> **Merge and remove** / **Leave it**

Merge and remove merges it, saves, moves the copy to the local backups, and only
then removes it from the folder. "Leave it" is remembered for that file until it
changes. No other file is touched.

### Changing the master password

The other PC's key no longer opens the vault file. tuck there stops saving, says
"The master password was changed on another PC", and asks for the new one.

- **While unlocked**, it still has its items in memory: it merges them and
  saves under the new password.
- **On unlock**, the local copy still needs the old password. tuck offers to
  take it once, to bring over changes that exist only on this PC. The user can
  skip this; the local copy then stays as a backup.

Afterwards the local copy is saved under the new password and old backups on
that PC are deleted, as a password change does today. A conflict copy under
another password is left alone and named.

### Setting up the second PC

The first-run form gets **Use an existing vault…** next to creating one. It
opens the file dialog and then the unlock form, without a restart. Settings,
Vault file gets a short text: move the vault to a folder you sync, then choose
the same file on the other PC.

If the vault file is missing at start and there is a local copy, tuck says so
and offers to put the copy back or choose another file. It does not show the
create form, which would start a second, unrelated vault.

### Notes

Notes are not part of this. They are plain text (ADR 0005), and a synced notes
folder uploads them readable. Sharing them safely needs encryption, a decision
of its own. The text in Settings says that only the vault is covered.

## Security

- **The sync provider** can see the encrypted file, its size and when it
  changes. It cannot read items, keys or settings. KDBX 4 detects a modified
  file, and tuck refuses it.
- **An old file put back** by the provider, or by mistake, is merged with the
  local copy, so it does not undo changes this PC has seen. A PC without a local
  copy cannot tell.
- **The master password matters more.** Whoever gets the file can guess
  passwords offline for as long as they like. Argon2id makes each guess slow; it
  does not save a weak password. The setup text says this.
- **Changing the password does not reach old copies.** The provider's version
  history may keep files that open with the old password. After a leak, the
  values themselves must be replaced. The password form says this.
- **Messages and logs** contain counts, and the log never key names. The crate's
  merge log is not written to it.

## Alternatives considered

- **Our own sync server:** the best control over conflicts, but we would run a
  service and hold users' data, even if encrypted. Ruled out by the project.
- **Connecting to storage providers directly:** tuck could upload and detect
  conflicts itself. It needs network code, sign-in, stored access tokens, an app
  registration and an integration per provider. The user's sync app already does
  this. Worth another look only for mobile.
- **One file per PC in the folder,** each written by one PC and read by all:
  avoids conflict copies. But no file is "the vault" for another KeePass app,
  every file costs a key derivation, a password change has to reach all of them,
  and files of retired PCs stay behind. This is the fallback if conflict copies
  prove common in testing.
- **Lock file in the folder:** arrives as late as the vault does, so it cannot
  prevent anything, and a PC that crashed would block the other.
- **Reload instead of merging:** simpler, but loses whichever change arrives
  second.
- **Our own merge code:** no reliance on a feature that may change, but this is
  easy to get subtly wrong. It stays the fallback if `_merge` is removed.

## Consequences

- One vault on several PCs with no account, and the "no network code" promise
  stays true. "Nothing leaves your PC" does not, for users who choose this: the
  README, Store text, PRIVACY.md and SECURITY.md need new wording at release.
- Changes appear when the user's sync app delivers them, not at once. tuck
  cannot show whether the other PC is up to date.
- A PC with a wrong clock can win or lose a merge wrongly. The other version of
  an edited item is in its history; a wrongly deleted item is only in backups.
- **Restoring an old vault by replacing the file no longer sticks:** the merge
  brings the newer changes back. To go back on purpose, save the old version
  under a new name and choose that file on each PC.
- An encrypted copy and the backups live in local app data. They are lost on
  uninstall if app data is deleted; the vault file is not.
- When both versions differ, unlock and save take one more key derivation, about
  half a second.
- `_merge` must be enabled on `keepass`: no new dependency, but the underscore
  suggests it is not a stable interface. The version stays pinned, and our tests
  must cover what we rely on before each update.
- Merging works on whole files in `store`; `tuck-core` still knows nothing of
  sync apps or app data. The app passes in the local copy's path.

## Plan

Each step is a pull request that leaves tuck working. Steps 1 and 2 decide
whether the rest goes ahead. Both are built (`store/merge.rs`), but the app does
not merge yet and still refuses to save.

1. **Merge in `tuck-core`,** with fake vaults that diverged: both changed,
   deleted and changed, same key twice, renames, same second, different root,
   attachments and items from another KeePass app. Both PCs must end with the
   same items, and merging again must change nothing.
2. **Settings, undo and picks** as described above. Merging use counts is part
   of step 1; saving uses and picks only to the local copy is step 3.
3. **Local copy and backups** in app data, including moving existing backups.
4. **The app:** merge before a change, on unlock and while unlocked; messages;
   password changed elsewhere. Any full save ends the undo of a delete, so decide
   whether saving a merge should.
5. **Conflict copies.**
6. **Second PC setup,** then the user-facing docs.

Before release, a manual test on two PCs with at least two sync apps: edits
while offline, both PCs saving at once, a password change, and files the sync
app keeps online only.

## Open questions

- **Conflict copies:** always ask, as above, or merge by itself once testing
  shows the check is reliable? Asking is the safer start.
- **Same key twice:** is renaming to `_2` right, or should the user pick? The
  rename loses nothing and needs no answer while the user is busy.
- **Backups in app data:** easier to lose on uninstall than next to the vault.
  An alternative is a `backups` folder the user can choose.

## Related

- [ADR 0001](0001-use-kdbx.md): the vault file format.
- [ADR 0002](0002-unlock-policy.md): the kept password for Windows Hello.
- [ADR 0005](0005-plaintext-notes.md): why notes are plain files.
- [ADR 0009](0009-learn-from-picks-and-consistent-keys.md): picks, stored in the
  vault.
