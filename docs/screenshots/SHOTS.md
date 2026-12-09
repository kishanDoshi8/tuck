# Screenshot shot list

The screenshots used in the README and the Microsoft Store listing. Retake them
when the windows change. Every value on screen is fake.

## Format

The same frame as the current shots:

- **Canvas:** 2732×1536 PNG, which is 1366×768 at 200%. The Store needs at least
  1366×768 and takes up to 10 desktop screenshots.
- **Background:** the dark gradient with the warm glow at the top left.
- **Text:** a headline (about 64 px, bold) and a one-line subtitle, centered at
  the top. Show keys and queries in the subtitle in the mono font and the accent
  color, as in `1-search.png`.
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
| `docker.registry.url` | `https://registry.example.com` |
| `smtp.test.host` | `smtp.example.com:587` |
| `wifi.office.password` | `fake-wifi-password` |

Keep `k8s.prod.restart_api` back: shot 2 saves it.

Notes (Ctrl+Alt+N, Ctrl+N for each new one). The first line is the title:

- **Deploy staging**

  ```
  Deploy staging
  1. ssh deploy@203.0.113.7
  2. git pull && ./deploy.sh staging
  3. check https://staging.example.com/health
  ```
- **Hosts**: `Hosts`, then `bastion 203.0.113.7`, `db 203.0.113.20`,
  `vpn 198.51.100.4`
- **Ideas**: `Ideas`, then `- rotate the staging token monthly`,
  `- move smtp to the new relay`

## Shots

In this order. The first two matter most: the Store shows them first.

| # | File | Headline | Subtitle | On screen |
|---|---|---|---|---|
| 1 | `1-search.png` | Find it in a few keystrokes | Press Ctrl+Alt+K anywhere. Each part of the key is matched on its own, so `pg` finds every `postgres.*` item. | Ctrl+Alt+K, type `pg`. The first row (`postgres.local.password`) is selected, so the legend shows Copy, Paste, Reveal and Shortcuts. The view strip shows Search. |
| 2 | `2-save.png` | Save it in two seconds | Copy a value, press Ctrl+Alt+J, type a dotted key. `@30d` makes it expire. | Copy `kubectl rollout restart deployment/api -n prod`, press Ctrl+Alt+J, type `k8s.prod.restart_api @30d`. Don't press Enter. The type shows as command, with the expiry date. |
| 3 | `3-notes.png` | Notes for the rough stuff | Ctrl+Alt+N opens a scratchpad that saves as you type, as plain Markdown files. | The Deploy staging note, with the cursor at the end, the "Not encrypted" badge and the note icon (not the ring). The view strip shows Notes. |
| 4 | `4-secret-in-note.png` | Secrets don't stay in notes | Paste a password into a note and tuck offers to move it into the encrypted vault. | In Deploy staging, add a line and paste `DB_PASSWORD=fake-password-789`. Press Ctrl+Enter and type `acme.staging.db_password`; don't press Enter. Both the bar and the key field show. |
| 5 | `5-pinned-note.png` | Pin a note beside your work | Ctrl+P opens a note in its own window, in Alt+Tab and the taskbar, and it reopens where you left it. | The Hosts note pinned. Capture the window alone, at about 480×360, with its title bar. |
| 6 | `6-filter.png` | Filter by type | `ip:` shows only IP addresses; `*` only secrets, `@` what expires. | Ctrl+Alt+K, type `ip:`. It lists `postgres.local.host` and `vpn.office.host`. |
| 7 | `7-manage.png` | Organize everything in one window | Browse the tree, edit values, add aliases and comments, set expiry. Stored encrypted in a KeePass file on your PC. | Manage (Ctrl+O on a result), with `acme.staging` expanded and `client_id` selected. The expired `access_token` shows its badge. The labels now say Comment, not Note. |
| 8 | `8-shortcuts.png` | Keyboard first | Ctrl+Tab switches views, and Ctrl+/ lists every shortcut. | Ctrl+Alt+K, then Ctrl+/: the shortcut list for Search. |

Two optional shots, if you want 10:

| # | File | Headline | Subtitle | On screen |
|---|---|---|---|---|
| 9 | `9-notes-list.png` | Every note, one keystroke away | Ctrl+L lists your notes, newest first, and filters by title and text. | In Notes, press Ctrl+L and type `staging`: Deploy staging is matched, and Hosts shows its pinned mark. |
| 10 | `10-quick-add.png` | Several values in a row | Quick add keeps the parent, so `acme.staging.` is already typed. | Manage, Add, with the parent `acme.staging.` and the suggestion chips showing. |

The subtitles fit on one line at the current size; shorten one if it wraps.

## After the shots

- Replace the old files in `docs/screenshots/`. Delete `2-save.png`,
  `3-filter.png` and `4-manage.png` if their numbers moved.
- Update the README image links and alt texts. The top image stays
  `1-search.png`, and the Screenshots section lists the rest in order.
- Upload them in Partner Center in the same order.
