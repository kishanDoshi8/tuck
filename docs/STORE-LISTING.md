# Microsoft Store listing

The text for the Partner Center listing, kept here so each submission uses the
same words as the README. Rules for this text:

- **No other companies' products.** Describe them by kind: messaging apps, note
  apps, password managers. Windows features (clipboard history, Windows Hello)
  are fine.
- **Only claims that are true of this release.** Notes are not encrypted;
  secrets are.
- **Fake values only** in any example.

The Store shows about the first three lines of the description before "More",
so the hook and the problem come first.

## Description

```
Stop messaging yourself passwords.

The API key is in a chat with yourself. The server IP is in a text file. The SSH command is somewhere in your note-taking app. When you need one, you search four apps, and every new one starts with "where do I save this?"

tuck is the one place for all of it, a hotkey away. Copy something, press Ctrl+Alt+J and give it a name like stripe.test.secret_key. Weeks later, press Ctrl+Alt+K, type a few letters (str sec), and it's on your clipboard, or pasted straight into the app you were in.

ONE HOTKEY TO SAVE
• Select a value, press one hotkey and give it a name; no need to copy it first. tuck recognises tokens, passwords, connection strings, URLs, IP addresses, emails and commands, and marks secrets for you.
• Add an expiry when you save: @2h, @30d or a date.

ONE HOTKEY TO FIND
• Type a few letters of each part of the name, in any order: pw postgres finds postgres.local.password.
• It learns which item you pick, and a typo still finds it.
• Teach it your own short words: stg for staging, prod for production.
• Filter by type (ip:, url:), by secrets (*) or by what expires (@).

NOTES FOR THE ROUGH STUFF
• Ctrl+Alt+N opens a scratchpad that saves as you type, as plain Markdown files you own.
• Headings, checklists and code blocks are formatted as you type, and the files stay plain Markdown.
• Type @ to put a vault key in a note; click it to copy the value.
• Paste a password into a note and tuck offers to move it into the encrypted vault.
• Open a note in its own window, and pin it on top of your other apps like a sticky note.

SECRETS STAY SECRET
• Everything you save goes into one encrypted file on your PC, in the open KeePass (KDBX 4) format, with rolling backups.
• Values you copy stay out of Windows clipboard history and cloud clipboard, and are cleared after 30 seconds, or the time you choose.
• By default it locks when Windows locks or sleeps, and Windows Hello can unlock it again.
• No account, no cloud, no telemetry. tuck has no network code at all.

Notes are plain text files and are not encrypted; the app says so.

Free and open source (MIT). How it's built, the security model and the design: github.com/kishanDoshi8/tuck
```

## Product features

Each line is one entry (Partner Center takes up to 20, 200 characters each):

```
Save any value with one hotkey and a short name
Find it again in a few keystrokes, from any app
Search that learns what you pick and forgives typos
Copy, or paste straight into the app you were in
Quick notes that save as you type, as plain Markdown files
Notes formatted as you type: headings, checklists, code blocks with a Copy button
Put a vault key in a note with @ and copy it with a click
Pasted passwords in notes move to the encrypted vault
Open a note in its own window and pin it on top of other apps
Secrets encrypted in a standard KeePass (KDBX 4) file
Kept out of Windows clipboard history and cloud clipboard
Locks with Windows by default; unlocks with Windows Hello
No account, no cloud, no telemetry
```

## Short description

For the places that show one:

```
Stop messaging yourself passwords. Save keys, IPs, commands and notes with one hotkey and find them with a few letters. Secrets are encrypted, and nothing leaves your PC.
```

## Search terms

Partner Center takes up to 7:

```
api keys
secrets
developer tools
clipboard
snippets
keepass
quick notes
```

## What's new

Write a new one for each version, from its CHANGELOG section, in plain words.
Draft for 0.9.0:

```
Pin a note on top of your other apps, like a sticky note: Ctrl+D opens it in its own window, Ctrl+P pins it there.
Changed: Ctrl+P no longer closes a note window. Ctrl+W does.
Choose a light or dark theme in Settings, or keep following Windows.
Fixed: a note that could not be saved lost its text when opened in its own window.
Fixed: host names with a port were sometimes masked as tokens.
```

## GitHub repository "About"

```
Stop messaging yourself passwords. A hotkey vault and quick notes for developers on Windows. Secrets encrypted, nothing leaves your PC.
```

## Trailer

Made in `tuck-video/` of
[kishanDoshi8/kishanDoshi8](https://github.com/kishanDoshi8/kishanDoshi8) (its
README has the commands), not kept in this repository:

| Partner Center field | File |
|---|---|
| Trailer | `tuck-store.mp4`: the launch video with its captions nearer the middle, because the Store may crop the top and bottom |
| Trailer title | Stop messaging yourself passwords |
| Trailer thumbnail | `tuck-store-thumbnail.png` |
| 16:9 super hero art | `tuck-hero.png`: no name or text on it, as the Store requires. Without it the trailer is not shown at the top of the listing. |
