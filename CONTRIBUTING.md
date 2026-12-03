# Contributing

Thanks for your interest. The project is pre-alpha and the design is still moving, so
please open an issue to discuss before starting on anything large.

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

## Ground rules

- **Fake data only.** Never put real credentials, hostnames, IPs or vault files in code,
  tests, issues or screenshots. Use `example.com`, `203.0.113.x` / `192.0.2.x` /
  `2001:db8::` (documentation ranges), keys like `stripe.test.secret_key` or
  `postgres.local.password`, and values like `fake-password-123`. Fake tokens must not
  match real formats (`ghp_…`, `sk_live_…`, `AKIA…`), or secret scanners will flag them.
  Vault tests create temporary files with a fake master password.
- **No custom crypto, no network code.** Encryption is KeePass KDBX 4 via the `keepass` crate.
- **Dependencies:** open an issue before adding one. Every dependency is code that
  can read your secrets.
- **`tuck-core` stays pure:** no UI or OS code; only `store` touches the filesystem.
- **Secrets never in `Debug`, logs, panics or error messages.**

## Making changes

- Small pull requests, one topic each, with tests.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org):
  `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `build:`, `ci:`, `chore:`.
- [docs/SPEC.md](docs/SPEC.md) is the source of truth. If your change alters behaviour
  it describes, update the spec in the same PR.
- Good first issues will include export to `.env` / Postman (see the spec's scope table).

## Design decisions (ADRs)

Significant decisions are recorded in [docs/decisions/](docs/decisions/), one file per
decision, numbered (`0002-short-title.md`). Copy the structure of
[0001-use-kdbx.md](docs/decisions/0001-use-kdbx.md): Context, Decision, Alternatives,
Consequences. ADRs are not edited after acceptance; a new ADR supersedes an old one.

## Security issues

Do not open a public issue. See [SECURITY.md](SECURITY.md).
