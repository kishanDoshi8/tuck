#!/usr/bin/env python3
"""Writes THIRD-PARTY-NOTICES.txt: the license texts of the code tuck ships.

Most licenses of tuck's dependencies (MIT, Apache-2.0, BSD) ask for their
notice to go with every copy of the program, so the installer carries this
file next to tuck.exe. It covers:

- the Rust crates linked into tuck.exe on Windows: tuck-app's normal
  dependencies, followed through Cargo's resolve for the Windows target
  (build scripts, proc macros and dev dependencies do not end up in the
  program, so they are left out);
- the npm packages bundled into the frontend: the production dependencies
  in app/package-lock.json.

Standard library only (no new dependency, see CLAUDE.md). Needs the crates
downloaded (`cargo fetch` or any build) and `npm ci` run in app/.

    python3 scripts/third_party_notices.py [OUTPUT]

Fails, naming the packages, if a package has no license text to copy, so a
new dependency cannot slip into a release without its notice.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
APP_CRATE = "tuck-app"

# Crates whose published package has no license file. Their notice is the
# standard text of their license (scripts/licenses/), with the copyright
# holder from the crate's metadata or repository. A crate offered under a
# choice of licenses ("MIT OR Apache-2.0") is used under the one named here.
# Checked by hand: when one of these starts shipping its file, the file wins.
FALLBACKS = {
    "alloc-stdlib": ("BSD-3-Clause", "Dropbox, Inc. (Daniel Reiter Horn)"),
    "blake2b_simd": ("MIT", "Jack O'Connor"),
    "block-modes": ("MIT", "RustCrypto Developers"),
    "clipboard-win": ("BSL-1.0", "Douman"),
    "selectors": ("MPL-2.0", "The Servo Project Developers"),
    "webview2-com": ("MIT", "the webview2-rs authors (https://github.com/wravery/webview2-rs)"),
    "webview2-com-sys": ("MIT", "the webview2-rs authors (https://github.com/wravery/webview2-rs)"),
}

# File names (lowercase, before any extension) that hold a license or notice.
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "unlicense", "copyright")


def license_files(folder: Path, declared: str | None) -> list[Path]:
    """The license and notice files in a package's folder."""
    found = []
    if declared:
        path = folder / declared
        if path.is_file():
            found.append(path)
    for path in sorted(folder.iterdir()):
        name = path.name.lower()
        # LICENSE, LICENSE-MIT, LICENSE.txt, license-apache, NOTICE.md, ...
        if path.is_file() and name.startswith(LICENSE_PREFIXES) and path not in found:
            found.append(path)
    return found


def rust_packages() -> list[dict]:
    """The crates linked into tuck.exe, without tuck's own crates."""
    output = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET],
        cwd=ROOT,
        check=True,
        capture_output=True,
        # Cargo writes UTF-8; Windows Python would otherwise decode it with
        # the ANSI code page and fail on an author's name.
        encoding="utf-8",
    ).stdout
    metadata = json.loads(output)
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    members = set(metadata["workspace_members"])
    start = next(id for id, package in packages.items() if package["name"] == APP_CRATE)

    seen = set()
    stack = [start]
    while stack:
        id = stack.pop()
        if id in seen:
            continue
        seen.add(id)
        for dep in nodes[id]["deps"]:
            # A kind of None is a normal dependency; "build" and "dev" are not
            # part of the program.
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                stack.append(dep["pkg"])

    result = []
    for id in seen:
        package = packages[id]
        if id in members:
            continue
        if all("proc-macro" in target["kind"] for target in package["targets"]):
            continue
        result.append(
            {
                "name": package["name"],
                "version": package["version"],
                "license": package.get("license") or "see the license text",
                "source": package.get("repository") or "crates.io",
                "folder": Path(package["manifest_path"]).parent,
                "declared": package.get("license_file"),
            }
        )
    return result


def npm_packages() -> list[dict]:
    """The npm packages bundled into the frontend."""
    app = ROOT / "app"
    lock = json.loads((app / "package-lock.json").read_text(encoding="utf-8"))
    result = []
    for path, entry in lock["packages"].items():
        # "" is the app itself; dev-only packages (the build tools) are not
        # bundled. (Vite's module preload polyfill is turned off in
        # app/vite.config.ts, so no Vite code is bundled either.)
        if not path or entry.get("dev"):
            continue
        folder = app / path
        result.append(
            {
                "name": path.split("node_modules/")[-1],
                "version": entry.get("version", "?"),
                "license": entry.get("license") or "see the license text",
                "source": "npm",
                "folder": folder,
                "declared": None,
            }
        )
    return result


def main() -> int:
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "THIRD-PARTY-NOTICES.txt"
    packages = sorted(
        rust_packages() + npm_packages(),
        key=lambda package: (package["name"].lower(), package["version"]),
    )

    missing = []
    # Many packages share the same text (the Apache-2.0 license, a project's
    # crates published together), so each text is written once, followed by
    # the packages it covers.
    texts: dict[str, list[str]] = {}
    for package in packages:
        if not package["folder"].is_dir():
            missing.append(f"{package['name']} {package['version']} (not downloaded)")
            continue
        label = f"{package['name']} {package['version']} ({package['license']}, {package['source']})"
        files = license_files(package["folder"], package["declared"])
        found = [path.read_text(encoding="utf-8", errors="replace") for path in files]
        if not found and package["name"] in FALLBACKS:
            spdx, holder = FALLBACKS[package["name"]]
            template = (ROOT / "scripts" / "licenses" / f"{spdx}.txt").read_text(encoding="utf-8")
            found = [template.replace("{holder}", holder)]
        if not found:
            missing.append(f"{package['name']} {package['version']} ({package['license']})")
            continue
        for text in found:
            texts.setdefault(text.strip().replace("\r\n", "\n"), []).append(label)

    if missing:
        print("no license text found for:", file=sys.stderr)
        for line in missing:
            print(f"  {line}", file=sys.stderr)
        return 1

    rule = "=" * 78
    parts = [
        "tuck includes the following third-party software. Their licenses and",
        "notices follow, each with the packages it applies to.",
        "",
        f"{len(packages)} packages.",
        "",
    ]
    for text, labels in sorted(texts.items(), key=lambda item: item[1][0].lower()):
        parts += [rule, *sorted(set(labels), key=str.lower), rule, "", text, ""]
    output.write_text("\n".join(parts), encoding="utf-8", newline="\n")
    print(f"wrote {output} ({len(packages)} packages, {len(texts)} texts)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
