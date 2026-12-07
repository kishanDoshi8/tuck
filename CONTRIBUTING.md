# Contributing

Thanks for your interest. Please open an issue to discuss before starting on anything
large; ideas for later versions are tracked as issues, where 👍 reactions count as votes.

## Setup

1. Install Rust with [rustup](https://rustup.rs). On Windows use the MSVC toolchain and
   install the Visual Studio C++ Build Tools ("Desktop development with C++").
2. Clone the repo. `rust-toolchain.toml` makes rustup pick the right toolchain.
3. Run the checks:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same three commands on Windows and Linux.

4. For the desktop app, install Node.js 24, then:

```sh
cd app
npm ci
npm run typecheck
npm run tauri dev        # fake data only
```

Tests that touch the real system (clipboard, Windows Hello, session events) are
ignored by default; run them by hand on Windows with
`cargo test -p tuck-app -- --ignored`.

## Ground rules

- **Fake data only.** Never put real credentials, hostnames, IPs or vault files in code,
  tests, issues or screenshots. Use `example.com`, `203.0.113.x` / `192.0.2.x` /
  `2001:db8::` (documentation ranges), keys like `stripe.test.secret_key` or
  `postgres.local.password`, and values like `fake-password-123`. Fake tokens must not
  match real formats (`ghp_…`, `sk_live_…`, `AKIA…`), or secret scanners will flag them.
  Vault tests create temporary files with a fake master password.
- **No custom crypto, no network code.** Encryption is KeePass KDBX 4 via the `keepass` crate.
- **Dependencies:** open an issue before adding one. Every dependency is code that
  can read your secrets. Its license text goes into THIRD-PARTY-NOTICES.txt
  (`python3 scripts/third_party_notices.py`); CI fails if a package ships none,
  and then it needs an entry in the script's `FALLBACKS`.
- **`tuck-core` stays pure:** no UI or OS code; only `store` touches the filesystem.
- **Secrets never in `Debug`, logs, panics or error messages.**

## Making changes

- Small pull requests, one topic each, with tests.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org):
  `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `build:`, `ci:`, `chore:`.
- [docs/SPEC.md](docs/SPEC.md) is the source of truth. If your change alters behaviour
  it describes, update the spec in the same PR.
- Good first issues will include export to `.env` / Postman (see the spec's scope table).

## Releasing (maintainers)

1. Set the version in `Cargo.toml` (`[workspace.package]`) and `app/package.json`,
   run `cargo build` and `npm install` so the lockfiles follow, and move the
   CHANGELOG's Unreleased section under the new version.
2. Merge that to `main`. Rehearse the release: Actions, Release, Run workflow on
   `main` with "rehearse" ticked. It builds both packages, checks the release
   files and prints the release notes, without attesting or creating a release.
   Install the `installer` artifact and go through
   [docs/RELEASE-CHECKLIST.md](docs/RELEASE-CHECKLIST.md).
3. Push a tag `v<version>` on the same commit. The release workflow checks the
   tag against the version and the CHANGELOG, builds the installer, attests it
   and drafts a release (a pre-release for tags like `v1.1.0-rc.1`). It also
   builds the Microsoft Store package as a workflow artifact.
4. Review the draft on GitHub and publish it.
5. For a final (non-`rc`) version, submit the Store package in Partner Center:
   [docs/RELEASING-STORE.md](docs/RELEASING-STORE.md).

## Design decisions (ADRs)

Significant decisions are recorded in [docs/decisions/](docs/decisions/), one file per
decision, numbered (`0002-short-title.md`). Copy the structure of
[0001-use-kdbx.md](docs/decisions/0001-use-kdbx.md): Context, Decision, Alternatives,
Consequences. ADRs are not edited after acceptance; a new ADR supersedes an old one.

## Security issues

Do not open a public issue. See [SECURITY.md](SECURITY.md).
