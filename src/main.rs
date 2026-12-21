//! ScanX — universal downloader and reader for manga, comics, webtoons,
//! graphic novels and BD (bande dessinée).
//!
//! One binary with two interfaces sharing the same engine (`core`):
//! the localized command line (`cli`) and the native desktop window (`gui`).
//!
//! On Windows the crate is built as a GUI application, so double-clicking
//! `ScanX.exe` opens only the window and no console flashes up. When arguments
//! are given (`ScanX.exe --help`, `ScanX.exe URL ...`) `win::init` attaches the
//! console of the calling shell so the command line keeps working.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli;
mod core;
mod gui;
mod html;
mod i18n;
mod pdf;
mod settings;
mod themes;
mod update;
#[cfg(windows)]
mod win;

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    // No arguments: pure GUI, no console needed. With arguments: borrow the
    // parent shell's console (or keep redirected handles).
    #[cfg(windows)]
    win::init(!args.is_empty());
    let code = if args.is_empty() {
        gui::launch(None)
    } else {
        cli::main(args)
    };
    std::process::exit(code);
}
