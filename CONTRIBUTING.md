# Contributing to ScanX

Thanks for taking the time to help. Bug reports, locale improvements, documentation fixes and code changes
are all welcome. This guide explains how the project is laid out and what a good contribution looks like.

## Before you start

- **Bugs and ideas:** open an issue with what you expected, what happened, your OS, the ScanX version
  (`ScanX --version`) and, if possible, the exact command or the steps in the window. Screenshots help for
  window issues. Please do not paste copyrighted page URLs or downloaded content into issues.
- **Security problems:** do not open a public issue — follow [SECURITY.md](SECURITY.md).
- **Large changes:** open an issue first so the approach can be agreed before you write code.

## Ground rules

- **Responsible use.** ScanX must not add DRM or paywall bypasses, login circumvention, trackers, telemetry
  or hard-coded credentials. Features that only work by breaking a site's rules will not be merged.
- **Format-neutral wording.** ScanX is a universal downloader and reader for manga, comics, webtoons, graphic
  novels and BD. User-facing text says *Series / Title*, *Chapter / Issue*, and *Reading mode* with
  **LTR comic (left to right)** / **RTL manga (right to left)** — never manga-only terms.
- **All six locales, always.** Every key in `locales/en.json` must exist in `fr`, `es`, `de`, `ar` and `ja`
  with the same placeholders. `ScanX --check-locales` (also run by `scripts/check.sh` and CI) fails on any
  mismatch. `en.json` is the source of truth. If you cannot write a language, copy the English text and say
  so in the pull request; a native speaker will refine it.
- **No infinite widths in egui.** Never pass `f32::INFINITY` (or another unbounded width) to a widget inside
  a panel or `ScrollArea`: egui 0.29 turns it into a NaN hit-test rectangle and panics when the pointer moves
  over the UI. Use `gui::fill_width(ui)` for full-width widgets. The headless test
  `gui::tests::pointer_over_ui_never_panics` sweeps the pointer across English, Arabic and Japanese on both
  tabs; it must keep passing.
- **No network in tests.** Unit tests must not contact real websites; use local fixtures or loopback servers.
- **Keep the binary self-contained.** Locale catalogs and icons are embedded at compile time
  (`include_str!`, `include_bytes!`); do not add runtime file lookups for them.
- **Brand palette.** `#171923` navy, `#4285F4` blue, `#00D2FF` cyan live in `src/themes.rs` as
  `BRAND_NAVY`, `BRAND_BLUE`, `BRAND_CYAN`. E-Ink Paper and E-Ink Night stay strictly grayscale
  (`themes::tests::brand_palette_is_used` checks both).

## Development workflow

You need Rust 1.88 or newer (see [BUILD.md](BUILD.md) for platform details).

```bash
cargo fmt --all                 # format before committing (CI runs cargo fmt --check)
cargo test                      # unit tests, including the headless egui sweep
cargo run -- --check-locales    # locale catalog parity
scripts/check.sh                # all of the above in one go
cargo clippy --all-targets      # lints (warnings are not fatal, but avoid adding new ones)
```

To try the window: `cargo run` (no arguments) or `cargo run -- --gui`. To try a download, use a page you are
allowed to download; `https://example.com/` is fine for argument-parsing checks.

On Windows, `scanx.exe` is a GUI-subsystem executable: double-clicking it opens only the window; with
arguments (`cargo run -- --help`) it attaches the console of the shell you started it from.

### Where things live

| Area | Files |
| --- | --- |
| Entry point, Windows console shim | `src/main.rs`, `src/win.rs` |
| Command line (arguments, help, banner, console output) | `src/cli.rs` |
| Engine: download, resume, validation, rotation, E-Ink, CBZ/PDF | `src/core.rs`, `src/html.rs`, `src/pdf.rs` |
| Desktop window | `src/gui.rs`, `src/gui/form.rs`, `src/gui/reader.rs`, `src/gui/fonts.rs` |
| Languages, Arabic shaping, parity check | `src/i18n.rs`, `locales/*.json` |
| Colors | `src/themes.rs` |
| Windows icon/version resource | `build.rs`, `assets/brand/scanx.ico` |
| Installers and bundles | `packaging/`, `.github/workflows/release.yml` |
| Python launchers | `python/` |
| Source archive | `scripts/make-source-zip.py` |

## Common changes

### Changing or adding a UI string

1. Add or edit the key in `locales/en.json`.
2. Add the same key to `fr`, `es`, `de`, `ar` and `ja`, keeping placeholders such as `{error}` or `{count}`
   identical.
3. Use `t.tr("your.key")` (or `t.trf` with parameters) in the code.
4. Run `cargo run -- --check-locales` and `cargo test`.

### Changing the window

`ScanxApp::ui(&self, ctx)` is the whole frame body and takes no eframe types, which is what lets the headless
test drive it. After a layout change, extend `pointer_over_ui_never_panics` (or add a new headless test) if
you add interactive areas. Remember `gui::fill_width(ui)`.

### Changing packaging or the release workflow

- NSIS script: `packaging/windows/ScanX.nsi` (needs `makensis` 3.08+; available for Windows, Linux and macOS,
  so it can be tested locally on any platform — see [packaging/README.md](packaging/README.md)).
- macOS: `packaging/macos/Info.plist` and `packaging/macos/build-dmg.sh` (run on macOS).
- Linux: `packaging/linux/build-appimage.sh`, `scanx.desktop`, `install.sh` (can be run on Linux after
  `cargo build --release`).
- Release pipeline: `.github/workflows/release.yml`. Keep the asset names stable — the README download
  buttons link to `ScanX-Setup.exe`, `ScanX.dmg`, `ScanX-x86_64.AppImage`, `ScanX-portable.exe`,
  `ScanX-linux-x86_64.tar.gz` and `SHA256SUMS.txt` under `releases/latest/download/`.
- Test workflow changes with **Actions → Release → Run workflow** with *draft* ticked before tagging.

### Artwork

`assets/brand/` holds `scanx-lockup.png` (556×191), `scanx-icon.png` (512×512 RGBA, used by the window),
`scanx.ico` (16–256 px) and `scanx.icns` (16–512 px). Keep the three icon files in sync when the icon
changes, and update [assets/brand/README.md](assets/brand/README.md) if files are added.

## Pull requests

- Keep a pull request focused on one change; describe what changed, why, and how you verified it (commands
  run, OS, what was checked in the window).
- UI changes: say what you saw, or mark mock-ups as mock-ups.
- Packaging changes: say which platform you ran the script on and which you could not.
- By contributing, you agree that your contribution is licensed under the MIT License (see [LICENSE](LICENSE)).

## Code of conduct

Be respectful and constructive. Harassment, personal attacks and discriminatory language are not tolerated.
Critique code and ideas, not people; assume good faith, especially with translations and with contributors
whose first language is not yours.
