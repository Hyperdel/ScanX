#!/usr/bin/env python3
"""Rebuild ScanX.zip: the clean source tree to push to GitHub (or upload anywhere).

Usage:
    python3 scripts/make-source-zip.py            # writes ScanX.zip in the repository root
    python3 scripts/make-source-zip.py --list     # only list what would be included

The archive contains a single top-level folder, ScanX/, with exactly:

    src/  python/  locales/  assets/brand/  packaging/  scripts/  .github/workflows/
    Cargo.toml  build.rs  README.md  LICENSE  BUILD.md  CONTRIBUTING.md  SECURITY.md
    .gitignore  checklist.md

Nothing else is shipped: no target/, dist/, uploads/, Cargo.lock, AGENTS.md, ScanX.zip,
__pycache__, editor or OS scratch files, or leftover build output.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import stat
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "ScanX.zip"
TOP = "ScanX"

# Files kept at the repository root.
ROOT_FILES = [
    "Cargo.toml",
    "build.rs",
    "README.md",
    "LICENSE",
    "BUILD.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    ".gitignore",
    "checklist.md",
]

# Folders copied in full (recursively).
TREES = [
    "src",
    "python",
    "locales",
    "assets/brand",
    "packaging",
    "scripts",
    ".github/workflows",
]

# Entries that look like build output, caches or scratch files and must never ship.
FORBIDDEN_DIRS = {"target", "dist", "uploads", "__pycache__", ".git", "node_modules", ".idea", ".vscode"}
FORBIDDEN_FILES = {"AGENTS.md", "Cargo.lock", "ScanX.zip", "ScanX-Setup.exe", "ScanX-portable.exe", ".DS_Store", "Thumbs.db", ".freecode-source-ready"}
FORBIDDEN_SUFFIXES = (".pyc", ".pyo", ".rs.bk", ".orig", ".rej", ".swp", ".tmp", ".part", ".log")

# Files that must be present for the repository to build and release correctly.
REQUIRED = [
    "src/main.rs",
    "src/win.rs",
    "src/gui.rs",
    "locales/en.json",
    "assets/brand/scanx-icon.png",
    "assets/brand/scanx-lockup.png",
    "assets/brand/scanx.ico",
    "assets/brand/scanx.icns",
    "python/ScanX.pyw",
    "python/scanx.py",
    "packaging/windows/ScanX.nsi",
    "packaging/macos/build-dmg.sh",
    "packaging/macos/Info.plist",
    "packaging/linux/build-appimage.sh",
    "packaging/linux/scanx.desktop",
    ".github/workflows/release.yml",
    ".github/workflows/ci.yml",
    "scripts/check.sh",
    "scripts/make-source-zip.py",
]


def forbidden(rel: str) -> bool:
    parts = Path(rel).parts
    if any(part in FORBIDDEN_DIRS for part in parts[:-1]) or parts[-1] in FORBIDDEN_DIRS:
        return True
    if parts[-1] in FORBIDDEN_FILES:
        return True
    return rel.endswith(FORBIDDEN_SUFFIXES)


def collect() -> list[str]:
    files: list[str] = []
    missing = [name for name in ROOT_FILES + TREES if not (ROOT / name).exists()]
    if missing:
        sys.exit("error: missing from the repository: " + ", ".join(missing))
    for name in ROOT_FILES:
        files.append(name)
    for tree in TREES:
        base = ROOT / tree
        for path in sorted(base.rglob("*")):
            if path.is_dir():
                continue
            rel = path.relative_to(ROOT).as_posix()
            if forbidden(rel):
                continue
            files.append(rel)
    return sorted(dict.fromkeys(files))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--list", action="store_true", help="list the files that would be included and exit")
    parser.add_argument("--output", default=str(OUTPUT), help="archive path (default: ScanX.zip in the repository root)")
    args = parser.parse_args()

    files = collect()
    absent = [rel for rel in REQUIRED if rel not in files]
    if absent:
        sys.exit("error: required files are missing or excluded: " + ", ".join(absent))
    bad = [rel for rel in files if forbidden(rel)]
    if bad:
        sys.exit("error: forbidden files would be shipped: " + ", ".join(bad))

    if args.list:
        for rel in files:
            print(rel)
        print(f"{len(files)} files")
        return 0

    output = Path(args.output).resolve()
    tmp = output.with_suffix(output.suffix + ".tmp")
    with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for rel in files:
            info = zipfile.ZipInfo.from_file(ROOT / rel, f"{TOP}/{rel}")
            info.compress_type = zipfile.ZIP_DEFLATED
            # Keep shell/Python entry points executable when the archive is extracted on Unix.
            executable = rel.endswith((".sh", ".py", ".pyw"))
            info.external_attr = (stat.S_IFREG | (0o755 if executable else 0o644)) << 16
            with open(ROOT / rel, "rb") as handle:
                archive.writestr(info, handle.read(), compresslevel=9)
    os.replace(tmp, output)

    # Verify the archive before reporting success.
    with zipfile.ZipFile(output) as archive:
        corrupt = archive.testzip()
        if corrupt is not None:
            sys.exit(f"error: corrupted entry in archive: {corrupt}")
        names = archive.namelist()
        tops = sorted({name.split("/")[1] for name in names if name.startswith(TOP + "/") and len(name.split("/")) > 1})
    digest = hashlib.sha256(output.read_bytes()).hexdigest()

    print(f"{output.name}: {len(files)} files, {output.stat().st_size:,} bytes")
    print(f"top level: {', '.join(tops)}")
    print(f"sha256: {digest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
