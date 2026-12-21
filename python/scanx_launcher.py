"""Shared logic for the Python launchers of ScanX.

ScanX itself is a single native executable (Rust, egui). The Python files in
this folder are optional conveniences for people who prefer to start ScanX
from a script, a shortcut or a Python-aware tool:

    ScanX.pyw   windowless launcher (double-click -> ScanX window, no console)
    scanx.py    command-line launcher (forwards arguments to ScanX)

Both look for the ScanX executable and hand over to it. Nothing is downloaded
or built here; if ScanX is not installed the launcher says so and points to the
official releases page.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

APP_NAME = "ScanX"
VERSION = "1.0.0"
RELEASES_URL = "https://github.com/hyperdel/ScanX/releases/latest"

MISSING_MESSAGE = (
    "ScanX was not found on this computer.\n\n"
    "Install it from the official releases page:\n"
    f"  {RELEASES_URL}\n\n"
    "On Windows, run the downloaded ScanX-Setup.exe.\n"
    "If you built ScanX from source, keep this launcher next to the ScanX\n"
    "executable or set the SCANX_BIN environment variable to its full path."
)


def _candidates():
    """Yield every place where a ScanX executable may live, best first."""
    override = os.environ.get("SCANX_BIN")
    if override:
        yield Path(override)

    here = Path(__file__).resolve().parent
    root = here.parent

    if os.name == "nt":
        names = ("ScanX.exe", "scanx.exe")
    else:
        names = ("ScanX", "scanx")

    # Beside this script, one level up (repository root), and in dist/.
    for base in (here, root, root / "dist"):
        for name in names:
            yield base / name

    # A local Cargo build tree.
    for profile in ("release", "debug"):
        for name in names:
            yield root / "target" / profile / name

    # macOS application bundles.
    yield Path("/Applications/ScanX.app/Contents/MacOS/ScanX")
    yield Path.home() / "Applications/ScanX.app/Contents/MacOS/ScanX"

    # Linux install locations (and an AppImage sitting next to the launcher or
    # in ~/Applications).
    for base in (here, root, Path.home() / "Applications", Path.home() / "Downloads"):
        yield base / "ScanX-x86_64.AppImage"
        yield base / "ScanX.AppImage"

    # Windows installer locations.
    for variable in ("LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"):
        base = os.environ.get(variable)
        if base:
            yield Path(base) / "Programs" / "ScanX" / "ScanX.exe"
            yield Path(base) / "ScanX" / "ScanX.exe"

    # Anything on PATH.
    for name in ("ScanX", "scanx"):
        found = shutil.which(name)
        if found:
            yield Path(found)


def find_executable() -> Path | None:
    """Return the first existing ScanX executable, or None."""
    seen = set()
    for path in _candidates():
        key = str(path).lower() if os.name == "nt" else str(path)
        if key in seen:
            continue
        seen.add(key)
        try:
            if path.is_file():
                return path
        except OSError:
            continue
    return None


def show_message(text: str, error: bool = False) -> None:
    """Show a native message box (Windows, windowless) or write to stderr."""
    if os.name == "nt":
        try:
            import ctypes

            icon = 0x10 if error else 0x40  # MB_ICONERROR / MB_ICONINFORMATION
            ctypes.windll.user32.MessageBoxW(None, text, APP_NAME, icon)
            return
        except Exception:
            pass
    stream = sys.stderr
    if stream is not None:
        print(text, file=stream, flush=True)


def main(gui_only: bool) -> int:
    """Run ScanX. `gui_only` is True for ScanX.pyw (no console to report to)."""
    args = list(sys.argv[1:])
    executable = find_executable()

    if executable is None:
        if gui_only:
            show_message(MISSING_MESSAGE, error=True)
        else:
            print(MISSING_MESSAGE, file=sys.stderr)
        return 127

    if os.name != "nt":
        # POSIX: replace this Python process, so signals, exit codes and
        # arguments behave exactly as if ScanX had been started directly.
        os.execv(str(executable), [str(executable), *args])

    # Windows: pythonw.exe (for .pyw) and ScanX.exe are both GUI processes, so
    # no console window appears. For the CLI launcher, python.exe waits and the
    # exit code is passed through.
    process = subprocess.Popen([str(executable), *args], close_fds=True)
    if gui_only and not args:
        # The window lives in its own process; the launcher can exit now.
        return 0
    return process.wait()
