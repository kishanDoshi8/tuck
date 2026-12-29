# Screenshot shot list

The screenshots used in the README and the Microsoft Store listing. Retake them
when the windows change. Every value on screen is fake.

The current set (December 2026) was rendered from the real frontend in Chromium,
with the Tauri bridge stubbed by the fake data below (search results computed by
`tuck-core`), Inter standing in for Segoe UI. Screenshots taken on Windows by hand
work just as well; the steps below are for that.

## Format

The same frame as the current shots:

- **Canvas:** 2732×1536 PNG, which is 1366×768 at 200%. The Store needs at least
  1366×768 and takes up to 10 desktop screenshots.
- **Background:** the dark gradient with the warm glow at the top left.
- **Text:** a headline (about 64 px, bold) and a one-line subtitle, centered at
  the top. Show keys and queries in the subtitle in the mono font and the accent
  color, as in `01-search.png`.
- **Window:** centered below the text with its own shadow, and no desktop, taskbar
  or cursor.
- **Theme:** dark.

To capture a window:

1. Set Windows display scaling to 200%. A 4K screen at 200% is ideal.
2. Press Win+Shift+S, choose Window mode, and click the window.
3. Place the capture on the canvas.

At 200% the popup comes out about 1300 px wide, the same size as now.

## Before you start

- **Use a demo Windows user.** Settings shows the vault and notes paths, and
  those paths contain your user name. A demo user (or a VM) keeps your name out
  of every shot.
- **Use a fresh vault:** fake master password `fake-password-123`. Save the items
  below with Ctrl+Alt+J. The key and value columns are what you type; the
  modifiers go in the save box.
- **Turn off key tips** (Settings) so no first-run hint shows. Wait for "clipboard
  cleared" messages to fade.

| Key (as typed in the save box) | Value |
|---|---|
| `postgres.local.password` | `fake-password-123` |
| `postgres.local.host` | `192.0.2.10:5432` |
| `postgres.prod.password` | `fake-password-456` |
| `postgres.prod.url` | `postgres://app:fake-password-456@203.0.113.20:5432/shop` |
| `postgres.prod.connect` | `psql -h 203.0.113.20 -U app shop` |
| `acme.staging.client_id` | `00000000-0000-4000-8000-000000000042` (then in Manage: alias `sso`, comment `OAuth client for the staging portal.`) |
| `acme.staging.api_url` | `https://staging.example.com/api` |
| `acme.staging.admin_email` | `admin@example.com` |
| `*acme.staging.access_token @1m` | `fake-access-token-for-screenshots` (expired by the time you shoot) |
| `stripe.test.secret_key` | `fake-stripe-test-key-123` |
| `stripe.test.publishable_key` | `fake-stripe-publishable-key-123` |
| `github.work.token` | `fake-github-token-123` |
| `aws.dev.access_key_id` | `FAKEACCESSKEYID123` |
| `aws.dev.region` | `eu-west-1` |
| `ssh.bastion.connect` | `ssh deploy@203.0.113.7` |
| `vpn.office.host` | `198.51.100.4` |
| `ssh.bastion.host` | `203.0.113.7` |
| `k8s.prod.api_server` | `203.0.113.30:6443` |
| `redis.local.host` | `127.0.0.1:6379` |
| `dns.office.ipv6` | `2001:db8::53` |
| `docker.registry.url` | `https://registry.example.com` |
| `smtp.test.host` | `smtp.example.com:587` |
| `wifi.office.password` | `fake-wifi-password` |

Keep `k8s.prod.restart_api` back: shot 2 saves it.

Notes (Ctrl+Alt+N, Ctrl+N for each new one), with formatting on. The first line
is the title. Keep the Markdown light: a heading, a few marks, one key chip.

- **Deploy staging**

  ```
  # Deploy staging
  Ship **v2.4** to staging before the demo.

  - [x] ssh deploy@203.0.113.7
  - [x] `git pull && ./deploy.sh staging`
  - [ ] check https://staging.example.com/health
  - [ ] new token [[acme.staging.access_token]]

  > Ask in the ops channel before restarting the api.
  ```
- **Hosts**

  ```
  # Hosts
  - **bastion** `203.0.113.7`
  - **db** `203.0.113.20`
  - **vpn** `198.51.100.4`

  Login: [[ssh.bastion.connect]]
  ```
- **Ideas**: `# Ideas`, then `- rotate the staging token monthly`,
  `- move smtp to the new relay`

## Shots

In this order, ten in all (the Store maximum). The first two matter most: the Store shows them first.

| # | File | Headline | Subtitle | On screen |
|---|---|---|---|---|
| 1 | `01-search.png` | Stop messaging yourself passwords. | Press Ctrl+Alt+K anywhere and type a few letters: `pg` finds every `postgres.*` item. | Ctrl+Alt+K, type `pg`. The first row (`postgres.local.password`) is selected, so the legend shows Copy, Paste, Reveal and Shortcuts. The view strip shows Search. |
| 2 | `02-save.png` | One hotkey to save | Copy a value, press Ctrl+Alt+J and give it a name. tuck detects the type; `@30d` makes it expire. | Copy `kubectl rollout restart deployment/api -n prod`, press Ctrl+Alt+J, type `k8s.prod.restart_api @30d`. Don't press Enter. The type shows as command, with the expiry date. |
| 3 | `03-close-matches.png` | Typos still find it | `postgers pw` finds nothing exact, so tuck lists close matches, marked as a guess. | Ctrl+Alt+K, type `postgers pw`. The Close matches heading lists both postgres passwords, with the "↓ to pick a close match" legend. |
| 4 | `04-notes.png` | Notes for the rough stuff | Ctrl+Alt+N opens a scratchpad that saves as you type, as plain Markdown files. | The Deploy staging note, with the cursor at the end, the "Not encrypted" badge and the note icon (not the ring). The view strip shows Notes. |
| 5 | `05-secret-in-note.png` | Secrets don't stay in notes | Paste a password into a note and tuck offers to move it into the encrypted vault. | In Deploy staging, paste `DB_PASSWORD=fake-password-789` on the empty last line. The bar shows, with Ctrl+Enter Move to the vault in the legend. |
| 6 | `06-pinned-note.png` | Pin a note beside your work | Ctrl+D opens a note in its own window; Ctrl+P keeps it on top of your other apps. It reopens where you left it. | The Hosts note in its window, pinned (the pin button is filled in). Capture the window alone, at about 480×360, with its Windows 11 title bar ("Hosts – tuck", minimize, maximize, close). The rendered set draws that bar on. |
| 7 | `07-filter.png` | Filter by type | `ip:` shows only IP addresses; `*` only secrets, `@` what expires. | Ctrl+Alt+K, type `ip:`. It lists the six IP addresses. |
| 8 | `08-manage.png` | Organize everything in one window | Browse the tree, edit values, add comments, set expiry. One encrypted KeePass file on your PC. | Manage (Ctrl+O on a result), with `acme.staging` expanded and `client_id` selected. The expired `access_token` shows its badge. |
| 9 | `09-suggestions.png` | Names that fit the rest | Type `acme.prod.` and tuck suggests the fields `acme.staging` already has. | Copy `https://prod.example.com/api`, press Ctrl+Alt+J, type `acme.prod.`. The suggestions list the `acme.staging` fields and `acme.prod.url` ("fits this value"). |
| 10 | `10-shortcuts.png` | Keyboard first | Ctrl+Tab switches between Search, Save and Notes. Ctrl+/ lists every shortcut. | Ctrl+Alt+K, then Ctrl+/: the shortcut list for Search. |

The subtitles fit on one line at the current size; shorten one if it wraps.

## After the shots

- Replace the files in `docs/screenshots/`. The two-digit numbers keep them in
  order when listed.
- Update the README image links and alt texts. The Screenshots section lists them
  in order (all but `10-shortcuts.png`).
- Record the demo at the top of the README again if the popup changed:
  `npm run demo` in `app/` (see CONTRIBUTING.md).
- Upload them in Partner Center in the same order.
