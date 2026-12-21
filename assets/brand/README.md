# ScanX brand assets

Cropped from the ScanX logo sheet (navy `#171923`, blue `#4285F4`, cyan `#00D2FF`, white `#FFFFFF`).

| File | Format | Contents | Used by |
| --- | --- | --- | --- |
| `scanx-lockup.png` | PNG, 556×191, light background | Horizontal lockup: app icon + "ScanX" wordmark + tagline | Top of the main `README.md` |
| `scanx-icon.png` | PNG, 512×512, RGBA, transparent corners | App icon master | Rust window and taskbar icon (`include_bytes!` in `src/gui.rs`); AppImage icon; generic desktop use |
| `scanx.ico` | Windows icon, 16 / 24 / 32 / 48 / 64 / 128 / 256 px | App icon in every Windows size | Embedded into `ScanX.exe` by `build.rs`; NSIS installer wizard and uninstaller (`packaging/windows/ScanX.nsi`); Python launcher shortcuts (`pyinstaller --icon`) |
| `scanx.icns` | macOS icon, 16 / 32 / 64 / 128 / 256 / 512 px (1× and 2×) | App icon in every macOS size | `ScanX.app/Contents/Resources/AppIcon.icns` via `packaging/macos/build-dmg.sh` |

The text files (locale catalogs, documentation, installer script) stay outside this folder, so the brand
image paths are the same in the repository and in the release scripts.

## Rust and the desktop bundles

- `src/gui.rs` embeds `scanx-icon.png` at compile time and passes it to `egui::ViewportBuilder::with_icon`,
  which sets the window and taskbar icon on Windows, Linux and macOS.
- `build.rs` embeds `scanx.ico` and the version information into `ScanX.exe` on Windows targets, so Explorer,
  shortcuts, the taskbar and *Properties → Details* show the ScanX icon and name.
- `packaging/windows/ScanX.nsi` uses `scanx.ico` for the wizard and the uninstaller; the shortcuts point at
  `ScanX.exe`, whose embedded icon (from `build.rs`) Explorer and the taskbar display.
- `packaging/macos/build-dmg.sh` copies `scanx.icns` into the app bundle as `AppIcon.icns`.
- `packaging/linux/build-appimage.sh` installs `scanx-icon.png` as `scanx.png` (and the hicolor theme icon).

## Python launchers

`python/ScanX.pyw` and `python/scanx.py` start the ScanX executable; they have no UI of their own. A desktop
shortcut to `ScanX.pyw` can use `scanx.ico` (*Properties → Change Icon*), and a frozen launcher built with
PyInstaller takes the icon directly: `pyinstaller --icon assets/brand/scanx.ico ScanX.pyw` on Windows,
`--icon assets/brand/scanx.icns` on macOS.

## Palette

| Color | Hex | Role |
| --- | --- | --- |
| Navy | `#171923` | Dark theme background, Light theme text, README badges |
| Blue | `#4285F4` | Accent (buttons, links, selection), README download button |
| Cyan | `#00D2FF` | Highlight (activity log in the Dark theme), README accents |
| White | `#FFFFFF` | Icon foreground, text on blue and navy |
