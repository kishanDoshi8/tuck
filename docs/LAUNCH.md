# Launch

Drafts and a plan for announcing tuck, kept here so every post uses the same
words as the README and the Store listing. The rules of
[STORE-LISTING.md](STORE-LISTING.md) apply:

- **No other companies' products.** Describe them by kind: messaging apps, note
  apps, password managers, clipboard managers. Windows features (Win+V history,
  Windows Hello) and the KeePass file format are fine.
- **Only claims that are true of the release** being announced.
- **Fake values only** in any example, screenshot or video.

## Before the launch

- [ ] The release you announce (0.8.0 or later) is live in the Microsoft Store
      (the link every post leads with), and its release-checklist steps passed
      on Windows, Win+V history removal included. The GitHub installer is not code-signed, so SmartScreen
      warns on it; posts point to the Store first.
- [ ] A new 30-second video (see "Video") near the top of the README and on
      tuck.kishandoshi.me, and a short GIF of it for places that do not play video.
- [ ] The GitHub repository's About: description, website
      `https://tuck.kishandoshi.me`, and topics (`windows`, `rust`, `tauri`,
      `keepass`, `productivity`, `clipboard`, `developer-tools`).
- [ ] Issues are open for the next items (import and export, bulk edits, macOS),
      so "what's next" has a link, and the README says to 👍 them. Shipped ones
      are closed.
- [ ] Time set aside: answer every comment on launch day. Unanswered questions
      about security read as having no answer.

## Order

One or two places a day, so every thread gets answered:

1. **Show HN**, a weekday morning, US Eastern time.
2. **r/rust**, a day or two later, as a "how it's built" post.
3. **r/Windows11** or **r/software**, then **r/opensource**. Read each
   subreddit's rules first: several allow self-promotion only on set days or in
   a pinned thread, and remove posts that do not follow them.
4. **LinkedIn**, the same week, as your own story.
5. **The blog post** (dev.to or your site) once it is written; link it from the
   threads above when it fits a question.
6. **Product Hunt** later, once there are users and reviews to show.

## Video

30 seconds, no voice, captions burned in, recorded on Windows at 1920×1080 with a
clean desktop and the dark theme. Fake data only: the items in
[screenshots/SHOTS.md](screenshots/SHOTS.md).

| Seconds | On screen | Caption |
|---|---|---|
| 0–4 | A terminal or editor; select `kubectl rollout restart deployment/api -n prod` | Found a command you'll need again? |
| 4–9 | Ctrl+Alt+J, type `k8s.prod.restart_api`, Enter | Ctrl+Alt+J and a name. Saved. |
| 9–15 | Back in a terminal; Ctrl+Alt+K, type `k8s rest`, Shift+Enter: it is pasted | Weeks later: Ctrl+Alt+K, a few letters, pasted. |
| 15–20 | Ctrl+Alt+K, type `postgers pw`: Close matches finds `postgres.local.password` (masked) | Typos still find it. Secrets stay masked. |
| 20–25 | Copy a value in Notepad, save it with Ctrl+Alt+J, press Win+V: the copy is gone from the history | Saved values leave clipboard history too. |
| 25–30 | The tuck logo and "Free on the Microsoft Store" | Encrypted, local, open source. |

## Answers for the comments

Short answers to the questions every thread will ask. Say them in your own words.

- **Why not a password manager?** They are built for website logins: a form per
  entry, folders, a browser extension. tuck is for the small values developers
  save in a hurry (a test API key, a server IP, a long command) and need again
  months later: one hotkey to save, a few letters to find. Many people use both.
- **Is it secure? Who audited it?** Secrets are in a standard KeePass (KDBX 4)
  file, encrypted by an existing open-source library; tuck has no crypto of its
  own and no network code. It has had internal security reviews but no
  independent audit, and SECURITY.md says what it does and does not protect
  against. It is open source, so reviews are welcome.
- **Why not just use a KeePass app?** You can open the same file in one: that is
  why tuck uses the format. tuck adds the hotkey workflow, dotted names, search
  that forgives typos, and clipboard hygiene.
- **Win+V history?** Values tuck copies are marked so Windows keeps them out of
  clipboard history and cloud clipboard, and cleared after a time you choose.
  Saving from a selection reads it without the clipboard in most apps. A value
  you copied yourself before saving it (or a selection in the few apps where
  tuck has to copy it) is removed from Win+V history when you save it.
- **Sync? Mobile?** No: everything stays on your PC. You can move the vault into
  a folder you sync yourself (Settings, Vault file, Move…).
- **Mac? Linux?** Windows first. macOS is on the roadmap (a whole platform layer:
  hotkeys, clipboard, auto-paste, unlock); 👍 the issue.
- **Why is the installer not signed?** Signing certificates cost a monthly fee
  that a free project cannot carry yet. The Store version is signed by
  Microsoft and updates itself.
- **Telemetry?** None. There is no network code at all.

## Show HN

Title (80 characters at most):

```
Show HN: Tuck – a hotkey vault for the dev values you keep messaging yourself
```

URL: `https://tuck.kishandoshi.me` (or the GitHub repository).

First comment, posted right after:

```
Hi HN, I built tuck because my test API keys, server IPs and long commands lived in a chat with myself, a text file and a sticky note, and finding one meant searching four apps.

tuck is a small Windows tray app. Select a value, press Ctrl+Alt+J and give it a dotted name like stripe.test.secret_key. Months later, press Ctrl+Alt+K, type a few letters ("str sec", "pw postgres", even "postgers pw") and it is on your clipboard or pasted into the app you were in. There are also notes for rough steps: plain Markdown files with checkboxes and links to vault items, and a nudge when you paste a password into one.

Some details that may interest you:
- Storage is a standard KeePass (KDBX 4) file, through an existing Rust library. No custom crypto, no network code, no account. Other KeePass apps can open the vault.
- Values tuck copies are kept out of Win+V history and cloud clipboard, and cleared after 30 seconds (or a time you choose). A value you copied yourself to save it is removed from Win+V history once it is saved.
- Expired items (an @2h token, a JWT past its exp) are dimmed and kept, or deleted a few days later if you turn that on.
- Search is a small scorer of its own: each part of the name matches by prefix, abbreviation (pw, db, tok) or subsequence, words in any order, and it learns which item you pick for which words.
- Rust core with no unsafe code, Tauri 2 and React for the UI, Win32 and COM calls kept in one module.

It is free and open source, on the Microsoft Store (signed) and GitHub. It is beta: internal security reviews, no independent audit yet; SECURITY.md lists what it protects against and what not.

I'd love to hear what you would save in it, and what is missing.
```

## r/rust

Title:

```
I built a keyboard-first credential vault for Windows in Rust + Tauri 2 (KDBX, no unsafe in the core)
```

Body:

```
tuck saves the small values developers need rarely but urgently (test API keys, IPs, long commands) with one hotkey, and finds them with a few letters. It is free and open source: [GitHub link]

The parts that might interest this sub:

- **A pure core crate.** Parsing the save box, type detection (JWT, PEM, connection strings, IPs with ports), search, close matches and key suggestions are plain functions over &str with no I/O, so they are unit tested without a UI. Only the store module touches the filesystem.
- **KDBX 4 through the keepass crate.** No crypto of our own. Saves go to a temp file and are renamed over the vault, with rolling backups, and a save refuses to overwrite a file another app changed since it was opened.
- **Secrets stay out of the web view.** The frontend gets keys, metadata and short previews; copying and auto-paste happen in Rust, and secret values are zeroized and never in Debug output or logs.
- **unsafe is denied in the workspace** and forbidden in the core; the Win32/COM calls (Windows Hello, UI Automation for the selected text, the file dialogs, clipboard history exclusion) live in one platform module where every block has a SAFETY comment.
- **Clipboard history from Rust.** Removing a saved value from Win+V history goes through the WinRT clipboard API, which refuses multithreaded callers; Rust and Tauri threads are MTA, so each removal runs on a short-lived thread set up as single-threaded.
- **Search is its own scorer** rather than a fuzzy-matching crate, because matching is per dotted segment ("pw postgres" finds postgres.local.password) and uses an abbreviation table. There is an ADR for that choice in the repo.

Beta, not independently audited. Feedback on the code is very welcome.
```

## r/Windows11 / r/software

Title:

```
I made a free, open-source tray app that saves anything with Ctrl+Alt+J and finds it with Ctrl+Alt+K
```

Body:

```
Stop messaging yourself passwords: tuck saves the values you need again later (API keys, server IPs, commands, Wi-Fi passwords) with one hotkey and a short name, and finds them from any app with a few letters.

- Select or copy something, Ctrl+Alt+J, type a name like wifi.office.password, Enter.
- Ctrl+Alt+K, type "wifi pw", Enter copies it, Shift+Enter pastes it into the app you were in.
- Secrets are encrypted in a KeePass file on your PC. Copies are kept out of Win+V clipboard history and cleared after 30 seconds, and a value you copied to save it is removed from the history. Windows Hello unlocks it again quickly.
- Ctrl+Alt+N opens a notes scratchpad that saves as plain Markdown files, with checkboxes, headings and a note you can pin beside your work.
- No account, no cloud, no telemetry.

Microsoft Store: https://apps.microsoft.com/detail/9nl0ssqdcn3h
Source: [GitHub link]

[video or GIF]

It is in beta, so feedback and bug reports are very welcome.
```

## r/opensource

Use the r/Windows11 post, with the first line changed to what makes it open
source: "MIT-licensed, no account, no network code: the whole app is on GitHub."

## LinkedIn

```
For years, my test API keys, server IPs and long commands lived in a chat with myself. Finding one meant searching four apps, and every new one started with "where do I save this?"

So I built tuck, a small Windows app for exactly those values. Select something, press Ctrl+Alt+J and give it a name. Months later, Ctrl+Alt+K and a few letters bring it back, even with a typo. Secrets are encrypted on your own PC and kept out of clipboard history, even the copy you made to save them. No account, no cloud.

[One or two sentences of your own: what building and shipping it taught you, for example Rust, Tauri, or getting an app through the Microsoft Store.]

It's free and open source, on the Microsoft Store: https://apps.microsoft.com/detail/9nl0ssqdcn3h

If you're a developer on Windows, I'd love to hear what you'd save in it.

#rust #windows #developertools #opensource
```

Attach the video; LinkedIn plays it inline.

## Blog post

A technical story, which keeps bringing readers long after the launch threads.
One of:

- **"Keeping a copied password out of Windows clipboard history."** What Win+V
  history and cloud clipboard keep, the clipboard format that asks Windows to
  skip a copy, clearing it only if it still holds the value, auto-paste that
  also copies, and removing a copy you made yourself after saving it (the WinRT
  history API, which only works from a single-threaded apartment).
- **"Search that finds `pw postgres`."** Dotted keys, per-segment matching,
  the abbreviation table, ranking tiers, learning from picks and close matches,
  with the reasons from the ADRs.

Outline for either: the problem in one paragraph, the naive approach and why it
fails, what tuck does (with small code excerpts), what is still missing, and a
link to the app.

## Product Hunt (later)

- **Tagline:** Stop messaging yourself passwords
- **Short description:** Save API keys, IPs and commands with one hotkey; find
  them with a few letters. Encrypted, local, open source. Windows.
- **Gallery:** the video first, then screenshots 01, 02, 03, 04 and 05.
