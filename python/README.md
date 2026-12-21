# Python launchers

ScanX is a single native executable written in Rust (command line + egui
window). The files in this folder are optional Python launchers for people who
want to start ScanX from Python, a `.pyw` shortcut or a script. They contain no
downloader logic of their own: each one locates the ScanX executable and hands
over to it.

| File | Purpose |
| --- | --- |
| `ScanX.pyw` | Windowless launcher. On Windows, double-clicking it runs under `pythonw.exe`, so **no console window appears** — only the ScanX window. Shows a message box with the download link if ScanX is not installed. |
| `scanx.py` | Command-line launcher. Forwards arguments to ScanX and returns its exit code: `python scanx.py --help`, `python scanx.py URL --cbz`. |
| `scanx_launcher.py` | Shared lookup logic (`SCANX_BIN`, beside the script, repository root, `dist/`, `target/release`, standard install locations, `PATH`). |

## Where the launcher looks for ScanX

1. `SCANX_BIN` environment variable, if set (full path to the executable).
2. Beside the launcher, one folder up, and in `dist/`.
3. A local Cargo build: `target/release/` then `target/debug/`.
4. An AppImage in the launcher's folder, `~/Applications` or `~/Downloads`.
5. The Windows installer location (`%LOCALAPPDATA%\Programs\ScanX\ScanX.exe`, `%ProgramFiles%\ScanX\ScanX.exe`).
6. `ScanX` / `scanx` on `PATH`.

## Typical use

- **Windows shortcut:** right-click `ScanX.pyw` → *Send to* → *Desktop (create shortcut)*.
  For the ScanX icon on that shortcut, right-click it → *Properties* → *Change Icon* and pick
  `assets\brand\scanx.ico`.
- **Frozen single file (optional):** if you want one `.exe` with the ScanX icon baked in,
  build the launcher with PyInstaller on Windows:

  ```bat
  pyinstaller --noconsole --onefile --name ScanX --icon ..\assets\brand\scanx.ico ScanX.pyw
  ```

  The result still needs ScanX installed, or `ScanX.exe` placed next to it.

## Requirements

Python 3.8 or newer, standard library only. The launchers do not download or
build anything themselves.
