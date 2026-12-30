# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Project

**tuck** is a keyboard-first, encrypted, local-only vault for the
credentials, IDs, commands and links developers need rarely but urgently, plus
plain notes: one hotkey to save, one to find, months later. User-facing
pitch (README, Store): "Stop messaging yourself passwords." User-facing text
names no other companies' products; describe them by kind (messaging apps, note
apps, password managers).

- **Save:** select or copy a value, press a hotkey, type a dotted key like `stripe.test.secret_key`
  (modifiers: `*` / `!` secret on/off before or after the key, `@2h` / `@2027-03-31`
  expiry and `#billing` alias after it), Enter. (Splitting JSON and `.env` values into child items is v2.)
- **Find:** hotkey opens a popup; per-segment fuzzy search, words in any order
  (`pw postgres` finds `postgres.local.password`; dots keep order: `postgres.pw`), filters like `ip:`, `*`, `@`, `#alias`, and an abbreviation table.
- **Storage:** KeePass KDBX 4 via the `keepass` crate. No custom crypto.
- **Clipboard hygiene:** exclude values from Win+V history and cloud sync,
  auto-clear, auto-paste.
- **Platform:** Windows first, macOS later. No cloud, sync or mobile.

**[docs/SPEC.md](docs/SPEC.md) is the source of truth** for keys, grammar, detection,
search, and the security model. Read the relevant section before working on a module.
Decisions live in [docs/decisions/](docs/decisions/). Status: beta (v1 release candidate), not independently audited.

Keys read as `topic.context.field`: `github.work.token`, `postgres.local.password`,
`aws.dev.access_key_id`, `acme.staging.client_id`. ASCII letters (case kept, but
search and uniqueness ignore case), digits, `_`, `-`;
`:` `*` `!` `@` `#` `;` and spaces are reserved for the grammar.

## Workspace layout

```
Cargo.toml            virtual workspace: shared metadata, dependency versions, lints
crates/tuck-core/     library: all logic. No UI, no OS APIs, no clipboard, no network
  src/key.rs          dotted keys + validation
  src/parse.rs        save box input -> key + modifiers
  src/detect.rs       value type detection (ip, url, email, ...)
  src/query.rs        search box input -> terms + filters
  src/search.rs       per-segment fuzzy matching and ranking
  src/picks.rs        learning from picks: which item was used for which query
  src/close.rs        close matches: looser rules when search finds little (typos, ...)
  src/suggest.rs      key suggestions while saving (close segments, parents, fields)
  src/abbrev.rs       user-editable abbreviation table + secret-by-name rule
  src/notes.rs        note file names, titles, line endings (no file access)
  src/tables.rs       all built-in data tables (abbreviation defaults, token
                      prefixes, command binaries, connection schemes)
  src/store.rs        KDBX vault (only module allowed to touch the filesystem)
  src/store/merge.rs  merging with a vault file changed on another PC (ADR 0013;
                      not used by the app yet)
crates/tuck-cli/      developer tool: try tuck-core by hand (not shipped)
app/                  Tauri 2 desktop app; React + TypeScript frontend
  msix/               Microsoft Store package: manifest + build-msix.ps1
  src/                frontend: keys, metadata and previews of non-secret values;
                      secret values only through reveal (see Security rules)
    popup/            the popup: Popup.tsx switches between the Search, Save and Notes
                      views, and shows the unlock form when needed
    notewindow/       a note in its own window (reuses the popup's NotesView)
    manage/           the management window: tree, details, quick add, settings
    shared/           code for every window: api.ts (typed commands), key hints, icons
  tests/ui/           browser tests: each file stubs the Tauri bridge with fake data
  src-tauri/src/      Rust side; main.rs only wires the modules together
    commands/         commands the frontend calls, by area (app, vault, items, save,
                      manage, notes, settings)
    state.rs          shared state: open vault, lock timing, quick unlock
    error.rs          CommandError { code, message } returned by every command
    popup.rs, manager.rs, note_window.rs (windows), tray.rs, hotkeys.rs, clipboard.rs,
    lock.rs (unlock policy), config.rs, log.rs (error log), notes.rs (note
    files: plain Markdown outside the vault, ADR 0005)
    platform/         OS integration (auto-paste, selected text, file dialogs, session lock, Windows
                      Hello, start with Windows, single instance); all unsafe code
docs/                 SPEC.md, decisions/ (ADRs), screenshots/, demo.gif
.claude/              settings, hooks, skills for Claude Code
```

## Commands

```sh
cargo build --workspace
cargo test --workspace                                   # unit tests
cargo test -p tuck-app -- --ignored                      # manual tests (real clipboard, Windows Hello)
cargo test -p tuck-core key::                            # tests in one module
cargo fmt --all                                          # format
cargo clippy --workspace --all-targets -- -D warnings    # lint, same as CI
cargo run -p tuck-cli -- parse "*acme.staging.access_token @2h"   # try the core by hand
cargo run -p tuck-cli -- vault --help                    # try a fake vault (password read from stdin)
cd app && npm install && npm run tauri dev               # run the desktop app (dev mode)
cd app && npm run test:ui                                # browser tests (Chromium, bridge stubbed)
```

## Coding conventions

- Edition 2024, stable toolchain (`rust-toolchain.toml`). Format with rustfmt; lints
  are configured in the root `Cargo.toml` (`[workspace.lints]`) and must be clean.
- `tuck-core` stays pure: no UI, OS, clipboard or network code. Only `store` does
  file I/O. Everything else takes `&str`/values and returns values, so it is easy to test.
- `unsafe` is denied workspace-wide and forbidden in `tuck-core` and `tuck-cli`. The
  only exception is `app/src-tauri/src/platform/` (Win32/COM calls): each file there
  opts in with `#![allow(unsafe_code)]`, and every `unsafe` block has a `// SAFETY:`
  comment. Ask before adding `unsafe` anywhere else.
- Errors: `thiserror` enums in `tuck-core`, `anyhow` in binaries. Tauri commands return
  `CommandResult` (`app/src-tauri/src/error.rs`); the frontend branches on `code`, never
  on message text. No `unwrap`/`expect` outside tests; return a `Result` instead.
- `pub` items get a `///` doc comment. Fallible functions document `# Errors`.
- Prefer simple, idiomatic code over clever code: plain loops and `match` are fine.
  No macro magic or premature generics.
- Built-in data (lists, lookup tables) goes in `tables.rs`, not inline in logic. Data
  users can change at runtime is a type with `Default` built from `tables.rs`, passed
  as a parameter (no globals, no mutable statics). Loading user settings from disk is
  the app's job, not `tuck-core`'s.
- Comments say *why* (intent, spec rule, security reason, non-obvious edge case),
  written for any maintainer. Do not explain language features in comments.
- Tests live next to the code in `#[cfg(test)] mod tests`. Tests that touch the real
  system (clipboard, Windows Hello, session notifications) are `#[ignore = "manual: ..."]`
  and run by hand.
- Commits: small, Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `build:`,
  `ci:`, `test:`, `refactor:`).

## Security rules

- Never read, print or create real credentials. Do not open `*.kdbx`, `.env*` or
  anything under a `private/` folder (also denied in `.claude/settings.json`; the deny
  rules cover Claude's file tools, so do not work around them with shell commands).
- All test data must be obviously fake: `example.com`, `203.0.113.x` / `192.0.2.x` /
  `2001:db8::` (documentation ranges), keys like `stripe.test.secret_key`, passwords like
  `fake-password-123`. Fake tokens must not match real formats (`ghp_…`, `sk_live_…`,
  `AKIA…` with realistic characters), or secret scanners and GitHub push protection
  will flag them.
- Tests that need a vault create it in a temp dir with a fake master password.
- No custom cryptography. Encryption comes from KDBX 4 via the `keepass` crate.
- No network code anywhere in the project.
- Secret values must not end up in `Debug` output, logs, panic messages or errors
  (see the hand-written `Debug` for `store::Entry`).
- **Ask before adding any dependency**, Rust or npm. Approved so far: clap, serde,
  serde_json, anyhow, thiserror, keepass, zeroize; for the app tauri, tauri-build,
  tauri-plugin-global-shortcut, arboard, and on npm react, react-dom,
  @tauri-apps/api, @tauri-apps/cli, typescript, vite, @vitejs/plugin-react, the
  React type packages and playwright (dev only, for the browser tests), windows and windows-future (Win32/WinRT bindings, app only), webview2-com (WebView2 interfaces, app only; the version Tauri uses), and on npm
  @codemirror/state, @codemirror/view and @codemirror/commands (the notes editor, with
  what they pull in; @codemirror/lang-markdown was approved too but is not needed). Say what a new one is for and what the alternative without
  it is.
- The web frontend never receives secret values, except through the `reveal`
  command (Ctrl+R) and the selected or clipboard text shown in the save box,
  which the user is about to save. Non-secret items get a one-line preview (first line, at most
  120 characters). Copying and auto-paste happen in Rust. Notes are not vault
  values: their text goes to the frontend (ADR 0005), but is never logged.

## Docs rule

When a design decision changes, update [docs/SPEC.md](docs/SPEC.md) in the same
change, and keep the examples in README.md, the module docs and the tests consistent
with it. If code and spec disagree, point it out rather than silently picking one. For significant decisions, add an ADR in `docs/decisions/NNNN-title.md`
(copy the format of 0001).

The release checklist, Store listing and submission steps, launch plan and screenshot
shot list are in the maintainer's private `tuck-internal` repository. When a
user-visible change affects them, update them there, or say what needs updating if you
cannot reach it.

## Claude Code hooks (`.claude/settings.json`)

- **Before a shell command** (`PreToolUse` on Bash/PowerShell): a command that
  mentions `.kdbx`, `.env*` or a `private/` folder is blocked, so the file-tool deny
  rules cannot be bypassed through the shell. It is a guard against mistakes, not a
  sandbox.
- **After editing a `.rs` file** (`PostToolUse`): `cargo fmt --all` runs. A syntax
  error is sent back to Claude to fix.
- **Before adding a dependency** (`PreToolUse` on Bash/PowerShell/Edit/Write):
  `cargo add`, `npm install <package>` (and yarn/pnpm/bun `add`), or an edit that
  adds a new name to a `Cargo.toml` dependency table or a `package.json` dependency
  list asks the maintainer for permission first. Version bumps, `npm ci`, a plain
  `npm install`, and opting a crate into something already in
  `[workspace.dependencies]` pass through.
- **When Claude finishes a task** (`Stop`): checks what changed (uncommitted files and
  commits not yet on the upstream branch, or on `origin/main`). Rust changes run
  `cargo clippy` (warnings as errors) and `cargo test`; frontend changes run the
  TypeScript typecheck; docs-only changes run nothing. On failure Claude is told to
  keep going and must report the failures to the maintainer (fixing them only if they
  are in scope).
