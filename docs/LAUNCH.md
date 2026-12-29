# Launch

A plan and drafts for announcing tuck, kept here so every post uses the same
words as the README and the Store listing. The rules of
[STORE-LISTING.md](STORE-LISTING.md) apply:

- **No other companies' products.** Describe them by kind: messaging apps, note
  apps, password managers, clipboard managers. Windows features (Win+V history,
  Windows Hello) and the KeePass file format are fine.
- **Only claims that are true of the release** being announced.
- **Fake values only** in any example, screenshot or video.

And three for the posts themselves:

- **Your own words.** Several of these places remove text that reads as
  generated, and Hacker News asks for none at all. Treat the drafts as notes:
  keep the facts, retell the story. For Hacker News there is no draft on purpose.
- **Ask for a specific opinion, never for stars or upvotes.** "What would you
  save in it?" and "what in the security model worries you?" get answers.
- **Show, then link.** The GIF or video goes in the post itself. The link comes
  after it.

## Before the first post

- [ ] The release you announce is live in the Microsoft Store (the link most
      posts lead with). The GitHub installer is not code-signed, so SmartScreen
      warns on it; posts point to the Store first.
- [x] A short GIF of search and paste at the top of the README (`docs/demo.gif`,
      recorded with `npm run demo`).
- [ ] `winget install 9NL0SSQDCN3H --source msstore`, as the README says, installs
      tuck on a clean machine.
- [ ] A 30-second video (see "Video"), as an MP4 to upload into each post.
- [ ] The GitHub repository's About: website `https://tuck.kishandoshi.me`, and
      topics (`windows`, `rust`, `tauri`, `keepass`, `productivity`,
      `clipboard`, `developer-tools`). The website and topics are still empty.
- [ ] The next items are open issues, and [#26](https://github.com/kishanDoshi8/tuck/issues/26),
      the list to vote on, no longer names shipped ones.
- [ ] Three to five developers you know have installed it from the Store and
      saved something without your help. Fix what stopped them first.
- [ ] Your answer to "was this built with AI?" is written (see "Answers").
- [ ] Your Reddit and Hacker News accounts are not new, and have some ordinary
      comments on them. A first post that is an advert is often removed.

## Order

Small and friendly first: it finds the bugs and the questions while few people
are looking. Hacker News is the one big chance, so it comes after that. One place
a day at most, on a day when you can answer every comment.

| Step | Where | Why then |
|---|---|---|
| 1 | r/SideProject, r/coolgithubprojects | Made for sharing projects. First feedback. |
| 2 | r/windowsapps, then r/software | The people who would use it. |
| 3 | **Show HN**, a weekday morning, US Eastern time | With the first bugs fixed and the answers practised. |
| 4 | The technical post, then LinkedIn and X | Its own story, not a repeat of the launch. |
| 5 | r/programming and r/rust, with the technical post | They want the article, not the app. |
| 6 | Newsletter and lists (see "Newsletter and lists") | They take a while, and some have minimums. |

After each step, fix what people ran into before the next one, and add new
questions to "Answers". Repeating one post in many places on one day looks like
spam, on Reddit above all.

**Worth counting:** Store installs, issues opened by strangers, and stars, noted
the day before and a week after each step. If installs come without anyone
returning, fix the first run before posting more.

## Where to post, and where not

Read the rules on the day: Reddit and Hacker News could not be opened when this
was written (2026-12-29), so rows marked *check* come from other sites' summaries
or are not confirmed at all.

| Place | Fit | Rules to know |
|---|---|---|
| r/SideProject | Good | Own projects are the point. Say what you built and learned; a bare link gets removed. *Check.* |
| r/coolgithubprojects | Good | Must be on GitHub. Reposts only after six months, with something new. *Check.* |
| r/windowsapps | Good | Rules not found. *Check.* |
| r/software | Good | Rules not found. *Check.* |
| Show HN | Good | Must be something people can try, so link the repository, not a landing page. No asking for votes. Text written by hand. |
| r/webdev | Fair | Own projects only in the weekly Showoff Saturday. *Check.* |
| r/programming | Article only | Post the technical article, not the app. *Check.* |
| r/rust | Article only | An app that is only *written* in Rust counts as off topic; how something was solved in Rust does not. Generated text gets removed. *Check.* |
| r/selfhosted | Weak | tuck is a desktop app with no server, and projects under three months old go in a weekly thread. If you post, lead with "no server, one file you own". *Check.* |
| r/commandline | Not yet | tuck has no command-line tool. Wait for `tuck find` ([#19](https://github.com/kishanDoshi8/tuck/issues/19)), which would be a real reason to post. |
| r/opensource | No | Reported to require projects at least a year old and to ban AI-assisted ones. |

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
| 20–25 | Copy a value in an editor, save it with Ctrl+Alt+J, press Win+V: the copy is gone from the history | Saved values leave clipboard history too. |
| 25–30 | The tuck logo and "Free on the Microsoft Store" | Encrypted, local, open source. |

Export an MP4 and upload it into each post: Reddit, X and LinkedIn play it in
place, and a link to a video elsewhere is one more click. The first two seconds
have to show something happening, because the feed plays it without sound. Until
the video exists, `docs/demo.gif` (14 seconds, search and paste) can stand in.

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
- **Sync? Mobile?** Neither: everything stays on your PC. You can move the vault
  into a folder you sync yourself (Settings, Vault file, Move…). If the file
  changed on another PC meanwhile, tuck refuses to save over it, so use it on one
  PC at a time for now.
- **Mac? Linux?** Windows first. macOS is on the roadmap (a whole platform layer:
  hotkeys, clipboard, auto-paste, unlock); 👍 the issue.
- **Why is the installer not signed?** Signing certificates cost a monthly fee
  that a free project cannot carry yet. The Store version is signed by
  Microsoft and updates itself.
- **Telemetry?** None. There is no network code at all.
- **What if you stop working on it?** The vault is a KeePass file: another KeePass
  app opens it with the same master password. Notes are Markdown files. The code
  is MIT-licensed.
- **Can malware read it?** While the vault is unlocked, malware running as you can,
  as with any password manager. SECURITY.md lists what tuck does not protect
  against. Say this plainly; the people asking already know.
- **Isn't this just a snippet manager?** Close. The differences are encryption by
  default, names you can half remember, and copies that stay out of clipboard
  history.
- **Was it built with AI?** [Your own answer. The repository shows it: CLAUDE.md is
  public and commits name the assistant, so say so before someone else does. Say
  what you used it for, and what you designed, reviewed and tested yourself.]

## Show HN

Link the GitHub repository: a landing page cannot be tried, and readers there
want the code. Title, 80 characters at most:

```
Show HN: Tuck – Keyboard-first, encrypted local stash for snippets and secrets
```

"For Windows" does not fit, so the first sentence of the comment says it.
Someone on a Mac should not have to find out from the download page.

**Write the first comment by hand.** The moderators ask for text that is not
generated or edited by AI, and it is the first thing readers there check for.
Post it right after submitting, about 200 words, no headings, no slogans.
What to cover, in this order:

1. **What it is and for what:** a Windows tray app; your own story of the
   messages to yourself, in a sentence or two.
2. **What using it is like:** one save and one search, with the real keys.
   `postgers pw` finding `postgres.local.password` is the example people remember.
3. **The storage choice:** KDBX 4 (Argon2id, ChaCha20) through an existing
   library instead of a format of your own. The gain: other KeePass apps open the
   file. The cost: every save encrypts the whole file and derives the key again,
   about half a second, so uses are written in batches.
4. **A trade-off you are unsure about.** Notes are plain Markdown, not encrypted,
   so they can be read and searched anywhere
   ([ADR 0005](decisions/0005-plaintext-notes.md)). tuck warns when a secret is
   pasted into one. An honest doubt starts a better thread than a feature list.
5. **What it does not do, on purpose:** no network code, so no sync, account or
   telemetry; no browser extension; no custom crypto.
6. **Status:** beta, Windows only, no independent audit, the GitHub installer is
   unsigned.
7. **One question,** such as what they would save in it, or what is missing from
   the threat model in SECURITY.md.

On the day: stay for the first few hours, answer criticism with facts or "you're
right, I opened an issue", and do not ask anyone to upvote or comment. If it sinks
without comments, that is common and says little about the app.

## r/SideProject and r/coolgithubprojects

Title:

```
I kept messaging myself API keys and server IPs, so I built a hotkey vault for them (free, open source, Windows)
```

Upload the video or GIF, then:

```
My test API keys, server IPs and long commands lived in a chat with myself, a text file and a sticky note. Finding one meant searching four apps.

tuck is a small tray app for exactly those:

- Select something, press Ctrl+Alt+J, give it a name like stripe.test.secret_key.
- Weeks later, Ctrl+Alt+K, type "stripe sec", and it is pasted into the app you were in. Typos and words in any order are fine.
- Everything you save is encrypted in one file on your PC. No account, no cloud, no telemetry.

[One or two sentences on what surprised you while building it. This sub likes that part most.]

It is free and MIT-licensed. Still beta, and I have not had it audited.

What I'd like to know: is naming a value when you save it quick enough, or would you skip it?

GitHub: https://github.com/kishanDoshi8/tuck
Microsoft Store: https://apps.microsoft.com/detail/9nl0ssqdcn3h
```

For r/coolgithubprojects, link the repository and use a plain title: "tuck: a
keyboard-first encrypted vault for keys, IPs and commands on Windows".

## r/windowsapps and r/software

Title:

```
I made a free, open-source tray app that saves anything with Ctrl+Alt+J and finds it with Ctrl+Alt+K
```

Upload the video or GIF, then:

```
I built this because I kept messaging myself passwords and IP addresses. tuck saves the values you need again later (Wi-Fi passwords, server IPs, licence numbers, commands) with one hotkey and a short name, and finds them from any app with a few letters.

- Select or copy something, Ctrl+Alt+J, type a name like wifi.office.password, Enter.
- Ctrl+Alt+K, type "wifi pw", Enter copies it, Shift+Enter pastes it into the app you were in.
- Values are encrypted in a KeePass file on your PC. Copies stay out of Win+V history and are cleared after 30 seconds. Windows Hello unlocks it again quickly.
- Ctrl+Alt+N opens a notes scratchpad. Notes are plain Markdown files, not encrypted, and the app says so.
- No account, no cloud, no telemetry.

Microsoft Store: https://apps.microsoft.com/detail/9nl0ssqdcn3h
Source: https://github.com/kishanDoshi8/tuck

It is in beta. I'd like to hear where it gets in your way: a hotkey that clashes, an app where pasting fails, anything confusing in the first minute.
```

## Technical post

For dev.to or your own site. It keeps bringing readers after the launch threads
are gone, and it is what r/programming and r/rust accept. One problem, solved,
with the app mentioned at the end. First choice, because it is specific, useful
to others and rarely written about:

**Title:** "Keeping a copied password out of Windows clipboard history"

1. **The problem.** Copy a password, press Win+V, and there it is. With cloud
   clipboard on, it may be on your other devices too. Clearing the clipboard does
   not touch the history.
2. **When your app makes the copy.** Windows has a clipboard format that asks
   history, cloud sync and clipboard managers to skip a value. In Rust, arboard
   sets it with `exclude_from_monitoring()`.
3. **Clearing it later.** Clear after 30 seconds, but only if the clipboard still
   holds your value. Otherwise you delete what the user copied since.
4. **When the user made the copy.** They copied it before saving it, so it is
   already in the history. The WinRT clipboard API can list and delete entries.
5. **The catch.** That API refuses multithreaded (MTA) callers, and Rust and Tauri
   threads are MTA. So each removal runs on a short-lived thread of its own,
   initialized as single-threaded with `RoInitialize`.
6. **Details that bite.** Apps add or drop line breaks at the end of a copy, so
   compare without them. History can be off, or refuse access; neither is an
   error to show.
7. **What is still open.** An app that ignores the format can keep the value, and
   so can anything that read the clipboard before you cleared it.
8. **The end:** "This is from tuck, a small open-source vault I work on", and the
   link. One sentence.

The code to quote is in `app/src-tauri/src/clipboard.rs` and
`app/src-tauri/src/platform/history.rs`. Check every claim about Windows against
Microsoft's documentation and link it, since readers will.

Later ones, a few weeks apart:

- **"Search that finds `pw postgres`":** dotted keys, matching per segment, the
  abbreviation table, learning from picks, and why not a fuzzy-matching crate
  ([ADR 0003](decisions/0003-own-search-scorer.md)).
- **"Publishing a Tauri app to the Microsoft Store":** the MSIX package, what
  differs from the installer, and what review asked for
  ([ADR 0004](decisions/0004-msix-store-package.md)).

For r/rust, post the article with the Rust part in the title, such as "Calling
the WinRT clipboard history API from Rust when your threads are MTA".

## LinkedIn

```
For years, my test API keys, server IPs and long commands lived in a chat with myself. Finding one meant searching four apps, and every new one started with "where do I save this?"

So I built tuck, a small Windows app for exactly those values. Select something, press Ctrl+Alt+J and give it a name. Months later, Ctrl+Alt+K and a few letters bring it back, even with a typo. Secrets are encrypted on your own PC and kept out of clipboard history, even the copy you made to save them. No account, no cloud.

[One or two sentences of your own: what building and shipping it taught you, for example Rust, Tauri, or getting an app through the Microsoft Store.]

It's free and open source, on the Microsoft Store: https://apps.microsoft.com/detail/9nl0ssqdcn3h

If you're a developer on Windows, I'd love to hear what you'd save in it.

#rust #windows #developertools #opensource
```

Attach the video. A week later, share the technical post on its own.

## X

The video in the first post, links only in the last:

```
1/ I kept messaging myself API keys and server IPs. So I built a hotkey for them.

[video]

2/ Ctrl+Alt+J saves what you selected under a name. Ctrl+Alt+K finds it with a few letters, even with a typo, and pastes it where you were.

3/ One encrypted file on your PC, in the open KeePass format. Copies stay out of Win+V history. No account, no cloud, no network code at all.

4/ Free, open source, Windows, beta. What would you save in it?
https://github.com/kishanDoshi8/tuck
```

A second thread later, from the technical post: one problem, the catch, the fix.

## Newsletter and lists

Rules read on 2026-12-29 from each list's repository, except where noted.

| Where | When | Notes |
|---|---|---|
| Console (console.dev) | After Show HN | Reviews two or three developer tools a week. Takes betas if developers are the main user, and wants good docs and active maintenance. By email to hello@console.dev (from search results, not their page; check). |
| [awesome-keepass](https://github.com/lgg/awesome-keepass) | Now | The best fit: the list already has early-stage apps, and a keyboard-first one under "Windows Clients". Factual text, no marketing. |
| [awesome-productivity](https://github.com/jyguyomarch/awesome-productivity) | After a few weeks of users | No minimum. The pull request says why it belongs. |
| [awesome-windows](https://github.com/0PandaDEV/awesome-windows) | At 50 stars | Turns down what it calls "vibecoded slop", so real users matter as much as the count. |
| [awesome-rust](https://github.com/rust-unofficial/awesome-rust) | At 50 stars | Format: `[kishanDoshi8/tuck](link) - description`, alphabetical. |
| [awesome-privacy](https://github.com/Lissy93/awesome-privacy) | Four months after 1.0 | Say that you are the author. Not for projects made largely by AI without real review. |

Not worth a pull request: awesome-local-first is closed to submissions,
awesome-tauri no longer takes apps, and awesome-cli-apps is for command-line
tools (more than 20 stars and three months old; again a reason for `tuck find`).

One line for all of them, under 24 words:

```
Keyboard-first Windows vault for API keys, IPs, commands and other small values, stored in a local KDBX 4 file.
```

Say in every pull request that you wrote the app.

**Console email:**

```
Subject: tuck, a keyboard-first encrypted vault for developers on Windows

Hi,

I'd like to suggest tuck for Console. It is a free, open-source Windows tray app for the values developers need rarely but urgently: test API keys, server IPs, long commands. One hotkey saves a value under a name like stripe.test.secret_key, another finds it with a few letters and pastes it.

Values are stored in a local KeePass (KDBX 4) file. There is no account, sync or network code. It is in beta and actively developed; there is no independent audit yet, and SECURITY.md covers the threat model.

GitHub: https://github.com/kishanDoshi8/tuck
Site: https://tuck.kishandoshi.me
Microsoft Store: https://apps.microsoft.com/detail/9nl0ssqdcn3h

I'm the author and happy to answer questions.
```
