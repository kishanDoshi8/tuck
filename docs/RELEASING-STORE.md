# Releasing to the Microsoft Store

The release workflow builds an MSIX package next to the NSIS installer. The Store
signs it with Microsoft's certificate, which is what lets tuck install on machines
that block unsigned programs. Why: [ADR 0004](decisions/0004-msix-store-package.md).

## One-time setup

1. **Developer account.** Register as an individual developer at
   <https://storedeveloper.microsoft.com> with a personal Microsoft account. It is
   free; identity verification usually takes a few days.
2. **Reserve the name.** In Partner Center, Apps and games, New product, MSIX or
   PWA app, reserve a name (`tuck` if it is free, otherwise something like
   `tuck vault`).
3. **Copy the identity.** Open the product, Product management, Product identity.
   Set these repository variables on GitHub (Settings, Secrets and variables,
   Actions, Variables). They are public, not secrets:

   | Variable | Partner Center field | Example (fake) |
   |---|---|---|
   | `MSIX_IDENTITY_NAME` | Package/Identity/Name | `12345FakeDev.tuck` |
   | `MSIX_PUBLISHER` | Package/Identity/Publisher | `CN=00000000-0000-0000-0000-000000000000` |
   | `MSIX_PUBLISHER_DISPLAY_NAME` | Package/Properties/PublisherDisplayName | `Fake Developer` |
   | `MSIX_DISPLAY_NAME` | the reserved name | `tuck` |

   Without them the workflow still builds a package, with test placeholders that
   Partner Center rejects, and the run shows a warning. Setting only some of them
   fails the run.

## Each release

1. Release as usual (CONTRIBUTING.md, "Releasing"). Only final versions go to the
   Store, not `-rc` tags.
2. Open the release workflow run on GitHub, Actions, and download the
   `store-package` artifact (`tuck_<version>_x64.msix`).
3. In Partner Center, start a new submission, upload the `.msix` under Packages,
   and fill in or keep the listing: the text is in
   [STORE-LISTING.md](STORE-LISTING.md). Answers for the first submission:
   - **Restricted capability `runFullTrust`:** "tuck is a desktop app built with
     Tauri (Win32 + WebView2). It needs global hotkeys, synthetic key presses to
     paste into the previously focused window, session lock notifications and
     Windows Hello."
   - **Screenshots:** `docs/screenshots/*.png` (2732×1536, fake data), in order;
     [docs/screenshots/SHOTS.md](screenshots/SHOTS.md) lists them and how to retake them.
   - **Category:** Developer tools. **Privacy policy:** tuck collects nothing and has
     no network code; link to <https://tuck.kishandoshi.me/privacy.html> (the same
     text as PRIVACY.md). **Website:** <https://tuck.kishandoshi.me>.
4. Submit. Certification usually takes one to three days; Microsoft signs the
   package and publishes it.

## Testing a package before the first submission

The Store build behaves differently from the NSIS install in three places. Check
them on a Windows machine (or VM) without the NSIS version installed. Run the
workflow by hand (Actions, Release, Run workflow) on your branch to get a package.

Install the unsigned package with a throwaway certificate, in an administrator
PowerShell (the Windows SDK provides `signtool`). The placeholder publisher is
`CN=tuck-local-test`; if the repository variables are set, use `MSIX_PUBLISHER`:

```powershell
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=tuck-local-test" -CertStoreLocation Cert:\CurrentUser\My
Export-Certificate -Cert $cert -FilePath tuck-test.cer
Import-Certificate -FilePath tuck-test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
signtool sign /fd SHA256 /sha1 $cert.Thumbprint .\tuck_*_x64.msix
Add-AppxPackage .\tuck_*_x64.msix
```

Then check:

- [ ] tuck starts from the Start menu; the hotkeys, auto-paste and Windows Hello work.
- [ ] After creating a vault, tuck is listed in Settings, Apps, Startup and starts at
      the next sign-in. Turning "Start with Windows" off in tuck removes it.
- [ ] Turning tuck off in Settings, Apps, Startup, then on in tuck, shows the
      "turned off in Windows startup apps" message in tuck's Settings.
- [ ] Manage, Settings, Open log folder opens the folder with `tuck.log`.
- [ ] Uninstalling removes the app and its startup entry; the vault in Documents stays.

Remove the test certificate afterwards (`certlm.msc`, Trusted People) and delete
it from `Cert:\CurrentUser\My`.
