# Building ScanX

End users do not need anything from this page: download `ScanX-Setup.exe` (Windows), `ScanX.dmg` (macOS)
or `ScanX-x86_64.AppImage` (Linux) from the
[latest release](https://github.com/hyperdel/ScanX/releases/latest). This document is for developers who
want to compile ScanX, build an installer locally, or understand how releases are produced.

## Requirements

- **Rust 1.88 or newer** (edition 2021). Install with [rustup](https://rustup.rs):
  `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (Windows: the installer from rustup.rs).
- A C/C++ linker for your platform:
  - **Windows:** the MSVC toolchain (`x86_64-pc-windows-msvc`), which is rustup's default on Windows and
    needs the *Desktop development with C++* workload of Visual Studio Build Tools. It also provides
    `rc.exe`, which `build.rs` uses to embed `assets/brand/scanx.ico` and the version information into
    `ScanX.exe`. With the GNU toolchain, `windres` is used instead. If neither is found, the build prints a
    warning and still succeeds (the window icon is loaded at runtime either way).
  - **macOS:** the Xcode Command Line Tools (`xcode-select --install`).
  - **Linux:** `build-essential` and `pkg-config`; the window itself needs a desktop with OpenGL (X11 or
    Wayland). On Debian/Ubuntu: `sudo apt install build-essential pkg-config libx11-dev libxi-dev libxcursor-dev libxrandr-dev libxkbcommon-dev libgl1-mesa-dev`.
    These libraries are only needed to *compile*; the released binary loads the system's own copies.

The first build compiles egui/eframe and the HTTP/TLS stack, so it takes a few minutes; later builds are
incremental.

## Build and run

```bash
cargo build --release            # executable: target/release/scanx (Windows: scanx.exe)
cargo run --release              # no arguments: opens the desktop window
cargo run --release -- --help    # command line
cargo test                       # unit tests, including the headless egui test
scripts/check.sh                 # fmt check + tests + --check-locales
```

The release profile uses `opt-level = 2` and `strip = true` (`Cargo.toml`). Locale catalogs
(`locales/*.json`) are embedded at compile time; the executable is self-contained.

### Windows: no console, and the CLI

`src/main.rs` starts with

```rust
#![cfg_attr(windows, windows_subsystem = "windows")]
```

so `scanx.exe` is linked as a **Windows GUI application**. Double-clicking it, or starting it from a
shortcut, opens only the ScanX window — no console window appears or flashes.

When arguments are present, `src/win.rs` calls `AttachConsole(ATTACH_PARENT_PROCESS)` and binds
`CONOUT$` / `CONIN$` to the standard handles, so `ScanX.exe --help` or `ScanX.exe URL --cbz` started from
cmd, PowerShell or Windows Terminal prints into that window and enables ANSI colors. Standard handles that
are already valid (redirection: `ScanX.exe --help > help.txt`) are kept. Without a parent console the
handles point at `NUL`, so printing can never fail.

Caveat: `cmd.exe` does not wait for GUI-subsystem programs — after attaching the console it returns to the
prompt while ScanX keeps running. Output still appears in the same window. In batch files, use
`start /wait ScanX.exe …` when you need the exit code; PowerShell scripts wait automatically.

## Packaging (what the release workflow runs)

Everything is written to `dist/` (ignored by git). Each script can be run by hand after
`cargo build --release`; all three are also run unchanged by [`.github/workflows/release.yml`](.github/workflows/release.yml).

### Windows — `ScanX-Setup.exe` (NSIS 3.08+)

```bat
cargo build --release
mkdir dist
makensis /DAPP_VERSION=1.0.0 /DAPP_VERSION_4=1.0.0.0 packaging\windows\ScanX.nsi
```

Result: `dist\ScanX-Setup.exe`. NSIS (`makensis`) runs on Windows, Linux and macOS, so the same
[`packaging/windows/ScanX.nsi`](packaging/windows/ScanX.nsi) also builds the installer on a Linux machine
from a cross-compiled executable — pass the full paths in the native style of that machine,
`-DROOT="$PWD" -DSCANX_EXE="$PWD/target/x86_64-pc-windows-gnu/release/scanx.exe"` on Linux/macOS,
`-DROOT=D:\src\ScanX` on Windows (see [packaging/README.md](packaging/README.md)). The script itself uses
the separator of the system makensis runs on (`\` on Windows, `/` elsewhere), because Windows NSIS rejects
paths that mix the two. The script:

- installs `scanx.exe` as `ScanX.exe` in `%LOCALAPPDATA%\Programs\ScanX`; the install is per-user and needs
  no administrator rights (a custom folder can be chosen on the directory page),
- adds a Start Menu folder (ScanX, Uninstall ScanX, ScanX on GitHub) and a desktop shortcut, all using the
  icon embedded in `ScanX.exe`,
- writes the uninstaller and the *Settings → Apps → Installed apps* entry (`HKCU`, with icon, version,
  publisher and size); uninstalling removes shortcuts, files and registry keys but never the user's
  downloads,
- uses the ScanX icon for the wizard and the uninstaller, solid LZMA compression, Unicode, DPI-aware.

The workflow also copies the bare executable to `dist\ScanX-portable.exe`.

### macOS — `ScanX.dmg`

```bash
cargo build --release
bash packaging/macos/build-dmg.sh 1.0.0
```

Result: `dist/ScanX.app` and `dist/ScanX.dmg` (the DMG contains `ScanX.app`, an `Applications` shortcut and
`LICENSE.txt`). `build-dmg.sh` fills [packaging/macos/Info.plist](packaging/macos/Info.plist) with the
version, copies `assets/brand/scanx.icns` into `Contents/Resources/AppIcon.icns` and ad-hoc signs the
bundle (`codesign --force --deep --sign -`).

The workflow builds a **universal** binary so one DMG runs on Apple Silicon and Intel:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
lipo -create -output target/release/scanx \
  target/aarch64-apple-darwin/release/scanx target/x86_64-apple-darwin/release/scanx
SCANX_BIN=target/release/scanx packaging/macos/build-dmg.sh 1.0.0
```

The bundle is not notarized (that needs an Apple Developer ID): on first launch, right-click → **Open**.
The command line is available as `/Applications/ScanX.app/Contents/MacOS/ScanX --help`.

### Linux — `ScanX-x86_64.AppImage` and `ScanX-linux-x86_64.tar.gz`

```bash
cargo build --release
bash packaging/linux/build-appimage.sh 1.0.0
```

The script assembles an AppDir (`AppRun`, `ScanX`, `scanx.desktop`, `scanx.png`, AppStream metadata) and
runs `appimagetool` (`--appimage-extract-and-run`, so FUSE is not needed to build). `appimagetool` is
downloaded to `~/.cache/scanx-tools` on first use, or set `APPIMAGETOOL=/path/to/appimagetool`. The tarball
contains the binary, `scanx.desktop`, the icon, `LICENSE`, `README.md` and `install.sh`, which installs
per-user into `~/.local/bin`, `~/.local/share/applications` and `~/.local/share/icons`.

The workflow runs this job on `ubuntu-22.04`, so the Linux binaries need glibc 2.35 or newer
(Ubuntu 22.04+, Debian 12+, Fedora 36+, …). Running the AppImage directly needs FUSE 2
(`libfuse2`/`libfuse2t64`); without it use `--appimage-extract-and-run` or the tarball.

## How a release is published

1. Update `version` in `Cargo.toml`, update `checklist.md` items if needed, commit and push to `main`.
2. Tag and push:

   ```bash
   git tag v1.0.0
   git push origin v1.0.0
   ```

3. The **Release** workflow (`.github/workflows/release.yml`) starts:
   - `version` resolves the version from the tag (or from `Cargo.toml` / the manual input) and a numeric
     `x.y.z` for the Windows version resource;
   - `windows` builds `scanx.exe` (MSVC), smoke-tests `--check-locales` and `--version`, runs `makensis` on
     `packaging\windows\ScanX.nsi` and stages `ScanX-Setup.exe` and `ScanX-portable.exe`;
   - `macos` builds the universal binary, runs `build-dmg.sh` and produces `ScanX.dmg`;
   - `linux` builds the release binary, runs `build-appimage.sh` and smoke-tests the AppImage;
   - `publish` downloads all artifacts, writes `SHA256SUMS.txt`, and creates or updates the GitHub Release
     for the tag with generated release notes and the six assets.

   Versions containing a hyphen (`v1.1.0-rc.1`) are marked as pre-releases.
4. The release can also be started by hand: **Actions → Release → Run workflow** (optionally type a version
   and tick *draft*). The tag `v<version>` is created at the selected commit.

CI (`.github/workflows/ci.yml`) runs on every push to `main` and every pull request: `cargo fmt --check`,
`cargo clippy --all-targets` (non-fatal), `cargo build`, `cargo test`, `--check-locales` and the Python
launchers, on Linux, Windows and macOS.

### Things that can only be verified on the target OS

Building on Linux cannot exercise the Windows-only code paths (`src/win.rs`, `build.rs` with `rc.exe`) or
`hdiutil`/`codesign`. Before tagging a release, let the workflow run (or use *Run workflow* with *draft*
ticked) and check the produced assets; [checklist.md](checklist.md) lists the manual checks.

## Clean source archive

`scripts/make-source-zip.py` rebuilds `ScanX.zip`, the clean source tree (`src/`, `python/`, `locales/`,
`assets/brand/`, `packaging/`, `scripts/`, `.github/workflows/`, `Cargo.toml`, `build.rs`, the docs and
`.gitignore`). `target/`, `dist/`, `uploads/`, `AGENTS.md`, `Cargo.lock`, `ScanX.zip` and caches are never
included. The script prints the file count, size and SHA-256.

## Troubleshooting

| Symptom | Cause / fix |
| --- | --- |
| `cargo:warning=could not embed the Windows icon/version resource` | `rc.exe` (MSVC) or `windres` (GNU) not on `PATH`. Install Visual Studio Build Tools or use the MSVC toolchain. The build still succeeds. |
| `error: rustc 1.87 is not supported by …` | Update Rust: `rustup update stable` (1.88+ required). |
| Linux: `error while loading shared libraries: libGL.so.1` | Install your distribution's OpenGL/Mesa runtime (`libgl1`, `mesa-libGL`). |
| AppImage does not start | `chmod +x`, install FUSE 2, or run `./ScanX-x86_64.AppImage --appimage-extract-and-run`. |
| SmartScreen / Gatekeeper warning | Expected for unsigned builds; see the notes in the README. |
| `cmd.exe` returns before the download ends | GUI-subsystem executable; use `start /wait ScanX.exe …` (see above). |
