# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Project

**tuck** (working name) is a keyboard-first, encrypted, local-only vault for the
credentials, IDs, commands and links developers need rarely but urgently: save in
two seconds, find in three, months later.

- **Save:** copy a value, press a hotkey, type a dotted key like `stripe.test.secret_key`
  (modifiers: `*` / `!` secret on/off before or after the key, `@2h` / `@2027-03-31`
  expiry after it), Enter. JSON and `.env` values split into child items.
- **Find:** hotkey opens a popup; per-segment fuzzy search (`postgres.pw` finds
  `postgres.local.password`), filters like `ip:`, `*`, `@`, and an abbreviation table.
- **Storage:** KeePass KDBX 4 via the `keepass` crate. No custom crypto.
- **Clipboard hygiene:** exclude values from Win+V history and cloud sync,
  auto-clear, auto-paste.
- **Platform:** Windows first, macOS later. No cloud, sync or mobile.

**[docs/SPEC.md](docs/SPEC.md) is the source of truth** for keys, grammar, detection,
search, and the security model. Read the relevant section before working on a module.
Decisions live in [docs/decisions/](docs/decisions/). Status: pre-alpha, not audited.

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
  src/search.rs       per-segment fuzzy matching
  src/abbrev.rs       user-editable abbreviation table + secret-by-name rule
  src/tables.rs       all built-in data tables (abbreviation defaults, token
                      prefixes, command binaries, connection schemes)
  src/store.rs        KDBX vault (only module allowed to touch the filesystem)
crates/tuck-cli/      throwaway CLI to exercise tuck-core by hand
app/                  Tauri 2 desktop app (prototype); React + TypeScript popup
  src/                frontend: receives keys and metadata only, never values
  src-tauri/src/      Rust side: commands, hotkey, tray, clipboard, auto-paste, config.json
docs/                 SPEC.md, decisions/ (ADRs), LEARNING.md
.claude/              settings, hooks, skills for Claude Code
```

## Commands

```sh
cargo build --workspace
cargo test --workspace                                   # normal run; exercises are #[ignore]d
cargo test -p tuck-core -- --ignored                     # run the exercise tests
cargo test -p tuck-core key::                            # tests in one module
cargo fmt --all                                          # format
cargo clippy --workspace --all-targets -- -D warnings    # lint, same as CI
cargo run -p tuck-cli -- parse "*acme.staging.access_token @2h"   # try the core by hand
cargo run -p tuck-cli -- vault --help                    # try a fake vault (password read from stdin)
cd app && npm install && npm run tauri dev               # run the desktop app (dev mode)
```

## Coding conventions

- Edition 2024, stable toolchain (`rust-toolchain.toml`). Format with rustfmt; lints
  are configured in the root `Cargo.toml` (`[workspace.lints]`) and must be clean.
- `tuck-core` stays pure: no UI, OS, clipboard or network code. Only `store` does
  file I/O. Everything else takes `&str`/values and returns values, so it is easy to test.
- `unsafe` is denied workspace-wide and forbidden in `tuck-core` and `tuck-cli`. The
  only exceptions are `autotype.rs`, `session.rs` and `hello.rs` in
  `app/src-tauri/src/` (Win32/COM calls); every `unsafe` block there has a `// SAFETY:` comment. Ask before adding
  `unsafe` anywhere else.
- Errors: `thiserror` enums in `tuck-core`, `anyhow` in binaries. No `unwrap`/`expect`
  outside tests; return a `Result` instead.
- `pub` items get a `///` doc comment. Fallible functions document `# Errors`.
- Prefer simple, idiomatic code over clever code: plain loops and `match` are fine.
- Built-in data (lists, lookup tables) goes in `tables.rs`, not inline in logic. Data
  users can change at runtime is a type with `Default` built from `tables.rs`, passed
  as a parameter (no globals, no mutable statics). Loading user settings from disk is
  the app's job, not `tuck-core`'s.
- Comments say *why* (intent, spec rule, security reason, non-obvious edge case),
  written for any maintainer. No teaching comments in code: no explanations of Rust
  features, no Java/C# comparisons, no "you" addressed to a learner. Teaching goes in
  chat or `docs/LEARNING.md`.
- Tests live next to the code in `#[cfg(test)] mod tests`. Exercise tests start as
  `#[ignore = "exercise: ..."]`; the attribute is removed when the work starts.
- Commits: small, Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `build:`,
  `ci:`, `test:`, `refactor:`).

## Mentor rules (for Claude)

The maintainer is an experienced Java/C#/JS/Python developer learning Rust with this
project. Act as a mentor:

- When a Rust concept appears for the first time (ownership, borrowing, lifetimes,
  traits, `Option`/`Result`, `?`, iterators, pattern matching, modules, macros...),
  explain it in chat in 1-3 sentences, using a Java/C# equivalent where one exists and
  saying where the analogy breaks. Never put these explanations in code comments.
- Prefer simple idiomatic code over clever code. No macro magic, no premature generics.
- **Do not write the core logic** unless explicitly asked: the save-input parser
  (`parse.rs`), key validation (`key.rs`), type detectors (`detect.rs`) and search
  matching (`search.rs`). For those, give hints, point to docs, review code, suggest
  tests. Scaffolding, config, tooling, boilerplate, CLI wiring and docs are fine.
- When reviewing the maintainer's code, explain *why* a change is more idiomatic.
- `/teach-me <file or concept>` explains something with Java/C# equivalents and one
  small exercise (see `.claude/skills/teach-me/`).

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
  @tauri-apps/api, @tauri-apps/cli, typescript, vite, @vitejs/plugin-react and the
  React type packages, windows and windows-future (Win32/WinRT bindings, app only). Say what a new one is for and what the alternative without
  it is. The spec names `nucleo` (fuzzy scoring); still ask when the time comes.
- The web frontend never receives secret values, except through the `reveal`
  command (Ctrl+R) and the clipboard text shown in the save box, which the user
  is about to save. Non-secret items get a one-line preview (first line, at most
  120 characters). Copying and auto-paste happen in Rust.

## Docs rule

When a design decision changes, update [docs/SPEC.md](docs/SPEC.md) in the same
change, and keep the examples in README.md, the module docs and the tests consistent
with it. If code and spec disagree, point it out rather than silently picking one. For significant decisions, add an ADR in `docs/decisions/NNNN-title.md`
(copy the format of 0001).

## Claude Code hooks (`.claude/settings.json`)

- **After editing a `.rs` file** (`PostToolUse`): `cargo fmt --all` runs. A syntax
  error is sent back to Claude to fix.
- **When Claude finishes a task** (`Stop`): `cargo clippy` (warnings as errors) and
  `cargo test` run on the workspace. On failure Claude is told to keep going and must
  report the failures to the maintainer (fixing them only if they are in scope).

## Renaming the project

"tuck" appears only in: crate folder and package names (`crates/tuck-*`,
`Cargo.toml` files, `tuck_core` in `crates/tuck-cli/src/main.rs`), README.md title,
this file, and docs prose. A global search for `tuck` finds them all.
