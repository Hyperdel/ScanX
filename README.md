<p align="center">
  <img src="assets/brand/scanx-lockup.png" alt="ScanX — universal downloader and reader for manga, comics, webtoons, graphic novels and BD" width="520">
</p>

<h1 align="center">ScanX</h1>

<p align="center">
  <strong>Universal downloader and reader for manga, comics, webtoons, graphic novels and BD.</strong><br>
  Command line and native desktop window · Rust + egui · English, French, Spanish, German, Arabic, Japanese
</p>

<p align="center">
  <a href="https://github.com/hyperdel/ScanX/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/hyperdel/ScanX?style=flat-square&label=release&color=4285F4"></a>
  <a href="https://github.com/hyperdel/ScanX/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/hyperdel/ScanX/total?style=flat-square&label=downloads&color=00D2FF"></a>
  <a href="https://github.com/hyperdel/ScanX/actions/workflows/ci.yml"><img alt="CI status" src="https://img.shields.io/github/actions/workflow/status/hyperdel/ScanX/ci.yml?style=flat-square&label=ci"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/github/license/hyperdel/ScanX?style=flat-square&color=171923"></a>
  <a href="Cargo.toml"><img alt="Rust 1.88+" src="https://img.shields.io/badge/rust-1.88%2B-171923?style=flat-square&logo=rust&logoColor=white"></a>
  <img alt="Platforms: Windows, macOS, Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-171923?style=flat-square">
</p>

<p align="center">
  <a href="https://github.com/hyperdel/ScanX/releases/latest/download/ScanX-Setup.exe"><img alt="Download for Windows — ScanX-Setup.exe" src="https://img.shields.io/badge/Download-Windows%20installer-4285F4?style=for-the-badge&logo=windows&logoColor=white"></a>
  <a href="https://github.com/hyperdel/ScanX/releases/latest/download/ScanX.dmg"><img alt="Download for macOS — ScanX.dmg" src="https://img.shields.io/badge/Download-macOS%20DMG-171923?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/hyperdel/ScanX/releases/latest/download/ScanX-x86_64.AppImage"><img alt="Download for Linux — ScanX-x86_64.AppImage" src="https://img.shields.io/badge/Download-Linux%20AppImage-00D2FF?style=for-the-badge&logo=linux&logoColor=171923"></a>
</p>

<p align="center">
  <a href="https://github.com/hyperdel/ScanX/releases/latest"><strong>All releases and checksums →</strong></a>
</p>

---

## Download and install

Every release is built automatically by GitHub Actions
([`.github/workflows/release.yml`](.github/workflows/release.yml)) when a version tag is pushed, and attached
to the [latest release](https://github.com/hyperdel/ScanX/releases/latest). **You do not need Rust, Cargo or
any developer tool** — download a file, double-click it, and the ScanX window opens with no console.

| Platform | File | What to do |
| --- | --- | --- |
| Windows 10/11 (x64) | [`ScanX-Setup.exe`](https://github.com/hyperdel/ScanX/releases/latest/download/ScanX-Setup.exe) | **Recommended.** Run the installer: it installs ScanX per-user (no administrator rights needed), adds Start Menu and desktop shortcuts, an uninstaller and the ScanX icon. |
| Windows (portable) | [`ScanX-portable.exe`](https://github.com/hyperdel/ScanX/releases/latest/download/ScanX-portable.exe) | No installer: download and double-click. |
| macOS 11+ (Apple Silicon + Intel) | [`ScanX.dmg`](https://github.com/hyperdel/ScanX/releases/latest/download/ScanX.dmg) | Open the DMG, drag **ScanX** into *Applications*, then right-click → **Open** the first time. |
| Linux (x86_64) | [`ScanX-x86_64.AppImage`](https://github.com/hyperdel/ScanX/releases/latest/download/ScanX-x86_64.AppImage) | `chmod +x ScanX-x86_64.AppImage`, then double-click it or run it. Needs FUSE (on Ubuntu 24.04: `sudo apt install libfuse2t64`). |
| Linux (x86_64, no FUSE) | [`ScanX-linux-x86_64.tar.gz`](https://github.com/hyperdel/ScanX/releases/latest/download/ScanX-linux-x86_64.tar.gz) | Extract, then run `./install.sh` — a per-user install to `~/.local` with a menu entry. |
| Checksums | [`SHA256SUMS.txt`](https://github.com/hyperdel/ScanX/releases/latest/download/SHA256SUMS.txt) | `certutil -hashfile ScanX-Setup.exe SHA256` (Windows), `shasum -a 256 ScanX.dmg` (macOS), `sha256sum …` (Linux). |

> [!NOTE]
> **First launch on Windows:** the installer is not code-signed, so SmartScreen may show *"Windows protected
> your PC"* — choose **More info → Run anyway**. On macOS the app is ad-hoc signed but not notarized; use
> right-click → **Open** once. On Linux, make the AppImage executable in its properties if your file manager
> does not offer it directly.

<details>
<summary><strong>Prefer the command line, or building from source?</strong></summary>

The installed executable is both the window and the CLI: with no arguments it opens the desktop window;
with arguments it behaves like a classic console program.

```powershell
ScanX.exe                                   # desktop window only, no console
ScanX.exe --help                            # localized help (en, fr, es, de, ar, ja)
ScanX.exe https://example.com/series/chapter-1 --cbz --pdf --clean
ScanX.exe --lang ja --help
```

```bash
# macOS: the binary inside the app bundle
/Applications/ScanX.app/Contents/MacOS/ScanX --help
# Linux AppImage
./ScanX-x86_64.AppImage --help
```

Building from source (Rust 1.88 or newer) is only needed for development — see [BUILD.md](BUILD.md).

</details>

---

## What ScanX does

ScanX collects the page images of a chapter or issue — Japanese manga, American or European comics, vertical
webtoon episodes, graphic novels and franco-belgian BD (*bande dessinée*) — keeps them in reading order,
checks every file, previews CBZ files in a built-in reader, and packs the result as a **CBZ**, a **PDF**, or
loose images. Downloads resume, retry with backoff, and can be paused or cancelled. The interface — window,
help, logs, errors and tooltips — is translated into English, French, Spanish, German, Arabic and Japanese.

| Format | Examples | Reader mode |
| --- | --- | --- |
| Manga | shōnen, shōjo, seinen, web manga | RTL manga (right to left) |
| Comics | US monthly issues, trade paperbacks | LTR comic (left to right) |
| BD | franco-belgian albums (*bande dessinée*) | LTR comic (left to right) |
| Graphic novels | one-shot or collected editions | LTR comic (left to right) |
| Webtoons | vertical-strip episodes | single page, LTR comic (left to right) |

**Highlights**

- **One executable, two faces:** double-click for the native window, or script it from the terminal.
- **Zero console:** on Windows the executable is a GUI-subsystem program (`#![windows_subsystem = "windows"]`);
  double-clicking it opens *only* the ScanX window. Started with arguments, it borrows the calling shell's
  console so the CLI works as usual.
- **Packages:** CBZ (Comic Book ZIP), image-only PDF, or loose images — each page validated before it is kept.
- **Reader:** preview pages while they download, or open any CBZ; single or double page; LTR or RTL reading mode.
- **Resilient downloads:** pause / resume / cancel, per-image retries with backoff, rate limiting, parallel
  workers, skip already-downloaded chapters or issues, atomic `.part` writes.
- **E-Ink profiles:** grayscale, contrast-adjusted pages fitted to Kindle, Kobo and other e-readers.
- **Optional browser rendering:** fetch chapter HTML through a local headless Chrome/Chromium for pages that
  need JavaScript.
- **Six languages,** including a right-to-left, shaped Arabic interface.
- **No telemetry, no accounts, no DRM or paywall bypass.**

> [!IMPORTANT]
> **Use ScanX responsibly.** Download only content you have the right to save, respect copyright and each
> website's terms of service. ScanX does not bypass paywalls, logins or DRM.

## Desktop window

`ScanX` (or `ScanX --gui`) opens the egui window:

- **Reader** on the left: previews of the chapter or issue being downloaded, **Open CBZ** (path field, or
  drag & drop a `.cbz` file onto the window), single or double page, and a **Reading mode** choice between
  **LTR comic (left to right)** for comics, graphic novels, webtoons and BD and **RTL manga (right to left)**
  for manga. Click the preview or use the arrow controls to turn pages.
- **Controls** on the right, in two tabs:
  - *Download*: chapter / issue URL (use `{n}` for several chapters or issues), **Series / Title**,
    chapter / issue numbers (`1-3`), pages from/to, pages to skip, CBZ / PDF / images only, keep loose
    images, rotation, pages to rotate, browser rendering, output folder (with an in-app folder chooser).
  - *Advanced*: parallel downloads, requests per second, attempts per image, skip already downloaded
    chapters or issues, allow partial archives, E-Ink profile (presets or a custom `WIDTHxHEIGHT`).
- **Start / Pause / Resume / Cancel**, a progress bar, a localized status line and the activity log.
- **Language** and **Theme** selectors (Light, Dark, E-Ink Paper, E-Ink Night) switch instantly.
- Arabic switches the layout to right-to-left and shapes the text (egui does not shape Arabic itself).
- Closing the window during a download asks for confirmation.

Browser rendering (`--render`, or the render checkbox) uses a locally installed Chrome or Chromium in
headless mode (`--dump-dom`); set `SCANX_BROWSER` to point at a specific executable.

## Command line

```text
ScanX [options] URL [URL ...]
ScanX --file FILE [options]
ScanX --pattern TEMPLATE --start N --end N [options]
ScanX --gui [options]
ScanX --list-languages
```

| Option | Description |
| --- | --- |
| `URL ...` | One or more chapter / issue page URLs (`http://` or `https://`). |
| `--file FILE` | Read chapter / issue URLs from a text file, one per line (`#` comments ignored). |
| `--pattern TEMPLATE` | URL template containing `{n}` (or `{n:02d}`), used with `--start N --end N`. |
| `--start N`, `--end N` | First and last chapter / issue number for `--pattern`. |
| `--name NAME` | Series / title name used for folders and archives. |
| `--cbz`, `--pdf` | Create a `.cbz` and/or `.pdf`; with neither, loose images are kept. |
| `--clean` | Delete loose images after every requested archive was created. |
| `--page-from N`, `--page-to N` | Page range (`--page-to 0` = through the last page). |
| `--skip PAGES` | Skip page numbers, for example `1,5,10-12`. |
| `--rotate ANGLE`, `--rotate-pages PAGES` | Rotate clockwise by 0/90/180/270, all or selected pages. |
| `--eink PROFILE` | E-Ink profile (`kindle`, `kobo-libra`, …) or custom `WIDTHxHEIGHT`. |
| `--render` | Fetch chapter HTML through a locally installed headless Chrome/Chromium. |
| `--selector CSS` | CSS selector for the page images or their container. |
| `--out DIR` | Output folder (default `downloads`). |
| `--workers N`, `--retries N`, `--rate N`, `--delay SECONDS` | Speed and resilience (defaults 6, 4, 4, 1). |
| `--force`, `--allow-partial` | Re-download existing chapters / issues; build archives with missing pages. |
| `--lang CODE` | Interface language: `en`, `fr`, `es`, `de`, `ar`, `ja`. |
| `--list-languages`, `--check-locales` | Print the language table; verify catalog parity. |
| `--gui`, `-h/--help`, `-V/--version` | Window, localized help, version. |

Without `--lang`, ScanX checks `SCANX_LANG`, `LC_ALL`, `LC_MESSAGES`, `LANG`, then falls back to English.
`Ctrl+C` cancels; valid pages already downloaded are kept and the same command resumes. Colors and the
progress bar are used only on interactive terminals; `NO_COLOR=1` disables color.

> [!TIP]
> On Windows, `ScanX.exe` is a GUI-subsystem program, so `cmd.exe` returns to the prompt as soon as the
> console is attached instead of waiting for the download to finish. Run `start /wait ScanX.exe …` (or use
> PowerShell, which waits for native programs in scripts) when a batch file or script needs the exit code.
> Output is still printed to the same window.

### E-Ink profiles

Grayscale JPEG pages with automatic contrast, fitted without cropping to the exact screen size with
white margins: `kindle` (1072×1448), `kindle-old` (600×800), `paperwhite` (1236×1648), `oasis`
(1264×1680), `scribe` (1860×2480), `kobo-clara` (1072×1448), `kobo-libra` (1264×1680), `kobo-sage` /
`kobo-forma` (1440×1920), `kobo-elipsa` (1404×1872), `kobo-nia` (758×1024), or any `WIDTHxHEIGHT`.

## How files are organized

Given `--name "Sample Series" --cbz --clean`, pages are downloaded into `downloads/Sample Series/`
(zero-padded `001.jpg`, `002.jpg`, … with a `.state.json` remembering applied rotation / E-Ink work),
verified, packed as `downloads/Sample Series.cbz`, then the loose folder is removed. Each page is
written as `.part` and renamed only after validation; source images are removed only when every
requested archive really exists.

## Localization

All six catalogs (`en`, `fr`, `es`, `de`, `ar`, `ja`) share the same 252 keys and placeholders; `en.json`
is the source of truth and `ScanX --check-locales` verifies parity. Labels are format-neutral throughout:
**Series / Title**, **Chapter / Issue**, **Reading mode**, and the two modes **LTR comic (left to right)**
and **RTL manga (right to left)**.

## Project layout

```text
.
├── .github/workflows/
│   ├── ci.yml                  format, clippy, build and tests on Linux, Windows, macOS
│   └── release.yml             builds installers on a v* tag and publishes the GitHub Release
├── assets/brand/               scanx-lockup.png, scanx-icon.png, scanx.ico, scanx.icns (+ README)
├── locales/                    en (source of truth), fr, es, de, ar, ja — 252 identical keys each
├── packaging/
│   ├── windows/ScanX.nsi       NSIS installer script → dist/ScanX-Setup.exe
│   ├── macos/                  Info.plist template + build-dmg.sh → dist/ScanX.dmg
│   ├── linux/                  scanx.desktop, install.sh, build-appimage.sh → AppImage + tarball
│   └── README.md               how packaging works, per platform
├── python/
│   ├── ScanX.pyw               windowless launcher (double-click → ScanX window, no console)
│   ├── scanx.py                command-line launcher (forwards arguments to ScanX)
│   ├── scanx_launcher.py       executable lookup shared by both launchers
│   └── README.md
├── scripts/
│   ├── check.sh                cargo test + --check-locales + locale parity (local pre-push check)
│   └── make-source-zip.py      rebuilds the clean source archive ScanX.zip
├── src/
│   ├── main.rs                 entry point; windows_subsystem = "windows"; window or CLI
│   ├── win.rs                  Windows only: attaches the parent console for CLI use, NUL otherwise
│   ├── cli.rs                  handwritten localized argument parser, help, banner, console sink
│   ├── core.rs                 UI-agnostic engine: download, resume, validation, rotation, E-Ink, archives
│   ├── gui.rs, gui/            egui window (worker channel, panels, reader, log) + headless UI test
│   ├── html.rs                 HTML scanner and mini CSS selector matcher
│   ├── pdf.rs                  minimal image-only PDF writer
│   ├── i18n.rs                 embedded catalogs, Translator, Arabic shaping + bidi, parity check
│   └── themes.rs               Light / Dark / E-Ink Paper / E-Ink Night palettes
├── build.rs                    embeds scanx.ico and version info into ScanX.exe (Windows targets)
├── Cargo.toml                  crate metadata and dependencies (Rust 1.88+)
├── README.md · BUILD.md · CONTRIBUTING.md · SECURITY.md · LICENSE · checklist.md · .gitignore
```

## Branding and icons

The interface colors come from the logo palette:

| Color | Hex | Used for |
| --- | --- | --- |
| Navy | `#171923` | Dark theme background, Light theme text, badges |
| Blue | `#4285F4` | Accent: buttons, links, selection, the **X** of the logo |
| Cyan | `#00D2FF` | Highlight: activity-log text in the Dark theme, accents |

The E-Ink Paper and E-Ink Night profiles remain strictly grayscale so e-reader output is not tinted.
The window loads `assets/brand/scanx-icon.png` as its window and taskbar icon at startup; `build.rs` embeds
`assets/brand/scanx.ico` and the version information into `ScanX.exe`; the macOS bundle uses
`assets/brand/scanx.icns`. See [assets/brand/README.md](assets/brand/README.md) for the full list.

## Contributing · Security · License

- [CONTRIBUTING.md](CONTRIBUTING.md) — how to build, test, add a locale string or a packaging change.
- [SECURITY.md](SECURITY.md) — how to report a vulnerability privately.
- [BUILD.md](BUILD.md) — building from source, cross-compiling for Windows, and how releases are made.
- [checklist.md](checklist.md) — release checklist for maintainers.

**Legal disclaimer.** ScanX is a download tool for content you are allowed to save. You are responsible for
how you use it: respect copyright law and each website's terms of service. The examples use the reserved
domain `https://example.com/` only.

**License.** MIT © 2026 hyperdel — see [LICENSE](LICENSE).
