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

The browser tests drive the frontend in Chromium with the Rust side stubbed
(`app/tests/ui`, fake data only). Install the browser once, then run them:

```sh
npx playwright install chromium
npm run test:ui          # or: npm run test:ui -- notes pin --shots shots
```

`npm run demo` records `docs/demo.gif`, the demo at the top of the README, the same
way (`app/tests/demo`). Set `DEMO_CHANNEL=msedge` to use the installed Edge instead
of Playwright's Chromium.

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

While developing, add a line under `## [Unreleased]` in `CHANGELOG.md` in the
same PR as each user-visible change, so the release notes exist when you
release.

### Where the version lives

| File | Change | How |
|---|---|---|
| `Cargo.toml` (`[workspace.package]`) | `version = "X.Y.Z"` | By hand. The one real version: the crates inherit it and Tauri reads it for the installer (`tauri.conf.json` has none). |
| `app/package.json` | `"version": "X.Y.Z"` | By hand, kept in step. |
| `Cargo.lock` | the tuck crates' versions | `cargo build` |
| `app/package-lock.json` | the app's version | `npm install` in `app/` |
| `CHANGELOG.md` | `## [Unreleased]` becomes `## [X.Y.Z] - <date>`, a new empty `## [Unreleased]` above it, and the compare links at the bottom | By hand |

The MSIX version (`X.Y.Z.0`) comes from the tag at build time; nothing else
needs editing.

### Steps

1. **Version PR.** On a branch such as `release/X.Y.Z`, update the files above
   and open a PR with only that change. CI builds with `--locked`, so a
   forgotten lockfile update fails there. Merge it.
2. **Rehearse.** Actions, Release, Run workflow on `main` with "rehearse"
   ticked. It does everything a tagged release does except the permanent steps:
   it builds both packages, checks the release files and prints the release
   notes, but attests nothing and creates no release. Install the `installer`
   artifact and go through [docs/RELEASE-CHECKLIST.md](docs/RELEASE-CHECKLIST.md).
3. **Tag the commit you rehearsed:** `git tag vX.Y.Z <commit>` and
   `git push origin vX.Y.Z`. The release workflow stops before building if the
   tag does not match the version or the CHANGELOG has no section for it. It
   builds and attests the installer and drafts a release (a pre-release for
   tags like `v1.1.0-rc.1`), and builds the Store package as a workflow
   artifact.
4. **Publish.** Review the draft (installer, `SHA256SUMS.txt`,
   `THIRD-PARTY-NOTICES.txt`) and publish it.
5. **Store**, final versions only: submit the Store package in Partner Center
   ([docs/RELEASING-STORE.md](docs/RELEASING-STORE.md)).

### Rules

- **Choosing the number:** before 1.0, bump the minor version (0.2 → 0.3) for
  features or breaking changes and the patch version (0.3.0 → 0.3.1) for fixes
  only. From 1.0, follow [semver](https://semver.org/): a breaking change is a
  new major version.
- **Release candidates:** version `X.Y.Z-rc.1`, tag `vX.Y.Z-rc.1`; it becomes a
  GitHub pre-release. Never upload an rc to the Store: the Store drops the
  suffix, so the rc and the final release would share one version number, and
  each version can be uploaded only once.
- **Never move, delete or reuse a published tag.** If a release has a bug,
  release the next patch version. Two different builds under one tag would
  break the checksums and attestations that identify a build.
- **Tag only a commit that is on `main` and passed CI**, ideally the one you
  rehearsed, so the published installer is the code you tested.
- **Do not edit a published release's files by hand.** The attestation and
  `SHA256SUMS.txt` vouch only for what the workflow built.

## Design decisions (ADRs)

Significant decisions are recorded in [docs/decisions/](docs/decisions/), one file per
decision, numbered (`0002-short-title.md`). Copy the structure of
[0001-use-kdbx.md](docs/decisions/0001-use-kdbx.md): Context, Decision, Alternatives,
Consequences. ADRs are not edited after acceptance; a new ADR supersedes an old one.

## Security issues

Do not open a public issue. See [SECURITY.md](SECURITY.md).
