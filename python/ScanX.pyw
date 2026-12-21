#!/usr/bin/env python3
"""ScanX.pyw — windowless launcher for the ScanX desktop window.

On Windows, double-clicking a ``.pyw`` file runs it with ``pythonw.exe``, which
has no console: only the ScanX window appears. ScanX itself is the native
executable (Rust, egui) available from

    https://github.com/hyperdel/ScanX/releases/latest

The installer ``ScanX-Setup.exe`` already creates Start Menu and desktop
shortcuts that start ScanX directly; this launcher is for people who prefer to
start it from a Python script or shortcut. It looks for ScanX next to this
file, in a local build, in the standard install locations and on PATH (or uses
the ``SCANX_BIN`` environment variable), then launches it. If ScanX is not
installed, a message box explains where to get it.

On macOS and Linux the same file works with ``python3 ScanX.pyw``.
"""

from scanx_launcher import main

if __name__ == "__main__":
    raise SystemExit(main(gui_only=True))
