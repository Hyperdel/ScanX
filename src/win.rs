//! Console handling for the Windows GUI-subsystem executable.
//!
//! `main.rs` builds ScanX as a Windows GUI application
//! (`windows_subsystem = "windows"`) so double-clicking `ScanX.exe` opens only
//! the window. A GUI-subsystem process gets no console of its own, so when
//! ScanX is started with command-line arguments (`ScanX.exe --help`,
//! `ScanX.exe URL ...`) this module attaches the console of the shell it was
//! launched from; help, logs and progress then appear in that shell.
//!
//! Without a parent console — a plain double-click, or a shortcut — standard
//! output and error are pointed at `NUL` so `println!` / `eprintln!` can never
//! fail on an invalid handle. Standard handles that are already valid (for
//! example `ScanX.exe --help > out.txt`) are kept untouched.

#![cfg(windows)]

use std::ffi::c_void;
use std::ptr;

type Handle = *mut c_void;
type Bool = i32;

const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
const STD_INPUT_HANDLE: u32 = -10i32 as u32;
const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
const STD_ERROR_HANDLE: u32 = -12i32 as u32;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;
const OPEN_EXISTING: u32 = 3;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
/// `ENABLE_VIRTUAL_TERMINAL_PROCESSING`: lets the CLI's ANSI colors work in
/// the classic Windows console, not only in Windows Terminal.
const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(process_id: u32) -> Bool;
    fn GetStdHandle(std_handle: u32) -> Handle;
    fn SetStdHandle(std_handle: u32, handle: Handle) -> Bool;
    fn GetConsoleMode(console: Handle, mode: *mut u32) -> Bool;
    fn SetConsoleMode(console: Handle, mode: u32) -> Bool;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
}

fn open_device(device: &str, access: u32) -> Option<Handle> {
    let name: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null_mut(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(handle)
    }
}

/// Point `which` at `device` unless the process already received a usable
/// standard handle (an inherited console, or a redirection to a file or pipe).
fn ensure(which: u32, device: &str, access: u32) {
    let current = unsafe { GetStdHandle(which) };
    if !current.is_null() && current != INVALID_HANDLE_VALUE {
        return;
    }
    if let Some(handle) = open_device(device, access) {
        unsafe {
            SetStdHandle(which, handle);
        }
    }
}

/// Let the console interpret ANSI escape sequences (colors, progress lines).
fn enable_ansi_colors(which: u32) {
    let handle = unsafe { GetStdHandle(which) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return;
    }
    let mut mode: u32 = 0;
    unsafe {
        if GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

/// Give the process usable standard streams.
///
/// `with_console` is true when ScanX was started with arguments: the parent
/// shell's console is attached so the command line behaves as expected.
/// Otherwise the streams are redirected to `NUL`.
pub fn init(with_console: bool) {
    let attached = with_console && unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    if attached {
        ensure(STD_OUTPUT_HANDLE, "CONOUT$", GENERIC_READ | GENERIC_WRITE);
        ensure(STD_ERROR_HANDLE, "CONOUT$", GENERIC_READ | GENERIC_WRITE);
        ensure(STD_INPUT_HANDLE, "CONIN$", GENERIC_READ | GENERIC_WRITE);
        enable_ansi_colors(STD_OUTPUT_HANDLE);
        enable_ansi_colors(STD_ERROR_HANDLE);
    } else {
        ensure(STD_OUTPUT_HANDLE, "NUL", GENERIC_WRITE);
        ensure(STD_ERROR_HANDLE, "NUL", GENERIC_WRITE);
        ensure(STD_INPUT_HANDLE, "NUL", GENERIC_READ);
    }
}
