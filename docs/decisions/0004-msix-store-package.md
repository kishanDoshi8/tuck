# 0004. Ship a Microsoft Store (MSIX) package for a trusted signature

- Status: accepted
- Date: 2026-12-07

## Context

The NSIS installer is not code-signed. Besides the SmartScreen warning, this blocks
installs on managed work laptops: Microsoft Defender's attack surface reduction rule
"Block executable files from running unless they meet a prevalence, age, or trusted
list criteria" refuses a new, unsigned, rarely downloaded file wherever it is copied.
Administrators can allow it only by file hash (a new rule for every release) or by
path. Developer tools are often installed on exactly these machines.

Signing options, as of December 2026:

- **Commercial OV/EV certificate:** roughly $100–400 a year, identity checks, a
  hardware token or cloud HSM. OV certificates also start with no SmartScreen
  reputation.
- **Azure Artifact Signing (formerly Trusted Signing):** about $9.99 a month;
  individual developers must be in the US or Canada.
- **SignPath Foundation:** free for open-source projects, but asks for an
  established project with real users, and the publisher shown is SignPath
  Foundation.
- **Microsoft Store:** developer registration is free for individuals, and Microsoft
  signs MSIX packages submitted to the Store, also for free. Store apps install
  without SmartScreen warnings, and Intune can deploy them ("Microsoft Store app
  (new)"), which gives administrators one clean way to allow tuck.

## Decision

Build an MSIX package of the same `tuck.exe` in the release workflow
(`app/msix/build-msix.ps1`, using `makeappx` from the Windows SDK, so no new
dependency) and publish it through the Microsoft Store. The NSIS installer stays,
unsigned, for people who cannot or do not want to use the Store.

The package is a full-trust desktop app (`runFullTrust`): tuck needs global hotkeys,
synthetic key presses for auto-paste, session lock notifications and Windows Hello,
none of which work in a sandboxed app. What changes inside a package:

- **Start with Windows** uses a startup task declared in the manifest
  (`Windows.ApplicationModel.StartupTask`) instead of the `Run` registry key: a
  packaged app's registry writes are redirected into the package, and its executable
  cannot be started by path. A task the user turned off in Windows settings cannot be
  turned back on by the app; tuck reports it.
- **App data** (config.json, the log, WebView2 data) is redirected by Windows to
  `%LOCALAPPDATA%\Packages\<package family>\LocalCache` and removed when the package
  is uninstalled. tuck keeps using the normal paths; only "Open log folder" translates
  the path, because File Explorer sees the real disk. The vault in Documents is not
  redirected and survives an uninstall, as with NSIS.

The workflow keeps the unsigned `.msix` as a workflow artifact, not a release file,
since Windows refuses to install an unsigned package; it is uploaded in Partner
Center by hand (docs/RELEASING-STORE.md).

## Alternatives considered

- **Pay for Azure Artifact Signing or an OV certificate:** shows our own name and
  keeps one installer, but costs money every month or year, and Artifact Signing
  is not open to individuals outside the US and Canada. Still the next step if the
  NSIS installer needs to be trusted too; the build is ready for a signing step.
- **SignPath Foundation:** free, but not available to a project without users yet.
- **Store submission of the NSIS installer (EXE/MSI listing):** the Store accepts
  installers, but they must already be signed with a trusted certificate, which is
  the problem we are solving.
- **Turn off write virtualization** (`unvirtualizedResources`): would keep config
  and the log at their NSIS locations, but is a restricted capability the Store
  reviews more strictly, for little gain.

## Consequences

- Each release needs a manual Partner Center submission and certification (usually
  one to three days). This could later be automated with the Store submission API.
- Only final versions go to the Store: MSIX versions are `MAJOR.MINOR.PATCH.0`,
  so a pre-release and its final release would share a version.
- The NSIS and Store installs are separate apps with separate settings; installing
  both would start two copies at sign-in. The README says to pick one.
- WebView2 is not bundled or bootstrapped by the package. Windows 11 always has it
  and Windows 10 normally does; the NSIS installer remains for machines without it.
- The packaged startup task, log folder and Windows Hello must be tested by hand on
  Windows before the first submission (docs/RELEASING-STORE.md lists the checks).
