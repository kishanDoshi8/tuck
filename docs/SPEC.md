# Tuck — Design Spec (v1 draft)

Dec 2, 2026 · @Kishan

## Overview

A keyboard-first, encrypted vault for the credentials, IDs, commands and links developers need rarely but urgently: save in two seconds, find in three, months later.

**The problem.** Developers collect dozens of values spread across files, notes and apps: API keys, OAuth client IDs and secrets, database passwords, server IPs, SSH commands, test accounts and URLs. Most are needed every few weeks or months, not daily. When they are needed, finding them means opening several files and copying values one by one.

**Why existing tools fall short.** Clipboard managers (Ortu, Raycast, PowerToys, Win+V) capture everything and protect some of it, and they optimize for what was copied recently. Password managers (KeePassXC, 1Password) protect everything but are built around website logins and are slow to reach. Text expanders (Espanso) store flat, plaintext snippets.

**Who it's for.** Primary: developers juggling many services, clients and environments. Secondary: QA, support and DevOps engineers who reuse test accounts, URLs and commands.

**Platform.** Windows first, then macOS. Local only: no cloud, sync or mobile. For development use. Rust core, Tauri desktop shell, MIT license.

## Design principles

1. **Nothing enters unless you save it.** This is a vault, not a clipboard history. Saved items never expire from storage.
2. **Saving must take seconds.** Copy, hotkey, type a key, Enter. Everything else (type, expiry, notes) is optional and can be added later.
3. **Search must work when you've forgotten your own names.** Match keys, field names, types, aliases and notes, not only the exact key.
4. **Everything is encrypted.** The whole vault, behind a master password. No "plaintext until flagged."
5. **One small grammar.** The same symbols mean the same thing when saving and when searching.
6. **Never guess silently with secrets.** Always show the fully resolved key before copying or typing a value.
7. **Saved content stays exactly as saved.** JSON, Java or shell snippets are never reinterpreted as templates unless you explicitly choose that.

## Data model

The vault is a flat list of items. Each item holds exactly one value; hierarchy comes from dotted keys, not nested records.

| Field | Required | Example | Notes |
| --- | --- | --- | --- |
| key | Yes | `postgres.local.host` | Unique. Dotted segments form the hierarchy. |
| value | Yes | `127.0.0.1:5432` | Stored exactly as saved. |
| type | Auto | `ip` | Set by detection; user can override. |
| secret | Auto | false | Masked in the UI. Set by detection, key name, `*` or `!`. |
| expires\_at | No | 2026-12-02 16:00 | From the `@` modifier or a JWT's `exp` claim. |
| aliases | No | `db`, `pg` | Extra names that search should match. |
| note | No | "Docker container from docker-compose.yml" | Free text, searchable. |
| created\_at, updated\_at, last\_used\_at | Auto |  | Used for ranking and the stale view. |

### Naming keys

A good key reads as **topic.context.field**:

- **topic**: the service, project or client, such as `github`, `stripe`, `postgres`, `acme`.
- **context** (optional, one or more levels): the environment or account, such as `local`, `dev`, `staging`, `prod`, `personal`, `work`.
- **field**: what the value is, such as `email`, `password`, `token`, `client_id`, `host`, `url`.

| Key | Holds |
| --- | --- |
| `google.personal.email` | Your personal Google account email |
| `github.work.token` | A GitHub personal access token for work |
| `stripe.test.secret_key` | Stripe test-mode secret key |
| `stripe.live.publishable_key` | Stripe live publishable key |
| `postgres.local.password` | Local database password |
| `aws.dev.access_key_id` | AWS access key for the dev account |
| `acme.staging.client_id` | OAuth client ID for a client's staging API |
| `ssh.prod.web1` | `ssh deploy@203.0.113.10` |

Tips:

- Put the topic first, so everything about one service groups together.
- Use common field names (`password`, `token`, `email`, `client_id`). The abbreviation table knows them, so `stripe.sec` or `postgres.pw` finds them later.
- You don't need to remember exact keys. Search also matches partial segments, types, aliases and notes.

**Key rules.** ASCII letters, digits, `_` and `-` within a segment; segments joined by `.`. Case is kept as typed for readability (`GitHub.work.token`), but search and uniqueness ignore case: `github.work.token` finds it, and saving `github.work.token` next to it counts as the same key (overwrite or rename). The characters `:` `*` `!` `@` `#` `;` and spaces are reserved for the grammar and never appear in keys.

**Structured values.** Saving a JSON object or `.env`-style lines under a key such as `acme.staging` keeps the original value at `acme.staging` and creates one child item per top-level field (`acme.staging.client_id`, `acme.staging.client_secret`, `acme.staging.token_url`). Nested objects flatten one level (`acme.staging.auth.token`). Arrays stay inside the parent value. Children stay linked to the parent: editing either one updates the other.

## Saving

The default save is copy, hotkey, key, Enter. Every other attribute is optional.

**Quick-save flow**

1. Copy the value in any app (Ctrl+C).
2. Press the save hotkey. The popup opens with the current clipboard text as the value, its detected type and a secret flag.
3. Type a key, optionally with modifiers (below). The input suggests existing parent keys as you type, such as `stripe.test.`
4. Press Enter to save. Tab moves focus to the value field with its text selected, so typing replaces it; further Tabs reach type, note, aliases and expiry.
5. If the value is JSON or `.env` lines, the popup lists the child keys it will create; untick any you don't want.
6. If the key already exists, the popup shows the old value and asks to overwrite or rename.

To enter a value by hand, press Tab and type over the selected text. Typed values never touch the clipboard.

**Inline modifiers**

| Modifier | Position | Meaning | Example |
| --- | --- | --- | --- |
| `*` | Before or after key | Mark as secret | `*acme.prod.tax_id` |
| `!` | Before or after key | Mark as not secret (override detection) | `!shop.test.order_ref` |
| `@duration` | After key | Expires after a duration: `m`, `h`, `d`, `w` | `acme.staging.access_token @2h` |
| `@date` | After key | Expires on a date | `acme.prod.cert @2027-03-31` |
| `#tag` | After key | Add a tag (later version) | `stripe.test.secret_key #billing` |

**Modifier placement.** `*` and `!` may go directly before or after the key (`*acme.prod.tax_id` or `acme.prod.tax_id*`), never inside it. Using both on one key is rejected. In search, a leading or trailing `*` filters secrets; it is never a wildcard.

**Spaces.** Spaces around modifiers are optional and ignored: `acme.prod.cert@2027-03-31`, `acme.prod.cert @2027-03-31` and `* acme.prod.tax_id` are all valid. A space inside the key is an error, never silently removed (`acme.prod tax` is rejected, not saved as `acme.prodtax`).

**Expiry values.** A duration is a positive whole number followed by `m`, `h`, `d` or `w` (`@30m`, `@2h`, `@7d`, `@1w`). A date is `YYYY-MM-DD` and must exist on the calendar (`@2028-02-29` is valid, `@2027-02-30` is not). Only one `@` is allowed.

**Expiry behavior.** Expired items are marked stale: dimmed in results and listed by the `@` filter. They are never deleted automatically unless the user opts in per item, because neighbors like the token URL and client ID are still needed to get a new token.

## Searching

The retrieve hotkey opens a single search box. A query is free text plus optional filters, in any order, separated by spaces. Because terms and filters combine, `ip:10.` and `ip: 10.` mean the same thing (IP items matching `10.`).

**Query grammar**

| Query | Matches |
| --- | --- |
| `stripe.sec` | `stripe.test.secret_key` and `stripe.live.secret_key`, best first |
| `stripe.test.secret_key` | Exactly that item |
| `google.em` | `google.personal.email` and `google.work.email` |
| `ip:` | Every item of type `ip` |
| `ip:postgres` | IP items under `postgres` |
| `postgres ip:` | Same as above; filters can go anywhere |
| `*stripe` | Only secrets under `stripe` |
| `@` | Items that expire, stale ones first |
| `billing` | Items whose key, alias or note contains "billing" |

In the search box, `type:` is the only use of `:`. The `*` and `@` symbols act as filters, mirroring their meaning when saving.

**Matching rules**

1. Split the query and each key into segments on `.`.
2. Each query segment must match a key segment in order, by prefix, by abbreviation table, or by subsequence (`pw` matches `password`).
3. Segments may be skipped: `postgres.pw` matches `postgres.local.password`.
4. Free-text terms also match aliases, notes, type names and non-secret values (for example, part of an IP address or a port).

**Ranking**, highest first: exact key, all segments matched by prefix, abbreviation matches, subsequence matches, matches in aliases or notes, matches in values. A query segment that matches in more than one way counts in its highest tier: `pw` matches `password` both through the abbreviation table and as a subsequence, so it ranks as an abbreviation match. Ties break by most recently used. The `nucleo` crate handles fuzzy scoring within these tiers.

**Abbreviation table (v1 defaults, user-editable)**

| Short | Expands to | Secret by default |
| --- | --- | --- |
| `pw`, `pwd`, `pass` | password | Yes |
| `sec` | secret | Yes |
| `tok` | token | Yes |
| `key` | key, api\_key | Yes |
| `em` | email | No |
| `usr`, `u` | user, username | No |
| `db` | database | No |
| `cid` | client\_id | No |
| `url`, `link` | url, link | No |
| `env` | environment | No |

Names match whole words inside a key segment, with words separated by `_` or `-`: `sec` finds `secret_key` because `secret` is a word in it, while `key` does not match `keyboard`. Matching ignores case. Most short forms also match by subsequence (`pw` in `password`); the table adds matches that subsequence misses (`link` finds `url`), a higher ranking tier, and the secret-by-name rule. Users can edit the whole table; the built-in rows are the defaults.

**Dropdown rows.** Each row shows the key as the title and the value underneath, with a type badge. Secret values are masked (`jwt • ••••••a91f`). Stale items are dimmed. When results tie closely between environments, such as `stripe.test.secret_key` and `stripe.live.secret_key`, both are shown; the app never auto-selects one silently.

## Type detection (v1)

Detection is deterministic and local: parsers first, heuristics second, the user always last. No AI in v1.

| Type | Filter | How it's detected | Secret by default |
| --- | --- | --- | --- |
| JWT | `jwt:` | Three base64url parts; header decodes to JSON with `alg`. Reads `exp` for expiry. | Yes |
| PEM key | `key:` | `-----BEGIN ... KEY-----` block | Yes |
| Connection string | `conn:` | URI scheme like `postgres://`, or `Server=...;Password=...` pairs | Yes |
| URL | `url:` | Parses as http(s) URL | No |
| IP address | `ip:` | IPv4 or IPv6, with or without a port (`203.0.113.10`, `203.0.113.10:5432`, `[2001:db8::1]:8080`). The port shows in the type badge and is searchable. | No |
| Email | `email:` | Address syntax | No |
| UUID | `uuid:` | 8-4-4-4-12 hex pattern | No |
| JSON | `json:` | Parses as a JSON object or array | No (children judged separately) |
| Env lines | `env:` | Every line is `KEY=value` | No (children judged separately) |
| Command | `cmd:` | Starts with a known binary (`ssh`, `curl`, `docker`, `git`, `kubectl`, `psql`, `npm`...) or contains flags | No |
| Secret | `secret:` | High-entropy string of 20+ characters, or a known token prefix (`sk_`, `ghp_`, `AKIA`...) | Yes |
| Text | `text:` | Fallback | No |

**Priority.** The first matching detector in the table wins. A secret-named key segment marks the item secret even if the value looks like plain text: a segment is secret-named when one of its words is a short or expansion from a row marked secret in the abbreviation table (`postgres.local.password`, `aws.dev.access_key_id`, `acme.prod.db_pw`). `*` and `!` override everything.

**Source lists.** Known token prefixes can start from public secret-scanner rules such as gitleaks. Each detector gets unit tests with real-looking samples and near-misses.

## Retrieval and clipboard hygiene

From the search popup, the selected value goes to the app the user was in before the popup opened.

| Key | Action |
| --- | --- |
| Enter | Copy to clipboard, close popup |
| Shift+Enter | Auto-type into the previous window; never touches the clipboard |
| Ctrl+Enter | Copy without closing, to grab several fields in a row |
| Ctrl+R | Reveal a masked value in the popup for 10 seconds |
| Esc | Close |

**Clipboard rules for every copy**

- Set the Windows formats `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` = 0 and `CanUploadToCloudClipboard` = 0, so values stay out of Win+V history and cloud sync.
- Clear the clipboard after 30 seconds (configurable), only if it still holds the copied value.
- Update the item's `last_used_at` for ranking.

**Clipboard history on save.** Quick save reads a value the user has already copied, so Win+V history may hold it before the app sees it. After saving, the app clears the clipboard and removes the matching entry from Win+V history using the WinRT `Clipboard.DeleteItemFromHistory` API (to be verified from a desktop app). Values copied from password managers that set the exclusion formats never reach history. Short values can also be typed into the popup by hand.

## Management window

A small desktop window for everything that doesn't belong in the popups: organizing, editing and settings. It opens from the tray icon.

- **Vault tree:** items shown as a tree built from dotted keys. Select an item to edit its value, type, secret flag, expiry, aliases and note.
- **Rename and move:** renaming a parent key (`acme` to `acme-corp`) renames all its children.
- **Stale view:** expired items in one list, to refresh or delete.
- **Settings:** save and retrieve hotkeys, auto-lock timeout, clipboard clear time, abbreviation table, master password change.
- **Hotkey recorder:** press a combination to set it; the app reports at once if Windows or another app already owns it.

## Security model

The whole vault is one encrypted file, unlocked by a master password; no custom cryptography.

- **File format:** KeePass KDBX 4, read and written with the `keepass` Rust crate. The vault also opens in KeePassXC and other KeePass apps, so data is never locked in.
- **Cryptography:** KDBX 4's Argon2id key derivation and ChaCha20 encryption. No custom cryptography.
- **Mapping:** each item is a KDBX entry: title = key, password = value, type and aliases in custom fields, expiry in the native KDBX expiry field.
- **Writes:** atomic: write a temp file, then rename it over the vault.
- **Memory:** keys and decrypted values wiped with `zeroize`. The UI receives keys and metadata only; a value crosses to the frontend only when it is copied, typed or revealed.
- **Auto-lock:** after idle time (default 10 minutes), on Windows lock and on sleep.
- **No network access** in v1.

**Protects against:** someone reading the vault file, stolen disks or backups, shoulder-surfing via masked values, leaks through Win+V history and cloud clipboard.

**Does not protect against:** malware running as the user while the vault is unlocked, keyloggers capturing the master password, values the user copied elsewhere before saving.

The code will not be independently audited at launch; `SECURITY.md` says so plainly.

## Scope: v1 vs later

v1 is the smallest version that replaces the user's current files and notes for these values. Everything else waits.

| Feature | Version | Notes |
| --- | --- | --- |
| Quick save (copy, hotkey, key, Enter) | v1 | Including JSON and `.env` auto-split |
| Dotted keys and per-segment fuzzy search | v1 |  |
| Abbreviation table with secret-by-default names | v1 |  |
| Deterministic type detection and `type:` filter | v1 | Including IP with port |
| `*`, `!` and `@` modifiers; JWT auto-expiry; stale marking | v1 |  |
| Masked secrets in the dropdown | v1 |  |
| Encrypted KDBX vault, master password, auto-lock | v1 |  |
| Clipboard history exclusion, auto-clear, auto-type | v1 |  |
| Edit and delete from the popup; management window (tree, edit, settings, hotkeys) | v1 |  |
| Templates with Tab-through blanks | Later | Explicit template type at save time; placeholders written as `{{name}}` |
| Inline `;` template filling | Later | Positional and named (`;database=x`) |
| Templates that reference vault fields | Later | e.g. `ssh {{acme.prod.user}}@{{acme.prod.host}}` |
| `#tags` and `env:` filters | Later |  |
| Drag-and-drop reorganizing and bulk edits | Later | Built on dotted keys |
| Export to Postman environment and `.env` | Later | Good first contributor issue |
| Import from CSV and `.env` files | Later |  |
| Optional local AI categorization | Later | Opt-in, never cloud |
| CLI (`tuck find stripe.sec`) | Later |  |
| macOS | Later | After Windows v1 |

## Decisions and open questions

| Question | Decision |
| --- | --- |
| Name | Tuck (working name) |
| Vault file format | KeePass KDBX 4 via the `keepass` crate; no custom format |
| JSON child items | Stay linked to the parent |
| Template placeholders | `{{name}}`, matching Postman; templates are not in v1 |
| Environments | Key segments, e.g. `stripe.test.secret_key` |
| Platforms | Windows for v1, then macOS; no cloud, sync or mobile |

Still open:

- [ ] Default hotkeys. All configurable; defaults must be tested against Windows, PowerToys, Raycast, VS Code and JetBrains IDEs (which use many Ctrl+Alt+letter shortcuts).
- [ ] Final project name, before the public v0.1 release.
- [ ] Where user settings (abbreviation table, hotkeys, timeouts) are stored: inside the vault (encrypted, travels with the file) or in an app config file (readable without unlocking, e.g. for hotkeys at startup). Possibly split between the two.
- [ ] Spike: can a Tauri app call `GetHistoryItemsAsync` and `DeleteItemFromHistory` reliably, and must the popup be in the foreground?
