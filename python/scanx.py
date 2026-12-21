#!/usr/bin/env python3
"""scanx.py — command-line launcher for ScanX.

Forwards every argument to the ScanX executable, so all documented options
work the same way:

    python scanx.py --help
    python scanx.py --gui
    python scanx.py https://example.com/series/chapter-1 --cbz
    python scanx.py --lang ja --help

ScanX must be installed (ScanX-Setup.exe, ScanX.dmg, the AppImage), built from
source, or pointed to by the SCANX_BIN environment variable.
"""

from scanx_launcher import main

if __name__ == "__main__":
    raise SystemExit(main(gui_only=False))
