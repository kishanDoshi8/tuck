# tuck

> Working name. Pre-alpha. Not audited. **Do not store real secrets in it yet.**

A keyboard-first, encrypted, local-only vault for the credentials, IDs, commands and
links developers need rarely but urgently. Save in two seconds, find in three, months later.

## The problem

Every developer has a pile of small values they need a few times a year: the IP of a
sandbox box, a client's tenant ID, a staging password, that one `kubectl` incantation,
the link to an obscure admin page. They end up in a notes file, a Slack DM to yourself,
browser bookmarks, or clipboard history, which is slow to search, easy to leak, and
gone when you need it.

Putting them in a password manager takes too many clicks to be worth it for a value
you might need once. So they don't get saved at all, and you spend 20 minutes finding
them again next quarter.

## The idea

**Save:** copy a value, press a hotkey, type a dotted key, Enter.

```
tra.sandbox.ip           plain
db.prod.password*        * = mark as secret
docs.wiki.url!           ! = mark as not secret
tra.sandbox.ip@2h        @ = expire after 2 hours
```

**Find:** press a hotkey, type a few letters per segment, Enter to copy or auto-type.

```
odoo.pw     -> odoo.live.password
ip: tra     -> only IP addresses under tra.*
```

## How it differs

| | Clipboard manager | Password manager | Text expander | tuck |
|---|---|---|---|---|
| Save effort | none (automatic) | high (form, fields, folders) | medium (define snippet) | one hotkey + a key |
| Finds things months later | rarely (history rolls off) | yes | yes, if you remember the trigger | yes, fuzzy per segment |
| Encrypted at rest | usually not | yes | usually not | yes (KDBX 4) |
| Keeps secrets out of Win+V / cloud clipboard | no | sometimes | no | yes |
| Built for | recent copies | website logins | repeated text | rare, urgent dev values |

It is not a replacement for your password manager. It is where the stuff that never
makes it into one goes.

## Planned features

- Global hotkeys for save and find (Windows first, macOS later)
- Dotted keys with modifiers: `*` / `!` secret flag, `@30m` / `@2h` / `@7d` expiry
- Per-segment fuzzy search, type filters (`ip:`, `url:`, `email:`...), abbreviation table
- Automatic type detection (IP, URL, email, UUID, ...)
- Storage in a standard KeePass KDBX 4 file (open it in KeePassXC if you want)
- Clipboard hygiene: excluded from Windows clipboard history and cloud sync, auto-clear
- Auto-type into the focused window

## Non-goals

No cloud, no sync, no mobile app, no browser extension, no team sharing, no custom crypto.

## Status

Pre-alpha. The workspace and module stubs exist; the core logic is being written.
Nothing has been security-reviewed. See [SECURITY.md](SECURITY.md) for the threat model draft.

## Building

Requires Rust (stable, MSVC toolchain on Windows) and, for the future app, Node.js.

```sh
cargo build --workspace
cargo test --workspace
cargo run -p tuck-cli -- --help
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full workflow and
[docs/SPEC.md](docs/SPEC.md) for the specification.

## License

[MIT](LICENSE)
