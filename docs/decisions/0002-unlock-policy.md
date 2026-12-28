# 0002. Unlock policy presets, Balanced by default

- Status: accepted
- Date: 2026-12-05

## Context

tuck is used for values needed rarely but urgently. A master-password prompt at the
wrong moment defeats the goal of finding a value at once, and users who are asked too often
pick weak passwords or leave the vault unlocked some other way. On the other hand, a
vault that never locks gives no protection to an unattended, signed-in machine.

Password managers handle this differently: KeePassXC locks after idle time and offers
Windows Hello quick unlock; 1Password and Bitwarden ask for the full password after a
restart and at intervals, and allow biometrics in between.

## Decision

Offer three presets, chosen in settings and stored in the app config file (it is needed
before the vault is unlocked):

| Preset | Master password | Quick unlock (Windows Hello) | Locks |
| --- | --- | --- | --- |
| Convenient | Once per Windows sign-in, at least every 30 days | Not needed | Never while signed in |
| **Balanced** (default) | Once per Windows sign-in, at least every 14 days | After Windows lock or sleep | On Windows lock and sleep; no idle timeout |
| Strict | Every unlock | None | On Windows lock, sleep, and after 10 idle minutes |

Quick unlock stores a key that opens the vault, protected by the OS (Windows Hello key
or DPAPI, tied to the Windows account and, where available, the TPM). It is deleted when
the user signs out of Windows, when the master-password interval runs out, and when the
master password changes. Without Windows Hello, Balanced falls back to the master
password after lock or sleep.

The lock policy is app code (Tauri side). `tuck-core` only opens a vault from a key and
knows nothing about timers, sessions or biometrics.

## Alternatives considered

- **Idle timeout only (KeePassXC default style, e.g. 10 minutes):** simple, but prompts
  far too often for a tool that is used a few times a day.
- **Never lock:** maximum convenience, no protection against someone at an unlocked,
  signed-in machine. Available as Convenient for users who want it.
- **One fixed policy:** fewer settings, but users differ (a shared office PC vs a
  personal laptop with full-disk encryption).

## Implementation (2026-12-06)

- Quick unlock keeps the master password **in memory only**, encrypted with
  `CryptProtectMemory` (`CRYPTPROTECTMEMORY_SAME_PROCESS`), not on disk. Nothing has to
  be cleaned up at Windows sign-out, and there is no file to steal. The cost: quitting
  the app or rebooting means typing the master password again, which is close to "once
  per Windows sign-in" because the app runs in the tray all session.
- Windows Hello is used as a consent check (`UserConsentVerifier`), not to derive or
  release a key. Code running as the user could decrypt the kept password without
  passing Hello, which the threat model already excludes ("malware running as the user
  while the vault is unlocked"). A Hello-bound key (`KeyCredentialManager`) would close
  that gap and is a possible later step.
- Convenient also offers quick unlock: it never locks by itself, but the user can lock
  from the tray.
- Locking on Windows lock uses `WTSRegisterSessionNotification`; sleep is detected from
  a gap in a 5-second timer.

## Consequences

- The app needs Windows Hello / DPAPI integration, which means a Windows-specific
  dependency (the `windows` crate). That dependency must be approved before it is added.
- Within a Windows session, malware running as the user can ask for the quick-unlock key
  just as tuck does (Windows Hello still shows its prompt). This is already outside the
  threat model (docs/SPEC.md, "Security model"), but the presets make the window larger
  than Strict does.
- The periodic master-password prompt keeps the user from forgetting it, which matters
  because there is no recovery.
