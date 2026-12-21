# Release checklist

For maintainers. Tick every box before and after pushing a release tag. See
[BUILD.md](BUILD.md) for the commands and [packaging/README.md](packaging/README.md) for what each script
produces.

## 1. Before tagging

- [ ] `version` in `Cargo.toml` is the version to release (for example `1.1.0`).
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --all-targets` has no new warnings.
- [ ] `cargo test` passes (including `gui::tests::pointer_over_ui_never_panics`,
      `gui::tests::window_icon_is_embedded`, `themes::tests::brand_palette_is_used`).
- [ ] `cargo run -- --check-locales` reports `locales: ok (6 languages, keys and placeholders match)`.
- [ ] `scripts/check.sh` passes.
- [ ] All six locale catalogs have identical keys and placeholders; any new or changed English string has a
      translation (or is flagged in the pull request for a native-speaker pass).
- [ ] README download links and asset names still match what the release workflow publishes:
      `ScanX-Setup.exe`, `ScanX-portable.exe`, `ScanX.dmg`, `ScanX-x86_64.AppImage`,
      `ScanX-linux-x86_64.tar.gz`, `SHA256SUMS.txt`.
- [ ] `python/scanx_launcher.py`, `python/scanx.py` and `python/ScanX.pyw` compile
      (`python3 -m py_compile python/scanx_launcher.py python/scanx.py python/ScanX.pyw`).
- [ ] `python3 scripts/make-source-zip.py` rebuilds `ScanX.zip` cleanly (no `target/`, `dist/`, `uploads/`,
      `AGENTS.md`, `Cargo.lock`; SHA-256 reported).
- [ ] The working tree is clean (`git status`) and `main` is up to date.

## 2. Tag and let the workflow build

- [ ] `git tag vX.Y.Z && git push origin vX.Y.Z` (or **Actions → Release → Run workflow** with *draft*
      ticked to try a build first).
- [ ] `version` job resolved the expected version, numeric version and pre-release flag.
- [ ] `windows` job: `scanx.exe --check-locales` and `--version` smoke tests passed; `makensis` built
      `dist\ScanX-Setup.exe`; `ScanX-portable.exe` staged.
- [ ] `macos` job: universal binary reported both `arm64` and `x86_64`; `ScanX.dmg` built.
- [ ] `linux` job: AppImage smoke test (`--appimage-extract-and-run --check-locales`) passed; tarball built.
- [ ] `publish` job: the GitHub Release exists for the tag, is not a draft, has generated release notes and
      carries the six assets (`ScanX-Setup.exe`, `ScanX-portable.exe`, `ScanX.dmg`,
      `ScanX-x86_64.AppImage`, `ScanX-linux-x86_64.tar.gz`, `SHA256SUMS.txt`).

## 3. Verify the published release by hand

- [ ] `https://github.com/hyperdel/ScanX/releases/latest` opens the new release.
- [ ] The README download buttons resolve (they point at `releases/latest/download/<asset>`).
- [ ] `SHA256SUMS.txt` matches the downloaded files (`certutil -hashfile` / `shasum -a 256` /
      `sha256sum`).
- [ ] **Windows:** run `ScanX-Setup.exe` on a clean Windows 10/11 machine or VM.
  - [ ] SmartScreen: *More info → Run anyway* works; installer completes without administrator rights.
  - [ ] Start Menu and desktop shortcuts exist and show the ScanX icon; `ScanX.exe` shows the icon in
        Explorer and in *Properties → Details* shows the product name and version.
  - [ ] Double-clicking the desktop shortcut opens only the ScanX window — no console window flashes, the
        taskbar shows the ScanX icon.
  - [ ] `ScanX.exe --help` and `ScanX.exe --check-locales` print in cmd / PowerShell.
  - [ ] A test download (a page you are allowed to download) completes as CBZ and opens in the reader.
  - [ ] Uninstall removes the program, shortcuts and Start Menu entries.
- [ ] **Windows portable:** `ScanX-portable.exe` opens the window on double-click.
- [ ] **macOS:** open `ScanX.dmg`, drag to *Applications*, right-click → Open; the Dock icon is the ScanX
      icon; a download works; `/Applications/ScanX.app/Contents/MacOS/ScanX --help` prints.
- [ ] **Linux:** `chmod +x ScanX-x86_64.AppImage`, double-click or run it; the window and menu icon are
      correct; a download works; `--appimage-extract-and-run --help` prints. From the tarball:
      `./install.sh` creates `~/.local/bin/ScanX` and a menu entry.
- [ ] A window check in Arabic (RTL layout) and one other language shows translated labels.

## 4. After the release

- [ ] Update `checklist.md` or `BUILD.md` if anything differed from this list.
- [ ] Check the repository *About* panel: description, website, and the 20 topics
      (`manga`, `comics`, `webtoons`, `graphic-novels`, `bande-dessinee`, `comic-downloader`,
      `manga-downloader`, `downloader`, `cbz`, `pdf`, `reader`, `comic-reader`, `manga-reader`, `rust`,
      `egui`, `desktop-app`, `cli`, `localization`, `e-ink`).
- [ ] Confirm the README badges (release, downloads, CI, license) render the new values.
