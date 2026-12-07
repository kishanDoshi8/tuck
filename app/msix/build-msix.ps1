# Packs the release build of tuck into an MSIX package for the Microsoft
# Store. The package is not signed: the Store signs it with Microsoft's
# certificate after the upload. To try it before submitting, register the
# unpacked layout in Developer Mode (see docs/RELEASING-STORE.md).
#
# Run after `npx tauri build` (from any folder):
#   pwsh app/msix/build-msix.ps1 -Version 1.2.3 -OutDir target/msix
#
# The identity values come from Partner Center (Product management, Product
# identity) once the app name is reserved. Without them the package uses
# placeholders, which work for a local test but not for a Store upload.

param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $OutDir,
    [string] $IdentityName = $(if ($env:MSIX_IDENTITY_NAME) { $env:MSIX_IDENTITY_NAME } else { "tuck.local-test" }),
    [string] $Publisher = $(if ($env:MSIX_PUBLISHER) { $env:MSIX_PUBLISHER } else { "CN=tuck-local-test" }),
    [string] $PublisherDisplayName = $(if ($env:MSIX_PUBLISHER_DISPLAY_NAME) { $env:MSIX_PUBLISHER_DISPLAY_NAME } else { "tuck contributors" }),
    [string] $DisplayName = $(if ($env:MSIX_DISPLAY_NAME) { $env:MSIX_DISPLAY_NAME } else { "tuck" })
)

$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "../..")

# MSIX versions are four numbers, and the Store requires the last one to be
# 0. A pre-release suffix (1.1.0-rc.1) is dropped, so only final releases
# should be uploaded: the Store needs each upload to have a higher version.
if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)(-.*)?$') {
    throw "version '$Version' is not MAJOR.MINOR.PATCH"
}
$msixVersion = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"

# Tauri names the release executable after productName; plain cargo builds
# use the crate name. Either is the same program.
$exe = @("tuck.exe", "tuck-app.exe") |
    ForEach-Object { Join-Path $root "target/release/$_" } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if (-not $exe) { throw "no release build in target/release; run 'npx tauri build' first" }

# makeappx ships with the Windows SDK, which GitHub's Windows runners have.
$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
    Select-Object -First 1
if (-not $makeappx) { throw "makeappx.exe not found; install the Windows 10/11 SDK" }

# Every value goes into an XML attribute or element, so escape it.
function ConvertTo-XmlText([string] $text) { [System.Security.SecurityElement]::Escape($text) }

$layout = Join-Path $OutDir "layout"
if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $layout "Assets") | Out-Null

Copy-Item $exe (Join-Path $layout "tuck.exe")
$icons = Join-Path $root "app/src-tauri/icons"
foreach ($name in "Square44x44Logo.png", "Square150x150Logo.png", "StoreLogo.png") {
    Copy-Item (Join-Path $icons $name) (Join-Path $layout "Assets/$name")
}
# The dependencies' license texts (scripts/third_party_notices.py). The release
# workflow always writes them; a local test build may go without.
$notices = Join-Path $root "THIRD-PARTY-NOTICES.txt"
if (Test-Path $notices) {
    Copy-Item $notices (Join-Path $layout "THIRD-PARTY-NOTICES.txt")
} else {
    Write-Warning "no THIRD-PARTY-NOTICES.txt; run scripts/third_party_notices.py first"
}

$manifest = Get-Content -Raw (Join-Path $PSScriptRoot "AppxManifest.xml")
# The longer name first: __PUBLISHER__ is part of __PUBLISHER_DISPLAY_NAME__.
$values = [ordered]@{
    "__IDENTITY_NAME__"          = ConvertTo-XmlText $IdentityName
    "__PUBLISHER_DISPLAY_NAME__" = ConvertTo-XmlText $PublisherDisplayName
    "__PUBLISHER__"              = ConvertTo-XmlText $Publisher
    "__DISPLAY_NAME__"           = ConvertTo-XmlText $DisplayName
    "__VERSION__"                = $msixVersion
}
foreach ($placeholder in $values.Keys) {
    $manifest = $manifest.Replace($placeholder, $values[$placeholder])
}
if ($manifest -match "__[A-Z_]+__") { throw "unfilled placeholder $($Matches[0]) in the manifest" }
# Parse it, so a broken manifest fails here rather than in Partner Center.
[xml]$manifest | Out-Null
Set-Content -Encoding utf8 (Join-Path $layout "AppxManifest.xml") $manifest

$package = Join-Path $OutDir "tuck_${Version}_x64.msix"
& $makeappx.FullName pack /d $layout /p $package /o
if ($LASTEXITCODE -ne 0) { throw "makeappx failed with exit code $LASTEXITCODE" }
Write-Output "built $package (version $msixVersion, identity $IdentityName)"
