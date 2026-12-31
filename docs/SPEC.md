# Tuck — Design Spec (v1)

Dec 8, 2026 · @Kishan

## Overview

**Stop messaging yourself passwords.** Save keys, IPs, commands and quick notes with one hotkey, and find any of them with a few letters, from whatever app you're in. Secrets are encrypted, and nothing leaves your PC.

Inside the project: a keyboard-first, encrypted, local-only vault for the values developers need rarely but urgently, plus plain notes. One hotkey to save, one to find, months later.

**The problem.** Developers keep these values wherever is open at the moment: a chat with themselves in one of several messaging apps, a text file, a note-taking app, a sticky note. When one is needed, finding it means searching several apps; when a new one arrives, the question is "where do I save this?" Secrets end up readable in chat history and synced notes.

**Why existing tools fall short.** Messages to yourself and note apps are easy to save to but scattered, slow to search, and not meant for secrets. Clipboard managers capture everything and protect some of it, and they optimize for what was copied recently. Password managers protect everything but are built around website logins and are slow to reach. Text expanders store flat, plaintext snippets.

**Who it's for.** Primary: developers juggling many services, clients and environments. Secondary: QA, support and DevOps engineers who reuse test accounts, URLs and commands.

**Platform.** Windows first, then macOS. Local only: no cloud, sync or mobile (planned: one vault on several PCs through a folder the user syncs, [ADR 0013](decisions/0013-vault-on-more-than-one-pc.md)). For development use. Rust core, Tauri desktop shell, MIT license.

## Design principles

1. **Nothing enters unless you save it.** This is a vault, not a clipboard history. Saved items never expire from storage, unless the user turns on deleting expired items.
2. **Saving must take seconds.** Select or copy, hotkey, type a key, Enter. Everything else (type, expiry, comment) is optional and can be added later.
3. **Search must work when you've forgotten your own names.** Match keys, field names, types, aliases and comments, not only the exact key.
4. **Everything in the vault is encrypted.** The whole vault, behind a master password. No "plaintext until flagged." The one exception is notes (see "Notes"): rough text kept as plain files on purpose, outside the vault, labeled as unencrypted, with secrets steered into the vault ([ADR 0005](decisions/0005-plaintext-notes.md)).
5. **One small grammar.** The same symbols mean the same thing when saving and when searching.
6. **Never guess silently with secrets.** Always show the fully resolved key before copying or typing a value.
7. **Saved content stays exactly as saved.** JSON, Java or shell snippets are never reinterpreted as templates unless you explicitly choose that.

## Glossary

Each word means one thing, in the app, the docs and the code.

| Word | Means |
| --- | --- |
| Item | One saved thing: a key, a value and its details (type, secret, expiry, aliases, comment). |
| Key | An item's dotted name, such as `stripe.test.secret_key`. On its own, "key" always means this; what is pressed on the keyboard is a shortcut. |
| Segment | One part of a key between dots (`test`). |
| Parent | A key without its last segment, with the dot: `stripe.test.` for `stripe.test.secret_key`. |
| Value | What an item holds: the text that is copied or pasted. |
| Secret | An item whose value is masked (`••••`) and reaches the window only when revealed. |
| Type | What the value looks like, detected when saving: `ip`, `url`, `email` and others. |
| Expiry | The date after which an item shows as expired. It is still kept, unless expired items are deleted automatically (Settings, Security). |
| Comment | Free text about an item, searchable (KeePass's Notes field). Not a note. |
| Vault | The encrypted KDBX file that holds every item. |
| Popup | The small window a hotkey opens. |
| View | One page of the popup: Search, Save and Notes. |
| Legend | The line at the bottom of a view with the shortcuts that apply right then. |
| Shortcut | Keys pressed together inside tuck, such as Ctrl+Tab. Ctrl+/ shows the shortcut list. |
| Hotkey | A shortcut that works anywhere in Windows and opens the popup, such as Ctrl+Alt+K. |
| Note | A plain text file in the Notes view, outside the vault (see "Notes"). Not an item's comment. |

## Data model

The vault is a flat list of items. Each item holds exactly one value; hierarchy comes from dotted keys, not nested records.

| Field | Required | Example | Notes |
| --- | --- | --- | --- |
| key | Yes | `postgres.local.host` | Unique. Dotted segments form the hierarchy. |
| value | Yes | `127.0.0.1:5432` | Stored exactly as saved. |
| type | Auto | `ip` | Set by detection; user can override. |
| secret | Auto | false | Masked in the UI. Set by detection, key name, `*` or `!`. |
| expires\_at | No | 2026-12-02 16:00 | From the `@` modifier or a JWT's `exp` claim; `@` wins when both are present. |
| aliases | No | `db`, `pg` | Extra names that search should match. Typed with `#` when saving, or edited in the management window. There are no separate tags: an alias several items share works as one ([ADR 0006](decisions/0006-aliases-not-tags.md)). |
| comment | No | "Docker container from docker-compose.yml" | Free text, searchable. Stored in the KDBX Notes field. |
| created\_at, updated\_at, last\_used\_at | Auto |  | Used for ranking and the expiry view. |
| use count | Auto | 12 | Copies and pastes; with last\_used\_at gives frecency, a ranking tie-break. |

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
- Use common field names (`password`, `token`, `email`, `client_id`). The abbreviation table knows them, so `stripe sec` or `postgres pw` finds them later.
- You don't need to remember exact keys. Search also matches partial segments, types, aliases and comments.

**Key rules.** ASCII letters, digits, `_` and `-` within a segment; segments joined by `.`. Case is kept as typed for readability (`GitHub.work.token`), but search and uniqueness ignore case: `github.work.token` finds it, and saving `github.work.token` next to it counts as the same key (overwrite or rename). The characters `:` `*` `!` `@` `#` `;` and spaces are reserved for the grammar and never appear in keys.

**Structured values (v2).** Saving a JSON object or `.env`-style lines under a key such as `acme.staging` keeps the original value at `acme.staging` and creates one child item per top-level field (`acme.staging.client_id`, `acme.staging.client_secret`, `acme.staging.token_url`). Nested objects flatten one level (`acme.staging.auth.token`). Arrays stay inside the parent value. Children stay linked to the parent: editing either one updates the other.

## Saving

Select or copy a value, press the save hotkey, type a key, Enter. Everything else is optional.

- **Value:** the text selected in the app you are in when the save hotkey is pressed, else the clipboard text; a label says which. tuck reads the selection through UI Automation, which never touches the clipboard; in apps that keep it to themselves (many Electron, Java and custom-drawn apps) it presses Ctrl+Insert and puts the previous clipboard text back ([ADR 0008](decisions/0008-save-from-selection.md)). Elevated windows and password fields give nothing. Line breaks at the end of a selection are dropped. Settings turns selection reading off (`read_selection`). Tab edits the value: its text is selected, so typing replaces it.
- **Key:** with optional modifiers (below). A list under the key box suggests keys that follow the words the vault already uses (see "Key suggestions"); ↑/↓ pick one and → takes it. A "Key tips" box explains keys and modifiers using the key being typed; "Hide tips" turns it off (`show_key_tips`).
- **Enter** saves and closes. Ctrl+Shift+Enter saves and stays open: the value is cleared and the key keeps its parent (`acme.staging.client_id` leaves `acme.staging.`). Shift+Enter is a line break in the value. An empty value is refused.
- **Existing key:** the old value shows (its first line, masked if secret; Ctrl+R shows it all for 10 seconds). Ctrl+Enter replaces it, keeping its aliases and comment; or edit the key.
- A value from the clipboard is cleared from it after saving (see "Clipboard history on save"). Type, comment, aliases with spaces and expiry beyond `@` are edited in the management window. (v2) JSON and `.env` values can be split into child items.

**Key suggestions** ([ADR 0009](decisions/0009-learn-from-picks-and-consistent-keys.md)). Each saved spelling (`prod` next to `production`, `pass` next to `password`) makes the vault harder to search, so the save box steers new keys towards the words already in use. Suggestions only fill the box: **Enter always saves the key as typed**, and taking one keeps any `*`, `!`, `@` and `#` already typed. At most six rows, each with a short note saying why, in this order:
1. **Close segments:** a finished segment (followed by `.`) that the vault does not use in that place, with a close one it does: `stripe.production.` suggests `stripe.prod.` ("instead of production · 12 items"). The place is the topic (first segments; the note says "new topic"), a middle segment (children of the same parent first, then the same depth under any parent), or the field.
2. **Parents** that continue the typed text: `str` suggests `stripe.` and `stripe.test.` ("3 items").
3. **Fields**, after a parent and `.`: those sibling parents have and this one lacks, most siblings first (with `acme.prod.{client_id, client_secret, token_url}` and `acme.staging.client_id`, `acme.staging.` suggests `client_secret` and `token_url`: "acme.prod has it"); for a secret value, secret-sounding names first. Then fields typical for the value's type ("fits this value"): `url` for a URL or connection string, `email`, `host` for an IP, `token` for a JWT or token, `private_key`, `id` for a UUID, and `password` and `secret` for secret text. Narrowed by the letters typed after the `.`.
4. **A close field:** a last segment of three or more letters that nothing above completes, close to a field other keys use or a name in the abbreviation table: `mysql.local.pasword` and `mysql.local.pwd` suggest `password`.

"Close" means the same abbreviation-table row (`pass` and `password`), the same words in another order (`key_secret` and `secret_key`), one a prefix of the other with at least three letters (`prod` and `production`), or one or two letters apart (one for segments of up to five letters, two for longer ones; segments under three letters are never guessed). Matching ignores case. Corrections show their note in the accent colour. Quick add shows the same suggestions as chips.

**Inline modifiers**

| Modifier | Position | Meaning | Example |
| --- | --- | --- | --- |
| `*` | Before or after key | Mark as secret | `*acme.prod.tax_id` |
| `!` | Before or after key | Mark as not secret (override detection) | `!shop.test.order_ref` |
| `@duration` | After key | Expires after a duration: `m`, `h`, `d`, `w` | `acme.staging.access_token @2h` |
| `@date` | After key | Expires on a date | `acme.prod.cert @2027-03-31` |
| `#alias` | After key | Add an alias (another name search finds it by); repeatable | `stripe.test.secret_key #billing #pay` |

**Modifier placement.** `*` and `!` may go directly before or after the key (`*acme.prod.tax_id` or `acme.prod.tax_id*`), never inside it. Using both on one key is rejected. `@` and `#` come after the key, in any order (`key #billing @2h`). In search, a leading or trailing `*` filters secrets; it is never a wildcard.

**Spaces.** Spaces around modifiers are optional and ignored: `acme.prod.cert@2027-03-31`, `acme.prod.cert @2027-03-31` and `* acme.prod.tax_id` are all valid. A space inside the key is an error, never silently removed (`acme.prod tax` is rejected, not saved as `acme.prodtax`).

**Expiry values.** A duration is a positive whole number followed by `m`, `h`, `d` or `w` (`@30m`, `@2h`, `@7d`, `@1w`), at most 100 years (36,600 days). A date is `YYYY-MM-DD` and must exist on the calendar (`@2028-02-29` is valid, `@2027-02-30` is not). Only one `@` is allowed. A date means the end of that day in the user's local time: `@2027-03-31` is still valid all of March 31 and is expired from midnight. A duration counts from the moment of saving. No expiry is later than the end of 9999-12-31 UTC, the last day a KDBX file can hold; a JWT `exp` past it is ignored.

**Aliases.** A `#` alias is shaped like a key (letters, digits, `_`, `-`, dots: `#billing`, `#acme.vat`), so it never holds a modifier character or a space; aliases with spaces (`billing db`) are typed in the management window. Repeats are dropped, ignoring case. Replacing an existing item keeps its aliases and adds the typed ones.

**Expiry behavior.** Expired items are dimmed in results and listed by the `@` filter. By default they are never deleted, because neighbors like the token URL and client ID are still needed to get a new token. Settings, Security, **Delete expired items** (off by default) deletes an item a chosen number of days after it expires: 1, 7, 30 or 90 days. The setting applies to every item, including those that expire on their own (a JWT's `exp`). Deleting happens only while the vault is unlocked: right after each unlock and then every hour, so an item past its time is deleted the next time tuck is opened. All items due are removed in one save (one backup rotation, as for any change) and can be undone together from the management window (see "Delete" under "Management window"). Turning it on, or choosing fewer days, first says how many items it deletes now and asks. Item details show when an expired item will be deleted. It is stored in the vault (KDBX custom data `tuck.delete_expired_after_days`), like the clipboard clear time; off is stored as `off`, and any other value that is not one of the choices reads as off too. The error log records how many items were deleted, never their keys.

## Searching

The search hotkey opens a single search box. A query is a few letters of each part of the key, separated by spaces, plus optional filters, all in any order. Spaces are the way the popup teaches: easier to type than dots, and the order is free (`stripe sec` and `sec stripe` both find `stripe.test.secret_key`). Dots join parts that must come in that order (`stripe.sec`), for a more exact query. Because terms and filters combine, `ip:10.` and `ip: 10.` mean the same thing (IP items matching `10.`).

**Query grammar**

| Query | Matches |
| --- | --- |
| `stripe sec` | `stripe.test.secret_key` and `stripe.live.secret_key`, best first |
| `sec stripe` | The same: words match in any order |
| `stripe.sec` | The same, with `stripe` before `sec` in the key |
| `stripe.test.secret_key` | Exactly that item |
| `google em` | `google.personal.email` and `google.work.email` |
| `ip:` | Every item of type `ip` |
| `ip:postgres` | IP items under `postgres` |
| `postgres ip:` | Same as above; filters can go anywhere |
| `*stripe` | Only secrets under `stripe` |
| `@` | Items that expire: soonest first, expired ones last |
| `billing` | Items whose key, alias or comment contains "billing" |
| `#billing` | Only items with an alias starting with "billing" |

In the search box, `type:` is the only use of `:`. The `*`, `@` and `#` symbols act as filters, mirroring their meaning when saving. `#name` keeps items with an alias that starts with `name`, ignoring case, so the list narrows while it is typed; several `#` filters must all match. A `#` alone does nothing, and `#` before text that cannot be an alias (`#a,b`) is an ordinary term. Plain `billing` still finds aliases too, so the filter is only for narrowing. Several terms must all match; several type filters mean any of those types. A word followed by `:` that is not a type filter (`foo:`) is reported as an unknown filter instead of matching nothing; other text with `:`, such as `203.0.113.10:5432` or a pasted URL (`https://example.com/login`, anything with `://`), is an ordinary term. `.env` values filter as `dotenv:`; an `env:` environment filter was planned and dropped (environments are key segments, so `prod` finds them), and `dotenv:` stays as it is.

With an empty query the popup shows a short hint (words in any order, and the filters), and filters in the query show as chips in the search bar.

**Matching rules**

1. Split the query into words on spaces, each word into segments on `.`, and each key into segments on `.`.
2. Each query segment must match a key segment, by prefix (of the segment or of a word in it, words split on `_` and `-`, so `key` matches `secret_key`), by abbreviation table, or by subsequence (`pw` matches `password`). Within a word, segments match in order.
3. Segments may be skipped: `postgres pw` matches `postgres.local.password`.
4. Several words are matched together, in whichever order fits the key best, each word on its own key segments: `pw postgres` matches `postgres.local.password` exactly as `postgres.pw` does, and ranks the same. Up to five words are tried in every order.
5. Words that do not fit the key together still match one by one: a word may match aliases, comments, type names and non-secret values (for example, part of an IP address or a port), or share a key segment with another word (`postgres pw` in `acme.postgres_pw_dir.notes`). Such an item ranks no higher than a subsequence match. An alias shaped like a key (`acme.vat`) matches the way keys do; any other alias (`billing db`) matches when it contains the word.

**Ranking**, highest first: exact key, all segments matched by prefix, abbreviation matches, subsequence matches, matches in aliases or comments, matches in values. A query segment that matches in more than one way counts in its highest tier: `pw` matches `password` both through the abbreviation table and as a subsequence, so it ranks as an abbreviation match. When a query segment could match more than one key segment, the one that gives the best tier and then the smallest penalty is used (`postgres.pw` on `postgres.pgpw_dir.password` matches `password`). Words matched together rank as one dotted query; words matched one by one rank by the weakest word, and at best as a subsequence match. Within a tier, fewer skipped key segments rank higher (`postgres.pw` puts `postgres.password` above `postgres.local.password`), then matches at the start of a segment and with fewer gaps between letters. Remaining ties break by expiry (with `@`: items not yet expired, soonest first, then expired ones, most recently expired first), then frecency (the use count, halved for every 30 days since the last use), then most recently used, then alphabetically. An empty query lists items by most recently used. Scoring is a small function in `tuck-core` rather than the `nucleo` crate; see [ADR 0003](decisions/0003-own-search-scorer.md).

**Learning from picks** ([ADR 0009](decisions/0009-learn-from-picks-and-consistent-keys.md)). Copying or pasting an item from the search results (Enter, Shift+Enter, Ctrl+Enter, or a click) records a *pick*: the query's text terms, lowercased and sorted (`Stripe sec` and `sec stripe` are one query; filters are not part of it), and the item. An empty query records nothing, and neither does copying from the management window or a note.
- **Which picks apply:** at least two characters typed, and every typed word a prefix of a different word of the pick's query, in any order: `pg` uses the picks made for `pg` and `pgpw`, not those for `p`. A longer stored query counts for less, by the share of it typed so far.
- **Weight:** each pick counts 1, halved for every 30 days without a new pick; picks that faded below 0.05 are dropped. At most 500 are kept, the least recently picked going first.
- **Ranking:** an exact key match first; typing a whole key always wins. Next come items with picks that apply, strongest first, each marked "picked for *pg*" (the query of its strongest pick). Then the rest, ordered as above. With `@`, the expiry order comes before picks. A pick can bring in an item its text no longer matches (an alias since removed); it shows among the learned items, unhighlighted, and filters still apply. Learning only reorders: every match still shows, with its full key, and the first row is selected as always.
- **Storage:** in the vault (see "Security model"), named by the KDBX entry UUID, so renaming an item keeps its picks; deleting an item drops them (undo brings them back). Picks are written with the uses (see "Retrieval and clipboard hygiene"). Settings, **Search history**, **Forget** drops them all and stores when, so that merging with another PC's vault cannot bring them back. The management window's filter does not use picks: the tree shows what the text matches.

**Close matches** ([ADR 0010](decisions/0010-close-matches.md)). When the main results are few, a section headed **Close matches** ("might not be what you meant") lists items found by looser rules, so a typo or a different word for the same thing is not a dead end.
- **When it shows:** at least three characters of text terms typed, fewer than three main results (learned items included), and at least one close match that is not already a main result. With no main results it replaces "No matches". Filters (`ip:`, `*`, `@`, `#alias`) apply as strictly as to the main results.
- **Rules:** an item is a close match when every word matches, under the rules above or a looser one, and at least one word needs a looser one. The looser rules, mildest first:
  1. **Dots in any order:** a dotted term that does not match as a whole is tried as separate words (`pw.postgres` finds `postgres.local.password`).
  2. **Shorter key word:** the word starts with a key word of at least three letters (`production` finds `stripe.prod.secret_key`), or both are in one row of the abbreviation table, either way round (`password` finds `mysql.local.pass`).
  3. **One typo:** the word is one edit (insert, delete or change a letter) from a key word or its start, two edits for words longer than five letters (`postgers` finds `postgres`).
  4. **One word left over:** with three or more words, all but one match; the row says "no match for *prod*".
  Words under three letters are never loosened. Looser rules look at key words (segments split at `_` and `-`) and aliases only; values and comments only match under the main rules, and secret values never.
- **Ranking:** at most five, by the number of words that needed a looser rule (fewer first), then the strongest rule needed (in the order above), then frecency, then alphabetically. Picks do not reorder close matches. (ADR 0010 also ranked by skipped key segments; among at most five rows found by loose rules it rarely decides anything, so it was left out.)
- **Display:** rows are dimmer than main results until selected; matched letters are bold as usual, and the letters a looser rule matched are underlined, so the reason is visible.
- **Selection:** with main results, the first is selected as always and ↓ moves on into the close matches. With only close matches, nothing is selected: Enter does nothing and the legend says "↓ to pick a close match". A click uses the row. Using a close match records a pick like any result (see "Learning from picks"), so next time it can rank as a main result. The management window's filter does not show close matches.

**Abbreviation table (built-in rows, user-editable)**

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

Names match whole words inside a key segment, with words separated by `_` or `-`: `sec` finds `secret_key` because `secret` is a word in it, while `key` does not match `keyboard`. Matching ignores case. Most short forms also match by subsequence (`pw` in `password`); the table adds matches that subsequence misses (`link` finds `url`), a higher ranking tier, and the secret-by-name rule. Close matches, save suggestions and the notes nudge use it too.

**Editing the table** ([ADR 0011](decisions/0011-editable-abbreviation-table.md)). Settings, Search, **Abbreviations** opens the table in place of the settings page:
- **Your rows:** short forms, the words they stand for, and a **Secret** switch, edited in place; several words in a field are separated by commas or spaces. **Add row**, **Delete**. Enter moves to the next field.
- **Built in:** each row can be turned off, or copied with **Copy to my rows**, which turns the built-in row off and adds an editable copy. Built-in rows cannot be edited in place. A built-in row added in a version newer than the table's last save is marked **new**.
- **Reset to built-in…** (after a confirmation) deletes your rows and turns every built-in row back on in the editor; Save keeps it.
- **Try a word** shows which row a word belongs to in the table as edited, and what it also finds.
- **Save** (Ctrl+S) checks every row and saves only if all follow the rules; otherwise each row that does not says why, and nothing is saved. Esc goes back to Settings, asking first when there are unsaved changes, and so does leaving the page another way. The table in use changes at once: search, close matches, suggestions, the secret-by-name rule and the notes nudge.
- **Rules for your rows:** at least one short form and one word; words are lowercase ASCII letters, digits, `_` and `-` (typed capitals are lowered), at most 32 characters; a short form may be in one row only, across your rows and the built-in rows that are on (a duplicate says which row has it); at most 200 rows of your own. One-letter short forms are allowed, with a note that they match a lot. Blank rows are dropped when saving.
- **Secret switch:** it decides what new saves are marked as, never items already saved, whose secret flag is changed only on the item. Turning off a secret built-in row asks first, because new items named that way are then saved unmasked unless marked with `*`.
- **Stored form:** only the changes, as JSON in KDBX custom data (`tuck.abbreviations`): `{"version":1, "off":[ids], "known":[ids], "rows":[...]}`. `off` names built-in rows turned off by a stable id (the row's first expansion, never changed once released); `known` lists the built-in rows there were at the last save, so later ones are marked new (this field is not in ADR 0011's example; it is how "new until the table is next saved" is known); `rows` are your rows. The table in use is the built-in rows not turned off, in their order, then your rows. Unknown ids are kept and ignored. A stored table that cannot be read (a newer version, edited by hand) is ignored: the built-in table is used, the editor says so, and saving replaces it; it is never an error for search or save. Saving the table is a full vault save, with a rolling backup.

**Dropdown rows.** Each row shows the key as the title and the value underneath, with a type badge. Secret values are shown as dots only, with no characters of the value. Expired items are dimmed. When results tie closely between environments, such as `stripe.test.secret_key` and `stripe.live.secret_key`, both are shown; the app never auto-selects one silently.

## Type detection (v1)

Detection is deterministic and local: parsers first, heuristics second, the user always last. No AI in v1.

| Type | Filter | How it's detected | Secret by default |
| --- | --- | --- | --- |
| JWT | `jwt:` | Three base64url parts; header decodes to JSON with `alg`. Reads `exp` for expiry. | Yes |
| PEM key | `key:` | `-----BEGIN ... KEY-----` block | Yes |
| Connection string | `conn:` | URI scheme like `postgres://`, any URI with a password (`smtp://user:pw@host`, `https://user:pw@host`), or `Server=...;Password=...` pairs | Yes |
| URL | `url:` | Parses as http(s) URL | No |
| IP address | `ip:` | IPv4 or IPv6, with or without a port (`203.0.113.10`, `203.0.113.10:5432`, `[2001:db8::1]:8080`). The port shows in the type badge and is searchable. | No |
| Email | `email:` | Address syntax, without `:` or `/` (so `user:pw@host` is never an address) | No |
| UUID | `uuid:` | 8-4-4-4-12 hex pattern | No |
| JSON | `json:` | Parses as a JSON object or array | If a field name is secret-named (below) |
| Env lines | `dotenv:` | Every line is `KEY=value` | If a name is secret-named (below) |
| Command | `cmd:` | Starts with a known binary (`ssh`, `curl`, `docker`, `git`, `kubectl`, `psql`, `npm`...) or contains flags | If a `--flag` or leading `NAME=` is secret-named, or `mysql -p<password>` (below) |
| Token | `token:` | High-entropy string of 20+ characters that is not a host name, or a known token prefix (`sk_`, `ghp_`, `AKIA`...) | Yes |
| Text | `text:` | Fallback | No |

**Priority.** The first matching detector in the table wins. A secret-named key segment marks the item secret even if the value looks like plain text: a segment is secret-named when one of its words is a short or expansion from a row marked secret in the abbreviation table (`postgres.local.password`, `aws.dev.access_key_id`, `acme.prod.db_pw`). JSON, env lines and commands that name a secret inside them are secret as a whole, since the value shows in one preview: a JSON field name, an env line name, a `--flag` name or a `NAME=` before a command is secret-named by the same rule, with camelCase split into words (`clientSecret`), or when it ends with a secret word of five or more letters (`PGPASSWORD`, `GHTOKEN`). `-p` with the password attached counts for `mysql`, `mysqldump`, `mysqladmin`, `mariadb` and `mariadb-dump`. `*` and `!` override everything.

**Host names.** A dotted host name with an optional port (`smtp.example.com:587`) is plain text, not a token, even when its digits make it look random. The rule is narrow, because a token taken for a host name would be shown unmasked: the last label is letters only, no label mixes upper and lower case or contains a long random part, and a port is 1 to 65535. Anything else that looks random stays a token, including a long name without a dot.

**Names.** Badges and the type picker show the Type column (`PEM key`, `IP address`); filter chips show the filter, as typed. The token type was called `secret` before 1.0 (renamed so it is not confused with the secret flag) and is still stored under that name, so older vaults read back unchanged.

**Source lists.** Known token prefixes can start from public secret-scanner rules such as gitleaks. Each detector gets unit tests with real-looking samples and near-misses.

## Retrieval and clipboard hygiene

From the search popup, the selected value goes to the app the user was in before the popup opened.

| Key | Action |
| --- | --- |
| Enter | Copy to clipboard, close popup |
| Shift+Enter | Paste into the previous window (auto-paste; also copies) |
| Ctrl+Enter | Copy without closing, to grab several fields in a row |
| Ctrl+R | Reveal a masked value in the popup for 10 seconds |
| Ctrl+O | Open the management window on the selected item |
| Esc | Close |

**Enter pastes** (`enter_pastes` in config.json, off by default; Settings, applies at once) swaps Enter and Shift+Enter: Enter pastes and Shift+Enter copies and closes, and clicking a row pastes. The legend, the row's paste hint and the shortcut list follow the setting.

Each result row shows the key, with the characters the query matched in bold (typed letters for a subsequence match, the whole word for an abbreviation match, so `link` bolds `url`), and below it one line of the value: the first line, shortened, for normal items; `••••` for secrets until Ctrl+R. A chip shows the detected type, except plain `text`. The keyboard-selected row ends with a hint for the auto-paste key (⇧↵, or ↵ with Enter pastes); mouse hover only highlights. The legend at the bottom shows the main shortcuts (see "Popup views" for which). Tab does nothing in the search box, so focus stays there; Ctrl+Tab switches views.

**Auto-paste** copies the value as Enter does (excluded from history, cleared after the clear time), returns focus to the window that was active when the hotkey was pressed, waits until Shift, Ctrl and Alt are released, and presses Ctrl+V. The value stays on the clipboard afterwards instead of the previous text coming back: some apps take the focus back but not into the field that had it, so the paste lands nowhere, and the value is then one Ctrl+V away. If the paste fails outright (the window cannot be focused), the popup says the value was copied instead. Opened from the tray, there is no window to paste into, so the value is only copied and the popup closes. Windows blocks synthetic key presses into elevated (administrator) windows from a normal app; there, press Ctrl+V after the copy.

The first prototype typed the value as one Unicode keystroke per character instead, which keeps it off the clipboard. Long and multi-line values arrived garbled (dropped and repeated characters) in busy apps, Enter presses could submit forms, and typing is slow for long values. Typing as keystrokes may come back later as an option for fields that block pasting.

**Clipboard rules for every copy**

- Set the Windows format `ExcludeClipboardContentFromMonitorProcessing`, which keeps values out of Win+V history, cloud sync and clipboard managers. (`CanIncludeInClipboardHistory` and `CanUploadToCloudClipboard` cover only one of those each; the clipboard library advises against setting them on top.)
- Clear the clipboard after the clear time, only if it still holds the copied value. An auto-paste counts as a copy. The time is 30 seconds by default; Settings, Security, **Clear the clipboard after** offers 10 s, 15 s, 30 s, 1 min, 2 min or 5 min. There is no "never": clearing is part of clipboard hygiene. It is stored in the vault (KDBX custom data `tuck.clipboard_clear_seconds`), since it is about the data and travels with the file; a stored value that is not one of the choices reads as 30 seconds. A copy keeps the time it was made with. Confirmations say the time used ("Copied · clears in 2 min").
- Update the item's `last_used_at` and use count for ranking, and from the search results record a pick (see "Learning from picks"), in memory at once. The file gets them with the next save, or after 30 seconds without use, when the vault locks, or when tuck quits: each save derives the key again (Argon2, about half a second and 64 MiB), too much for every copy, and several copies in a row cost one save. A crash loses only the uses since then. This save keeps the rolling backups as they are, so copying cannot push real edits out of them.

**Clipboard history on save.** A copied value may be in Win+V history before tuck sees it, and so may a selection read with Ctrl+Insert; one read through UI Automation never is. After saving a value from the clipboard, tuck clears the clipboard (if it still holds the value). After saving a value from the clipboard or a selection, it also deletes the Win+V history entries whose text is the saved value (line breaks at the end ignored), among the 25 newest, with the WinRT clipboard API (`Clipboard.GetHistoryItemsAsync` and `DeleteItemFromHistory`, `platform/history.rs`). That class refuses multithreaded (MTA) callers, which Rust and Tauri threads are, so each removal runs on a thread of its own set up as single-threaded with `RoInitialize`. It runs before the save command returns, while the popup is still in front, and the confirmation says "removed from clipboard history". History turned off, or Windows refusing access, leaves history alone and does not fail the save; the error log records the outcome, never the value. Other history entries are compared as UTF-16 in place and never logged. Since 0.8.0 (#11); the release checklist checks it on Windows.

## Popup views

The popup has views, one per hotkey: **Search** (Ctrl+Alt+K), **Save** (Ctrl+Alt+J) and **Notes** (Ctrl+Alt+N). A hotkey opens the popup on its view. Pressing another view's hotkey while the popup is open switches to that view; pressing the hotkey of the view already showing closes the popup.

- **Switching:** Ctrl+Tab goes to the next view and Ctrl+Shift+Tab to the previous one, wrapping around. A strip of view names at the top of the popup shows where you are and takes clicks. Tab and the arrow keys keep their jobs inside each view (Tab moves between the key and the value in Save; → completes a suggestion).
- **State:** each view keeps what was typed while the popup stays open, so switching away and back loses nothing. Closing the popup clears Search and Save; notes are saved as you type.
- **Value:** Save takes its value when it is first shown in an opening, and not again after that, so a value being edited is never replaced. Only the save hotkey on a closed popup reads a selection; switching views reads the clipboard.
- **Locked vault:** Search and Save need the vault; while it is locked they show the unlock screen, then the view that was asked for. Notes are not in the vault and work while it is locked.

**Legend.** Each view's legend shows at most three shortcuts: the main action and the one or two that are most useful right then. A shortcut shows only when it applies: Reveal when the selected item is secret, Replace when the key already exists. Shortcuts everyone knows (Esc to close, arrow keys) are left out. The legend ends with **Ctrl+/ Shortcuts** (also a button), which shows the shortcut list in place of the view: every shortcut of that view, those for all views (Ctrl+Tab, Ctrl+O, Esc) and the hotkeys, grouped. Ctrl+/ or Esc goes back to the view; typing does nothing while the list shows. One Esc press does one thing: an Esc that goes back (from the shortcut list, the notes list, a pasted-secret bar) never also closes the popup, even held down; closing takes another press. So the legend stays short however many shortcuts the popup grows, and nothing is hidden for good.

| View | Legend |
| --- | --- |
| Search | ↵ Copy · ⇧↵ Paste (an item selected) · Ctrl+R Reveal (a hidden secret selected), or ↓ to pick a close match (only close matches, nothing selected) · Ctrl+/ Shortcuts |
| Save | ↵ Save and Ctrl+⇧↵ Save and add another, or only Ctrl+↵ Replace when the key exists · Ctrl+R Show old value (replacing a secret not shown yet), → Complete while suggestions show, otherwise Tab Edit value / Back to key · Ctrl+/ Shortcuts |
| Notes | Ctrl+N New note · Ctrl+L All notes · Ctrl+D Open in window · Ctrl+/ Shortcuts; in the list: ↵ Open (↵ Go to its window on a note open in one) · Del Delete (a note selected, not open in a window) · Esc Back to the note, or while asking: ↵ Delete · Esc Keep; with a pasted secret: Ctrl+↵ Move to the vault · Esc Keep in the note; in a note window: Ctrl+P Pin on top, or Unpin while pinned · Ctrl+W Close |

## Management window

A normal desktop window for everything that doesn't belong in the popups: organizing, editing and settings. It opens from the tray menu (Manage…) and with Ctrl+O in the popup, which hides the popup and selects the item highlighted there. It is created when opened and destroyed when closed, so no revealed value or unsaved edit stays behind in a hidden window. When the vault is locked it shows the popup's unlock screen; locking (by hand in either window, from the tray or by the unlock policy) drops unsaved edits and revealed values in every window. An unlock that is still deriving its key when the vault locks is dropped.

- **Vault tree:** on the left, items as a tree built from dotted keys (`stripe` > `test` > `secret_key`), siblings sorted by name; a key can be an item and a branch at once (`acme` and `acme.staging.token`). A secret shows a lock, other types a chip, expired items are dimmed. The filter box above it takes the search box grammar (terms, `ip:`, `*`, `@`) and uses the same ranked search; while filtering, every match is shown with its branches open and the best match is selected. ↓ in the filter box moves into the tree and ↑ on its first row moves back; in the tree ↑/↓ move, → opens a branch or goes to its first child, ← closes it or goes to the parent, and focus stays in the tree. Ctrl+F returns to the filter from anywhere. An **Expiring** button toggles the `@` filter: items that expire, expired ones last. There is no separate list of expired items.
- **Details:** on the right, the selected item's key, value, type, secret flag, expiry, aliases, comment, and created / updated / last used times, all edited in place. **Copy** puts the value on the clipboard with the rules above. Nothing is saved until **Save changes** (Ctrl+S); unsaved edits are kept until the user saves or discards them, and selecting another item or closing the window asks first. The value is masked for secrets and a one-line preview otherwise; **Reveal** (Ctrl+R) shows it for 10 seconds, and **Edit value** fetches it the same way to edit. Changing the value detects the type again unless the user picks one. The expiry takes the save box grammar without `@` (`2h`, `2027-03-31`) or can be removed. Saving a new key renames the item in place (the KDBX entry keeps its identity, history and usage count); a key taken by another item is refused.
- **Quick add:** the **Add** button under the tree opens a pane for saving many items in a row without the save hotkey. It starts with the selected branch (or the selected item's parent) typed in, takes the save box grammar (`*`, `!`, `@2h`) with the same live feedback (type, secret, expiry, a key that already exists, similar keys), and saves with Ctrl+S; Enter in the key field moves to the value. After each save the value is cleared and the key keeps its parent (`acme.staging.`), so the next sibling is quick to type; the items added in this pane are listed and open on click. When the key already exists, a warning shows its current preview and the button reads **Replace** (aliases and comment are kept). A typed value counts as unsaved work. Bulk import (pasting an `.env` or CSV) is Later.
- **Branch overview:** selecting a branch lists every item at or below it, whatever the filter shows: the key below the branch, the type, the preview of a non-secret value (secrets are masked; no value is sent for them), and when it expires or was last used. A summary line above counts the items, secrets, expired items, items that expire within 30 days and items not used in 90 days (never used counts). Clicking a row opens the item; its **Copy** button copies the value (in Rust, with the usual clipboard hygiene) and reads **Copied** for 2 seconds. Each row has two lines: key, type and Copy; then the preview and the dates. **Add item here** opens Quick add with the branch typed in.
- **Rename a branch:** the branch pane also renames all its items at once (`acme` to `acme-corp` renames `acme`, `acme.staging.token`, …). If any new key is taken, nothing changes. Each item keeps its old key in its history, as a single rename does.
- **Delete:** Delete… (or the Delete key outside text fields) asks first, then removes the item. A bar at the top of the window then says what was deleted, with **Undo** (Ctrl+Z outside text fields, where Ctrl+Z undoes typing): it brings the item back with its history, attachments and picks, dated as changed now, leaves everything else as it is, and opens the item. Items deleted automatically because they expired (see "Expiry behavior") show in the same bar ("Deleted 2 expired items, starting with `acme.staging.access_token`"), and Undo brings them all back. Only the last delete can be undone, and only until anything else is saved, from this window or the popup, or the vault locks. The deleted items are kept in memory for this, like the open vault itself. There is no trash; the vault's rolling backups still hold a deleted item until they rotate out.
- **Settings:** the fields of config.json, in sections: **Hotkeys**, **Search**, **Save box**, **Notes**, **Security** and **App**. Each setting is a row with its name, a sentence on what it does, and its control (a switch, a hotkey, a path box or a button); a path box takes a typed or pasted path, or **Choose…** picks one in the Windows file or folder dialog; clicking a switch's text flips it too. Everything applies at once, except choosing another vault file, which applies after a restart that the page offers; a preset without quick unlock also forgets the kept password. Problems found at startup are shown at the top of the page.
- **Hotkeys:** Search, Save and Notes, set by clicking one and pressing the combination (the current hotkeys are off while recording). It needs Ctrl, Alt or Win, unless the key is a function key, since a Shift-only hotkey would swallow typed capitals; the new one is registered before the old one is released, so a hotkey that Windows or another app owns is reported at once and the old one keeps working. Under the hotkeys a tip suggests one-handed hotkeys, such as Ctrl+` (the key under Esc) or a function key, and warns that a hotkey takes the combination away from apps that use it (code editors toggle their terminal with Ctrl+`). The defaults stay Ctrl+Alt+letter.
- **Search:** Enter pastes (`enter_pastes`; see "Retrieval and clipboard hygiene"), **Abbreviations** with **Edit…** (see "Editing the table"), and **Search history** with **Forget**, which drops every pick at once (see "Learning from picks"). It saves without rotating the backups, so backups made earlier keep the old history until they rotate out.
- **Save box:** use selected text (`read_selection`) and key tips (`show_key_tips`).
- **Notes:** formatting (`notes_formatting`) and the notes folder (`notes_path`; **Choose…** opens the folder dialog in the folder in use), under a reminder that notes are not encrypted. Notes already written stay in the old folder.
- **Security:** the unlock preset (see "Unlock policy" under "Security model"), **Clear the clipboard after** (see "Retrieval and clipboard hygiene") and **Delete expired items** (see "Expiry behavior"), both shown while the vault is unlocked, which the management window always is, and the master password row, whose **Change…** button opens the form: current password, new password twice, **Change password**. The current password must open the vault file as it is on disk, so someone at a PC left unlocked cannot take the vault over. The vault is saved under the new password with its key derivation settings unchanged. The rolling backups are encrypted with the old password, which may be why it is being changed, so they are deleted and replaced by one backup of the new file; a backup that cannot be deleted (a file held by sync) is listed for the user to delete. The password kept for Windows Hello is replaced by the new one. Like the old one, the new password cannot be recovered.
- **App:** **Theme** (`theme`: `system`, the default, `light` or `dark`) makes every open window, its title bar included, light or dark at once; **Same as Windows** follows the Windows app mode as it changes; "Start with Windows" (on by default) runs tuck in the tray at sign-in, once a vault exists; the vault file; "Open log folder" shows the error log (see "Running in the background").
- **Vault file:** a typed path or **Choose…**, which opens the file dialog (`*.kdbx`) in the vault's folder, picks another vault for the next start. A path to a file that does not exist yet is allowed (tuck offers to create a vault there); a file that exists must be a KDBX 4 vault, checked from its header before it is used, so a wrong pick is refused at once (KDBX 3 gets the "save it as KDBX 4" message). **Move…** moves the open vault and its rolling backups to a folder picked in the folder dialog, after a confirmation that names the folder, and tuck keeps using it there at once, still unlocked: every file is copied and read back before any original is deleted, so a failed move leaves the vault where it was; a name already in use in the folder, or a vault changed on disk since it was opened, refuses the move. config.json then points to the new place (if it cannot be written, the files are moved back). Old files that cannot be deleted (held by sync) are listed for the user to delete. Moving is off while another vault file is chosen for the next start. The dialogs are the Windows common item dialogs, through the `windows` crate (`platform/dialog.rs`), each on a thread of its own and owned by the management window.
- **Later:** drag-and-drop reorganizing.

## Notes

A plain-text scratchpad in the popup for the rough notes developers keep in text files: open with a hotkey, type, close; nothing to save or name. Notes are **not encrypted** and are not part of the vault ([ADR 0005](decisions/0005-plaintext-notes.md)); the view says so.

- **Opening:** Ctrl+Alt+N (`notes_hotkey` in config.json, set in Settings like the other hotkeys), the tray menu's **Notes**, or Ctrl+Tab from another view opens Notes, showing the last edited note with the cursor at the end; with no notes yet, a blank new note. No unlock is needed: while the vault is locked, Notes work as usual and Search and Save show the unlock form. A header shows the note's title, with a quiet line under it saying when the note was last written and how many words it has ("Edited 5 minutes ago · 340 words"; "Edited just now" while typing, the time moving on while Notes is shown; "Saves as you type" on a blank new note; words are runs of text with a letter or digit, after list, heading and quote marks, so a key chip is one word), and **Not encrypted** (**Not encrypted · in OneDrive** when the folder is in OneDrive, which uploads it), and a button that opens the note in its own window (see Note windows). The note icon before the title turns into a small grey ring while the note has changes not saved yet, from the first keystroke until the save is done (the words are in its tooltip and for screen readers); nothing else shows the save state. Ctrl+Alt+N skips notes open in a window: it opens the last edited of the others.
- **Storage:** one Markdown file per note in `Documents\tuck\notes`, and pasted images in its `attachments` folder (see Images) (`notes_path` in config.json; a relative path is taken from `Documents\tuck`, like the vault path). Settings changes the folder at once; notes already written stay in the old one. It refuses while a note window is open, since it saves to the folder in use. The file name is fixed when the note is created, from its creation time (`2026-12-08-143205.md`), so it never changes while typing and sorts by date; the note's title is its first line. The files can be opened, searched and backed up with any tool.
- **Saving:** automatic, half a second after typing stops and when the popup closes or switches view; written to a temporary file and renamed over the note, so a crash cannot leave half a note. A new note gets its file at the first save with text, so an untouched blank note leaves nothing behind. If the file changed on disk since tuck read it, tuck keeps both: its own text in the note and the other version as `<name> (changed elsewhere).md`. A note keeps its line endings (CRLF from Notepad stays CRLF) and a UTF-8 byte order mark if it had one; new notes use `\n`.
- **Editing:** a plain text field. Tab types a tab character, as in Notepad; Ctrl+Tab still switches views. Ctrl+N starts a new note (the current one is saved first). A note over 1 MB opens read-only and one over 8 MB, or one that is not UTF-8 text, is not opened: the view says to use another editor.
- **List:** Ctrl+L (in the editor) shows all notes in place of the editor, most recently edited first, each with its title, a line of its text and when it was last edited; the open note is marked. With the box empty, the notes are grouped under **Today**, **Yesterday**, **Previous 7 days** and **Earlier** (by the local calendar); ↑/↓ step over the group labels. A filtered list is ordered by match, so it has no groups. The current note is saved first, so the list shows it as it is. The box filters by title and text: every word must appear, ignoring case, and notes with every word in the title come first. A line under the title shows where the words matched. ↑/↓ select, Enter or a click opens the note in the editor with the cursor at the end, Esc or Ctrl+L goes back to the open note, Ctrl+N starts a new one. A file tuck cannot read as text is listed by its file name.
- **Delete:** a note open in a window cannot be deleted (the window would save it back): the list says to close its window first. Otherwise Del in the list (with the cursor at the end of the filter box, so Del still edits the filter otherwise) asks first: Enter moves the file to `notes\deleted`, which tuck never empties; Esc or any other key keeps it. Deleting the open note leaves a blank new note in the editor.
- **Secrets nudge:** when pasted text is a secret by the rules that make a vault item secret (a token, a URL with a password, a secret-named environment line, …; see "Type detection"; the whole paste is checked, then each of its lines), a bar under the note says so and offers to move it to the vault. While the bar shows, the note is not saved, so a secret that is moved never reaches the file. Ctrl+Enter opens a key field with the save box grammar; Enter saves the value in the vault (Ctrl+Enter replaces an existing key) and the pasted text in the note becomes a key chip, `[[postgres.local.password]]` (see Key chips). If the vault is locked, the unlock form shows and the popup comes back to Notes to finish. Esc keeps the text in the note, which then saves; closing the popup with the bar showing also saves it, so typed text is never lost. Nothing is scanned except pastes.
- **Key chips:** a vault key written `[[postgres.local.password]]` shows as a chip: the cursor steps over it as one character, and clicking it copies the value as Enter does in Search (the popup stays open; a locked vault shows the unlock form, then copies). The file keeps the plain text, so the note reads the same in other editors ([ADR 0007](decisions/0007-notes-editor-and-key-chips.md)). Pointers written before chips, `→ vault: key`, show as chips too and are left as they are. Typing `@` at the start of a word, or `[[`, opens a list of vault keys under the cursor, ranked like Search, with secrets marked; ↑/↓ choose, Enter or Tab puts the key in as a chip followed by a space, Esc closes the list only (one Esc does one thing). `@` inside a word (`admin@example.com`) opens nothing. While the vault is locked the list says so, and Enter shows the unlock form. Backspace right after a chip selects it, and the next Backspace removes it (Delete the same, before a chip), so a chip is never removed by a keystroke meant for the letter before it. A chip for a key that is not in the vault looks the same; clicking it says so.
- **Links:** a web link in a note (`http://` or `https://` and a host, without the punctuation that ends the sentence around it) is underlined, with formatting on or off. Ctrl+click opens it in the default browser; a plain click places the cursor, so links are edited like any text. Only `http` and `https` links are opened, checked again by the app (`tuck_core::notes::web_link`): the link is handed to Windows, and any other scheme (`file:`, a custom protocol, a path) could start a program or open a file named by whoever wrote the note. tuck makes no connection itself.
- **Images** ([ADR 0014](decisions/0014-images-in-notes.md)): pasting an image with no text on the clipboard (a screenshot, a copied picture) saves it in `notes\attachments` and writes `![](attachments/2026-12-31-101500.png)` on a line of its own where it was pasted (splitting the line if the cursor was in the middle of one), with the cursor on the line after. The file is named from the time, like a note. Only PNG, JPEG, GIF and WebP images of at most 10 MB are taken, recognised by their bytes, not by a name or the type the clipboard claims. Each paste says "Image saved in the notes folder (not encrypted, like notes)": an image is a plain file like the note, and a screenshot is not checked for secrets.
  - **Shown** with formatting on: a line that is only `![alt](attachments/NAME)` is drawn as the image at its own size, at most the note's width and 480 px high, with the alt text as a caption. Clicking it shows the line as text with the cursor at its end, to edit or delete; it is drawn again once the cursor leaves the line. Ctrl+click opens the image in the default image viewer. An image that is gone shows "Image not found" and the file name. With formatting off the line stays text, like all Markdown.
  - **Only images in the attachments folder are shown.** An image with a web address (`![](https://…)`) is never loaded, so a note cannot make a connection or tell anyone it was opened; nor is one in another folder, one with text around it on its line, or one inside a code block. Names allow ASCII letters, digits, `-`, `_` and `.` with an image extension, so a name cannot leave the folder (`tuck_core::notes::is_image_name`, checked again by the app), and a file there is shown only if its bytes are an image.
  - **Copying:** a note's text is copied as Markdown, so an image copies as its `![](attachments/…)` line. Pasted into another tuck note it shows the same image; pasted into another app it is that line, not the picture. Text copied together with pictures (from a web page, say) pastes as its text only: an image is taken only when the clipboard has no text.
  - **Deleting a note** also moves its images to `notes\deleted\attachments`, unless another note still refers to them. Deleting the line leaves the file in place, so Ctrl+Z brings the image back.
  - Image lines are not part of the title, the list snippet or the word count. The list filter does not search them.
- **Slash menu:** `/` typed at the start of a line (after its indent, with nothing after the cursor, outside code blocks) opens a menu of blocks under it: Heading 1–3, Checklist, Bulleted list, Numbered list, Quote, Code block, Table and Divider. Letters typed after the `/` filter it by the label's words and a few others (`todo` finds Checklist); ↑/↓ choose, Enter or Tab puts the block's Markdown in place of the `/word`, Esc closes the menu only and keeps the text. When nothing matches the menu goes away, so a path typed at the start of a line (`/usr/bin`) is just text and Enter is a line break. Headings, quotes, code, tables and dividers start at the margin; list items keep the line's indent, and a numbered item is numbered on from the list it joins. Code block writes both fences with the cursor between them, and a line after when the block ends the note. Table writes a two-column table with one empty row, with "Column 1" selected to type over.
- **Note windows:** Ctrl+D ("detach") in Notes, or the **Open in window** button in the header, opens the note in its own window: an ordinary, resizable desktop window with the note's title, a taskbar button and an entry in Alt+Tab, so it can be reached without the hotkey. In the list, Ctrl+D opens the selected note this way. The note is saved first (if that fails, the error shows and no window opens), the popup hides, and the next time Notes opens it starts on another note: a note open in a window is edited there only, so two places never save the same file. One window per note; Ctrl+D on a note that has a window already brings it to the front, and so does Enter in the list, which marks these notes **in window**. Ctrl+D on a blank new note opens a window with a new note, which gets its file at its first save like any note. While the secrets nudge shows, Ctrl+D waits for its answer.
  - The window is the Notes editor for that one note: the same saving, read-only rules and secrets nudge, and it works while the vault is locked. Moving a pasted secret to a locked vault shows the unlock form in the window; Esc goes back to the note. Ctrl+N, Ctrl+L and Ctrl+D do nothing there. It can be made as small as 240×160, the size of a sticky note; a narrow window leaves the "not encrypted" mark out of the header, which the popup and wider windows show.
  - **Pinning:** Ctrl+P in a note window, or the pin button in its header, keeps the window on top of other apps, like a sticky note; again, and it is an ordinary window. A window opens unpinned. Ctrl+P and Ctrl+W work wherever the focus is in the window. Other apps work as usual beside and under a pinned note: it floats without taking the focus, and it can still be moved, resized, edited and minimized. While pinned, the button is highlighted and says **Unpin**. Several notes can be pinned; the one used last is on top of the others, and the popup opens above them all.
  - **Pinning and maximizing** do not go together, as a maximized note on top would hide every other app: pinning a maximized window first puts it back to its normal size, and maximizing a pinned one unpins it.
  - **Only windows can be pinned.** The popup has no pin button. Ctrl+P opened the window before 0.9.0, so in the popup's Notes it now says "Ctrl+D opens this note in a window, where you can pin it".
  - **Limits:** a pinned note also shows over presentations and in a shared screen; minimizing or unpinning hides it. Apps that take over the whole screen, such as some games, can still cover it.
  - **Closing:** Ctrl+W, the window's X or Alt+F4 saves the note and closes the window (Ctrl+W keeps it open, with the error, if the note cannot be saved), which is destroyed like the management window; the note is then edited in the popup again. Unpinning never closes it. The note is saved too whenever the window loses focus, so quitting tuck from the tray loses nothing typed.
  - **At start:** notes that were open in a window reopen when tuck starts, also when Windows starts it at sign-in, without taking the focus, and the pinned ones are on top again. Each window comes back at the size and place it had, recorded when the window is left (not while it is dragged); a minimized or maximized window keeps the place it had before, and one whose place is on a monitor no longer connected opens centred. Quitting tuck keeps the windows for the next start; only closing one ends that. The list is `pinned-notes.json` next to config.json (the name from when every note window was called pinned), with `pinned` for each note. A missing `pinned` means no, so notes pinned before 0.9.0 come back as ordinary windows. A note whose file is gone is dropped from the list, and a damaged file counts as an empty list.
- **Privacy:** note text is never logged. Copying from a note is a normal copy, without the clipboard rules for vault values.
- **Editor:** a CodeMirror 6 editor showing the file's text unchanged, with only the plain editing keys (Enter is a plain line break, Ctrl+Z/Ctrl+Y undo and redo; each note has its own undo history) plus the Markdown helpers below. Formatting and chips are drawn over the text, so the files never change because of them ([ADR 0007](decisions/0007-notes-editor-and-key-chips.md)).
- **Markdown helpers** (with formatting on or off):
  - Lists: Enter in a list item starts the next one the same way (`- `, the next number, `- [ ] `), and Enter on an empty item ends the list. `[] ` or `[ ] ` typed at the start of a line becomes `- [ ] `. Ctrl+Enter works on every selected line: checkboxes are ticked, or unticked when all are ticked, and other lines (list items or text) become checkboxes. Shift+Enter starts a line inside a list item, indented under its text without a marker, or inside a quote, starting with `> `; Enter after a quote line is a plain line break, which ends the quote. Numbers in a list are counted on from its first item after every helper, so no two items share a number.
  - Tab and Shift+Tab: Tab in a list item makes it a sub point, indented by a tab (a numbered sub point starts at 1), and Shift+Tab moves it back out. With a selection, Tab indents the selected lines and Shift+Tab outdents them; without one, Shift+Tab outdents the line and Tab types a tab (in a code block, the block's indent step).
  - Ctrl+B and Ctrl+I put `**` or `*` around the selection, or take them off; Alt+Up and Alt+Down move the line or the selected lines, numbering the lists they leave and join again.
  - Code blocks (between ```` ``` ```` or `~~~` fences): Enter keeps the line's indent, and Enter at the end of an opening fence with no closing fence adds the closing fence, with a line after it when the block ends the note; Down on a closing fence at the very end adds a line too, so the cursor can always leave the block. The indent step is the block's own: a tab if a line starts with one, else its smallest indent in spaces, else two spaces. A multi-line paste is fitted to the block: the indent its lines share is taken off (the first line counts only if it starts with a space or tab) and the current line's indent is put on lines 2 and after; Ctrl+Z brings back the paste as it was. Ctrl+Shift+F lays out JSON in the block with two-space indents, copying strings and numbers as written; text that is not valid JSON is left alone. Ctrl+Shift+C copies the block's code, as its Copy button does. An edit that takes the fence off a block's opening line (the line deleted, or no fence character left at its start) removes the closing fence in the same step, so it never opens a new block over the rest of the note; Ctrl+Z brings both back. The list helpers and Ctrl+Enter do nothing in code.
- **Formatting** (`notes_formatting` in config.json, on by default; Settings, or the button in the notes header, which applies at once): the Markdown marks are hidden and the text is drawn formatted, in the UI font like a note app; code, inline code and key chips stay in the mono font. Off shows the file in the mono font.
  - Line marks are hidden and the cursor steps over them as one: headings (`#` to `###` sized, deeper ones like `###`), quotes (`> `, drawn with a bar), bullets (a dot, a ring, then a square by level), numbers (`1.` at the first level, `a.` at the second, `i.` at the third, then again; the file keeps its digits), and checkboxes, drawn as boxes that a click ticks (ticked items struck through). A cursor placed before a line's text moves to its start, and Backspace there takes the mark away, leaving plain text. An empty heading or quote shows a grey hint ("Heading 1", "Quote"). A heading with a checklist right under it shows how many of its boxes are ticked, "2/4", with a ring that fills as they are ticked (brass once all are). The list must start on the line after the heading, with no blank line between, and runs to a blank line, a heading, a code fence or text at the margin; its indented sub items count. Only that list counts: a heading does not report boxes further down its section or under its sub headings.
  - `**bold**`, `*italic*`, `~~struck~~`, `==highlighted==` and `` `code` ``: the marks are hidden unless the cursor is in the span or next to it, where they show dimmed. `~~` and `==` count only at the edges of words, so `x==1 && y==2` is not highlighted. Ctrl+Shift+X and Ctrl+Shift+H put `~~` or `==` around the selection, or take them off (with formatting on or off). A line of `---`, `***` or `___` is drawn as a rule unless the cursor is on it.
  - A code block is drawn as a card: its opening fence becomes a bar with the language and a Copy button (the code is copied by the app, kept out of clipboard history like every copy, and not cleared later, since it is note text), and its closing fence a slim edge. A fence shows as text while the cursor is on its line. Backspace at the start of a block's first line takes both fences away, leaving the code as text. Nothing inside a code block is formatted.
  - A table, rows starting with `|` with a delimiter row (`| --- | ---: |`) under the header, is drawn as a table while the cursor is not in it: a header row, `:` in the delimiter row aligning a column, cells showing `code`, bold, italic and struck text, `\|` a pipe in a cell, sideways scrolling when wider than the note. Moving the cursor into it, or clicking a row (which puts the cursor at the end of that row's line), shows it as text in the mono font, to edit. A table in a code block stays code.
  - Nothing else is formatted (no Markdown links; web links are underlined, see Links; images on their own line are drawn, see Images). Off shows the plain text; the helpers still work.

## Running in the background

- **Start with Windows:** a per-user entry named `tuck` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, written once a vault exists and kept pointing at the installed executable at each start. The uninstaller removes it; upgrades keep it. The Microsoft Store (MSIX) build uses the startup task declared in its package manifest instead, turned on and off by the same rule; Windows removes it with the package. A task the user turned off in Windows settings cannot be turned back on by tuck, which then shows a message in Settings. Starting at sign-in never asks for Windows Hello: tuck stays hidden until a hotkey is pressed, and the first unlock after the app starts always needs the master password (see "Unlock policy" under "Security model").
- **Starting:** when the user starts tuck (the first run after installing, the Start menu, a restart from Settings), the popup opens, so starting visibly does something: the create-vault form on the first run, the unlock form, or Search. When Windows starts it at sign-in it stays in the tray: the `Run` value passes `--sign-in`, and the Store build's startup task is recognised by how the package was activated.
- **First run:** the create-vault form says that a forgotten master password cannot be recovered. While the vault is empty, the popup's Search view (with an empty query) and the management window show a short **Get started** guide in place of the list: select or copy a value, press the save hotkey and type a name, find it later with the search hotkey; plus Notes for anything without a name, Ctrl+Tab to try Save at once in the popup, and Quick add in the management window. The hotkeys shown are the user's own. It goes away with the first saved item; there is nothing to dismiss and no setting.
- **One running copy:** starting tuck again (Start menu, a second sign-in entry) opens the running copy's search popup instead of a second tray icon and a second set of hotkeys.
- **Browser behavior:** the windows are web pages, so the browser's own shortcuts (F5 reload, Ctrl+P print, Ctrl+F find bar, Alt+Left back, F7 caret browsing, developer tools in release builds) and the page context menu are turned off; text fields keep their cut, copy and paste menu.
- **Error log:** `logs\tuck.log` in the app's local data folder, at most 1 MB plus one older file. It records startup, locks, panics and internal or system errors, never values or key names.
- **Startup problems:** if config.json cannot be read (a typo after editing it by hand), tuck starts with the default settings and leaves the file as it is; if locking when Windows locks cannot be set up, tuck still runs. Either way the popup opens at startup with the problem shown at the top, and Settings shows it too. Both are also logged.
- **Install location:** per user, in `%LOCALAPPDATA%\tuck`, so installing and upgrading need no administrator rights. The Microsoft Store build is an MSIX package signed by Microsoft (installed per user by Windows); see [ADR 0004](decisions/0004-msix-store-package.md). Windows redirects its app data (config.json, the log) to `%LOCALAPPDATA%\Packages\<package family>\LocalCache` and removes it on uninstall; "Open log folder" opens that real location.
- **Vault location:** new installs create the vault at `Documents\tuck\vault.kdbx`: a user file that is easy to find, back up and open in KeePassXC, and outside the app data folder, which the uninstaller deletes when "delete application data" is ticked. Settings (config.json) and the log stay in app data. If Documents is backed up by OneDrive, the encrypted vault is synced with it; tuck refuses to save over a file that changed on disk, and the vault can be moved in Settings.

## Security model

The whole vault is one encrypted file, unlocked by a master password; no custom cryptography.

- **File format:** KeePass KDBX 4, read and written with the `keepass` Rust crate. The vault also opens in KeePassXC and other KeePass apps, so data is never locked in. Older KDBX 3 files are refused at unlock with a message to convert them in KeePassXC, since tuck could read but not save them.
- **Cryptography:** KDBX 4's Argon2id key derivation and ChaCha20 encryption. No custom cryptography.
- **Mapping:** items live in a group named `tuck` at the top of the file. Each item is a KDBX entry: title = key, password = value (always a protected field), comment = Notes, type, secret flag and aliases in custom fields (`tuck.type`, `tuck.secret`, `tuck.aliases`), expiry in the native KDBX expiry field, last use and use count in the native access time and usage count. An entry without `tuck.secret` (for example one added in KeePassXC) counts as secret; one without `tuck.type` is detected again. Entries outside the `tuck` group, titles that are not valid keys, and titles that repeat an earlier key in another case (possible after editing in KeePassXC) are ignored, left untouched and kept on save. Editing or renaming an item files its previous version in the entry's KDBX history, as KeePass apps do, up to the file's maximum history items (10 by default), so an overwritten value can be recovered in KeePassXC. Deleting an item removes it with its history.
- **Writes:** atomic: write a temp file next to the vault, then rename it over the vault. Before each write that changes items or settings, the previous file is copied to a rolling backup (`vault.backup-1.kdbx` newest … `vault.backup-5.kdbx` oldest); writes that only record use do not rotate them. A failed write leaves no temp file behind. If the file changed on disk since it was opened (for example edited in KeePassXC), the save is refused instead of overwriting those changes. A change whose save fails is undone in memory too, so what tuck shows always matches the file.
- **Memory:** keys and decrypted values wiped with `zeroize`. The UI receives keys, metadata and a one-line preview of non-secret values (at most 120 characters). Copying and auto-paste happen in Rust, so a secret value crosses to the web frontend only through the reveal command: when the user reveals it (Ctrl+R), which shows it for 10 seconds, or chooses Edit value in the management window, which keeps it until the edit is saved or discarded, the vault locks or the window closes.
- **Unlock policy:** a preset the user picks in settings (see docs/decisions/0002-unlock-policy.md). The default, **Balanced**, asks for the master password rarely:

  | Preset | Master password | Quick unlock (Windows Hello) | Locks |
  | --- | --- | --- | --- |
  | Convenient | Once per Windows sign-in, at least every 30 days | Not needed | Never while signed in |
  | **Balanced** (default) | Once per Windows sign-in, at least every 14 days | After Windows lock or sleep | On Windows lock and sleep; no idle timeout |
  | Strict | Every unlock | None | On Windows lock, sleep, and after 10 idle minutes |

  Quick unlock keeps a key that can open the vault, protected by the OS (Windows Hello / DPAPI), and is wiped when Windows signs out or the master-password interval runs out. Without Windows Hello, Balanced falls back to the master password. Implemented in the app, not in `tuck-core`.

  Implementation notes: the preset is `unlock_preset` in config.json (`convenient`, `balanced` or `strict`). Sleep is detected when the app's 5-second check runs at least 30 seconds late (timers stop during sleep, the wall clock does not); setting the clock forward also locks, which errs on the safe side. Strict's idle time counts minutes without using tuck, not without any keyboard or mouse input, which would need the Win32 `GetLastInputInfo` call. Locking on Windows lock uses a hidden message-only window registered with `WTSRegisterSessionNotification`, which receives `WM_WTSSESSION_CHANGE`. Windows Hello quick unlock: after a master-password unlock, the password is kept in memory encrypted with `CryptProtectMemory` (same process only). After a lock, the unlock screen opens the Hello prompt (`IUserConsentVerifierInterop`, so it belongs to the popup window) as soon as the popup is opened, never while it is hidden or right after locking from the popup; Ctrl+H asks again and the master password always works. The kept password is wiped when the password age runs out, when it no longer opens the vault, and when the app exits, so the first unlock after starting the app always needs the master password. Strict has no quick unlock.
- **Search history:** the picks search learns from (which item was used for which query) are stored as JSON in the vault's KDBX custom data (`tuck.picks`), next to the abbreviation table, so they are encrypted with everything else. Queries reveal what the vault holds, so they never go to config.json or the log. Other KeePass apps keep custom data they do not know. Unreadable picks are ignored, never an error.
- **No network access** in v1.
- **Notes:** plain files outside the vault, not encrypted, not in the vault's backups (see "Notes"). Secrets pasted into a note are offered a move to the vault. Images pasted into notes are plain files too, and are not checked for secrets; notes show only images in their own attachments folder and never load one from the web.

**Protects against:** someone reading the vault file, stolen disks or backups, shoulder-surfing via masked values, leaks through Win+V history and cloud clipboard.

**Does not protect against:** malware running as the user while the vault is unlocked, keyloggers capturing the master password, values the user copied elsewhere before saving, anything written in notes (readable by anyone who can read the user's files, and synced if the notes folder is in a synced folder).

The code will not be independently audited at launch; `SECURITY.md` says so plainly.

### One vault on more than one PC (planned, not in the app yet)

See [ADR 0013](decisions/0013-vault-on-more-than-one-pc.md). `tuck-core` can merge two versions of a vault, but the app does not use it yet. Until it does, the rest of this spec describes what tuck does: it refuses to save over a file that changed on disk.

- **Who syncs:** the user keeps the vault in a folder they sync with an app of their choice. tuck has no servers, accounts or network code, and does not know whether a folder is synced.
- **Merge instead of refusing:** when the vault file changed on disk, tuck merges it with this PC's version, then makes the user's change and saves. It checks on unlock, when the popup opens, every 5 seconds while unlocked, and before every change, including automatic deletion of expired items. It never overwrites a vault file it could not read.
- **Which version wins:** the later change to an item; the other version goes into the item's history. A deletion counts as a change. Only versions of the same vault (same root group UUID) are merged. A key added on both PCs stays with the older item, and the other becomes `key_2`, unless both are equal.
- **Local copy:** each PC keeps an encrypted copy of the vault as it last had it in local app data, so changes survive a sync app that keeps only one of two versions. The rolling backups move there too.
- **Use counts, last use and picks** are saved to the local copy and reach the vault file with the next real change, so using an item does not cause conflicts.
- **Picks** are joined by query and item, keeping the one used last. **Forget search history** and a setting turned off reach the other PCs. **Undo** of a delete brings back only the deleted items, also on the other PCs.
- **Conflict copies** a sync app leaves next to the vault are offered for merging, never merged or removed without asking.
- **Master password changed on another PC:** tuck stops saving and asks for the new password.
- **Second PC:** the first-run form also offers **Use an existing vault…**.
- **Not covered:** notes, which are not encrypted. The provider sees the encrypted file, its size and when it changes, and may keep old versions that open with an earlier master password.

## Scope: v1 vs later

v1 is the smallest version that replaces the user's current files and notes for these values. Everything else waits. Versions after the latest release are tentative: they say what comes next and in which order, not a date. Issue numbers refer to the GitHub issues.

| Feature | Version | Notes |
| --- | --- | --- |
| Quick save (select or copy, hotkey, key, Enter) | v1 | Selection through UI Automation since 0.5.0 |
| JSON and `.env` values split into child items (#10) | Far future | Not planned soon; may be dropped if it adds more complexity than it saves |
| Dotted keys and per-segment fuzzy search | v1 |  |
| Abbreviation table with secret-by-default names | v1 | Built-in defaults |
| Editing the abbreviation table (#9) | 0.6.0 | Settings, Search, Abbreviations ([ADR 0011](decisions/0011-editable-abbreviation-table.md)) |
| Setting for the clipboard clear time (#21) | 0.6.0 | Settings, Security: 10 s to 5 min, 30 s by default |
| Choose or move the vault file and choose the notes folder with a file or folder picker (#8) | 0.7.0 | Settings, **Choose…** and **Move…**; see "Vault file" under the management window. Moving the vault also moves its backups. The Windows dialogs through the `windows` crate; import and export will reuse them |
| Deterministic type detection and `type:` filter | v1 | Including IP with port |
| `*`, `!` and `@` modifiers; JWT auto-expiry; expired items dimmed | v1 |  |
| Masked secrets in the dropdown | v1 |  |
| Encrypted KDBX vault, master password, auto-lock | v1 |  |
| Clipboard history exclusion, auto-clear, auto-paste | v1 |  |
| Remove quick-saved values from Win+V history (#11) | 0.8.0 | Needs an STA thread; see "Clipboard history on save" |
| Delete expired items automatically (#24) | 0.8.0 | One setting for the vault, off by default: 1 to 90 days after expiry, with Undo |
| Edit and delete (Ctrl+O from the popup opens the management window on the item); management window (tree, edit, settings, hotkeys) | v1 |  |
| Start with Windows, single running copy, error log | v1 | See "Running in the background" |
| In-app updates (#12) | Parked | Needs network access, which nothing else planned does. Until then, new versions come from the Microsoft Store, GitHub Releases or a package manager |
| Templates with Tab-through blanks (#14) | Far future | Explicit template type at save time; placeholders written as `{{name}}` |
| Inline `;` template filling | Far future | Positional and named (`;database=x`) |
| Templates that reference vault fields | Far future | e.g. `ssh {{acme.prod.user}}@{{acme.prod.host}}` |
| `#` aliases when saving and the `#` alias filter | 0.4.0 | No separate tags ([ADR 0006](decisions/0006-aliases-not-tags.md)) |
| Drag-and-drop reorganizing and bulk edits (#16) | Later | Built on dotted keys |
| Import and export (#17) | Later | Export a branch as `.env` lines, JSON or CSV; import the same and KeePass-style CSV ([ADR 0012](decisions/0012-import-and-export.md)) |
| One vault on more than one PC, through a folder the user syncs | Later | Merges changes instead of refusing to save; no servers, accounts or network code ([ADR 0013](decisions/0013-vault-on-more-than-one-pc.md)) |
| Optional local AI key suggestions (#18) | Parked | Opt-in, never cloud; a large dependency |
| macOS (#20) | Later | A whole platform layer (hotkeys, clipboard, auto-paste, unlock); after Windows 1.0 |
| Signed installer (#13) | Store now | The Microsoft Store signs its builds; the GitHub installer gets signed through SignPath once the project is eligible. No paid certificate |
| Popup views: Search and Save, Ctrl+Tab, short legends with a Ctrl+/ shortcut list, save and add another | 0.3.0 | See "Popup views" |
| Notes: plain `.md` files, autosave, list, secrets nudge, Ctrl+Alt+N | 0.3.0 | See "Notes"; ADR 0005 |
| Note windows: a note in its own window, in Alt+Tab and the taskbar, reopened at start where it was | 0.3.0 | Called pinning until 0.9.0; see "Notes", Note windows |
| Pinning a note window on top of other apps; Ctrl+D opens the window, Ctrl+W closes it | 0.9.0 | See "Notes", Pinning |
| Markdown formatting in notes (marks hidden), list, checkbox and code block helpers | 0.4.0 | Line by line, no Markdown parser |
| Vault keys in notes shown as chips | 0.4.0 | A key written in a note stands out and can be copied from there |
| Images pasted into notes | Next release | Files in `notes\attachments`, drawn on their own line; web images are never loaded. See "Notes", Images; ADR 0014 |

**Dropped** (reopen if a real need shows up):

- **A `tuck find` command-line tool (#19):** no use case the popup does not cover, and it would need a way to unlock from a terminal.
- **Install for all users (#25):** per-user install is enough until someone needs a machine-wide one.
- **An `env:` filter (`env:prod`):** environments are key segments, so `prod` on its own already finds them.

## Decisions and open questions

| Question | Decision |
| --- | --- |
| Name | Tuck; the command is `tuck`. Settings stay in the platform's app data folder and the vault in Documents\tuck, never `~/.tuck` (a dotfiles tool uses that path) |
| Vault file format | KeePass KDBX 4 via the `keepass` crate; no custom format |
| JSON child items | v2: stay linked to the parent |
| Template placeholders | `{{name}}`, matching Postman; templates are not in v1 |
| Environments | Key segments, e.g. `stripe.test.secret_key` |
| Platforms | Windows for v1, then macOS; no cloud, sync or mobile |
| Unlock policy | Presets Convenient / Balanced / Strict; Balanced is the default (ADR 0002) |
| Notes | Plain `.md` files outside the vault, with a nudge to move pasted secrets into it (ADR 0005) |
| Switching popup views | Ctrl+Tab / Ctrl+Shift+Tab; each hotkey opens its view |
| Where settings live | Split by need: anything that is about the data (abbreviation table, clipboard settings, usage stats) is inside the vault, in KDBX custom data, so it is encrypted and travels with the file. Anything needed before unlock (vault path, hotkeys, unlock preset, UI preferences) is in an app config file. The app writes settings missing from that file (for example ones added in a newer version) into it with their defaults, so every setting is visible and editable. |

Still open:

- [x] Default hotkeys (decided for v1). All configurable; defaults must be tested against Windows, PowerToys, Raycast, VS Code and JetBrains IDEs (which use many Ctrl+Alt+letter shortcuts). Defaults use three keys, which beginners find easier than four: Ctrl+Alt+K to find and Ctrl+Alt+J to save. Ctrl+Alt+letter is AltGr on many European layouts, so letters AltGr turns into characters (S, L, E, Q, Z and others) are avoided; Ctrl+Alt+Space was already taken on the first test machine. Notes use Ctrl+Alt+N anyway, because N is easy to remember: AltGr+N types ń on Polish keyboards, so Polish users pick another notes hotkey in Settings. When the hotkey is taken the app keeps running, opens from the tray and says so.
- [ ] One vault on more than one PC, open questions of [ADR 0013](decisions/0013-vault-on-more-than-one-pc.md): ask before merging conflict copies, rename or ask when a key was added twice, and where backups live.
- [x] Final project name: Tuck (decided 2026-12-06).
- [ ] (0.8.0) Spike: remove saved values from Win+V history with `GetHistoryItemsAsync` and `DeleteItemFromHistory` from an STA thread; check whether the popup must be in the foreground. First finding: the calls fail on an MTA thread (`0x8000001D`). Built on a thread set up with `RoInitialize` (see "Clipboard history on save"); still to check on Windows: that it works from the popup, from the manual test (`cargo test -p tuck-app history -- --ignored`, run from a terminal, so not in the foreground), in the Store build, and with history off.
