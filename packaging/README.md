# Packaging

Everything in this folder turns the compiled ScanX binary (`target/release/scanx` or `scanx.exe`) into the
files attached to a GitHub Release. Nothing here contains application logic. The installers are built
automatically by [`.github/workflows/release.yml`](../.github/workflows/release.yml) whenever a `v*` tag is
pushed (or when the workflow is started by hand); the scripts can also be run locally after
`cargo build --release`.

| Platform | Files | Output (in `dist/`) | Runs on |
| --- | --- | --- | --- |
| Windows | `windows/ScanX.nsi` | `ScanX-Setup.exe` (installer), `ScanX-portable.exe` (staged by the workflow) | Anything with NSIS 3.08+ (`makensis`): Windows, Linux, macOS |
| macOS | `macos/Info.plist`, `macos/build-dmg.sh` | `ScanX.app`, `ScanX.dmg` | macOS (`codesign`, `hdiutil`) |
| Linux | `linux/build-appimage.sh`, `linux/scanx.desktop`, `linux/install.sh` | `ScanX-x86_64.AppImage`, `ScanX-linux-x86_64.tar.gz` | Linux (`appimagetool`, `curl`, `tar`) |

`dist/` is listed in `.gitignore` and is never committed or included in `ScanX.zip`.

## Windows — NSIS installer

```bat
cargo build --release
mkdir dist
makensis /DAPP_VERSION=1.0.0 /DAPP_VERSION_4=1.0.0.0 packaging\windows\ScanX.nsi
```

On Linux or macOS the same script works (NSIS for Linux/Mac is a normal package, `apt install nsis` on
Debian/Ubuntu); point it at the cross-compiled executable if it is not in `target/release`:

```bash
cargo build --release --target x86_64-pc-windows-gnu --bin scanx
mkdir -p dist
makensis -DAPP_VERSION=1.0.0 -DAPP_VERSION_4=1.0.0.0 \
  -DROOT="$PWD" -DSCANX_EXE="$PWD/target/x86_64-pc-windows-gnu/release/scanx.exe" \
  packaging/windows/ScanX.nsi
```

`-DROOT=…` overrides the repository root the script finds `LICENSE`, `README.md`, `assets/brand/scanx.ico`
and the output folder `dist/` under, and `-DSCANX_EXE=…` overrides the default `target/release/scanx.exe`.
Both `/DNAME=VALUE` and `-DNAME=VALUE` are accepted. On Windows you can also simply build with
`cargo build --release`, put `scanx.exe` in `target\release\` and omit both overrides.

**Path style matters to NSIS.** The script picks the separator of the machine makensis runs on
(`\` on Windows, `/` on Linux and macOS — NSIS defines `NSIS_WIN32_MAKENSIS` only on Windows) and uses it
for every path it builds. Any path you pass yourself (`-DROOT`, `-DSCANX_EXE`) must use that same native
style: `-DROOT=D:\src\ScanX` on Windows, `-DROOT="$PWD"` on Linux/macOS. Mixed or foreign separators make
NSIS report `no files found` (Windows) — e.g. `D:\repo/LICENSE` or `./LICENSE`. The release workflow passes
`D:\...` on Windows and `$GITHUB_WORKSPACE` on Linux, so each build uses its native style.

What `ScanX.nsi` does:

- `scanx.exe` (built with `#![cfg_attr(windows, windows_subsystem = "windows")]`, so no console appears) is
  installed as `ScanX.exe` in `%LOCALAPPDATA%\Programs\ScanX`. The install is **per-user**
  (`RequestExecutionLevel user`): no UAC prompt, no administrator rights. A custom folder can be chosen on
  the directory page.
- Pages: Welcome → License (`LICENSE`) → Components → Install folder → Install → Finish, with a
  *Run ScanX now* checkbox and a link to the GitHub repository. The wizard and the uninstaller use
  `assets/brand/scanx.ico`.
- Components: **ScanX (required)**, **Start Menu shortcuts** (ScanX, Uninstall ScanX, ScanX on GitHub),
  **Desktop shortcut**. Shortcuts start `ScanX.exe` directly with its embedded icon, so double-clicking
  opens only the window.
- The installed folder receives `ScanX.exe`, `LICENSE.txt`, `README.md` and `Uninstall.exe`.
- Uninstall information is written to `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\ScanX`
  (name, version, publisher, icon, size, quiet uninstall string), so ScanX appears in *Settings → Apps →
  Installed apps* with its icon. Uninstalling removes the shortcuts, the files, the Start Menu folder and
  the registry keys, and never touches the user's downloads.
- `APP_VERSION` is the release version shown in the wizard and in *Installed apps*; `APP_VERSION_4` is the
  four-part `x.y.z.0` numeric version used for the installer's version resource. Both default to
  `1.0.0` / `1.0.0.0` when not passed. The workflow passes both from the tag.
- Solid LZMA compression, Unicode (`Unicode true`), DPI-aware wizard.

The installer is not code-signed; see the README for the SmartScreen note.

## macOS — app bundle and DMG

```bash
packaging/macos/build-dmg.sh 1.0.0            # uses target/release/scanx
SCANX_BIN=/path/to/scanx packaging/macos/build-dmg.sh 1.0.0
```

`build-dmg.sh` creates `dist/ScanX.app` (`Contents/MacOS/ScanX`, `Contents/Resources/AppIcon.icns` from
`assets/brand/scanx.icns`, `Contents/Info.plist` generated from `Info.plist` with `@VERSION@`,
`@BUILD_VERSION@`, `@EXECUTABLE@` and `@ICON@` replaced) and ad-hoc signs it. `dist/ScanX.dmg` contains the
app, a link to `/Applications` and `LICENSE.txt`.

The release workflow builds a universal binary first (`cargo build` for `aarch64-apple-darwin` and
`x86_64-apple-darwin`, combined with `lipo`) so a single DMG runs on Apple Silicon and Intel Macs (macOS 11
or newer). The app is not notarized: first launch needs right-click → *Open*.

## Linux — AppImage and tarball

```bash
packaging/linux/build-appimage.sh 1.0.0       # uses target/release/scanx
```

`build-appimage.sh` assembles `dist/ScanX.AppDir` (binary in `usr/bin/ScanX`, `AppRun`, `scanx.desktop`,
`scanx.png` and the 512/256 px icons, minimal AppStream metadata) and packages it with `appimagetool`.
If `APPIMAGETOOL` is not set, `appimagetool-x86_64.AppImage` is downloaded once to
`~/.cache/scanx-tools/` and run with `--appimage-extract-and-run`, so FUSE is not required to build.

It also writes `dist/ScanX-linux-x86_64.tar.gz` with `ScanX`, `scanx.desktop`, `scanx.png`, `install.sh`,
`LICENSE` and `README.md`. `install.sh` installs for the current user only:

- `~/.local/bin/ScanX`
- `~/.local/share/applications/scanx.desktop`
- `~/.local/share/icons/hicolor/512x512/apps/scanx.png`

The workflow builds on `ubuntu-22.04` so the binaries need only glibc 2.35+ (Ubuntu 22.04+, Debian 12+,
Fedora 36+). If that runner image is ever retired, change `runs-on` for the `linux` job in
`.github/workflows/release.yml` to `ubuntu-latest` or `ubuntu-24.04` (the binaries then need glibc 2.39+), or
run the job in a container. Users running the AppImage need FUSE 2 (`libfuse2` on 22.04, `libfuse2t64` on
24.04); without it they can run `./ScanX-x86_64.AppImage --appimage-extract-and-run` or use the tarball.

## Release assets

The `publish` job in the release workflow collects the artifacts and attaches these files to the GitHub
Release for the tag:

| Asset | Built by |
| --- | --- |
| `ScanX-Setup.exe` | `windows` job → `makensis /DAPP_VERSION=… /DAPP_VERSION_4=… packaging\windows\ScanX.nsi` |
| `ScanX-portable.exe` | `windows` job → copy of `target\release\scanx.exe` |
| `ScanX.dmg` | `macos` job → `packaging/macos/build-dmg.sh` |
| `ScanX-x86_64.AppImage` | `linux` job → `packaging/linux/build-appimage.sh` |
| `ScanX-linux-x86_64.tar.gz` | `linux` job → `packaging/linux/build-appimage.sh` |
| `SHA256SUMS.txt` | `publish` job → `sha256sum` of the five files above |

The README buttons and the "Download and install" table link to
`https://github.com/hyperdel/ScanX/releases/latest/download/<asset>`, so keep these names stable.
