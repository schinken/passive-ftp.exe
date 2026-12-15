//! Windows shell, console mode and OEM script encoding.

use std::env;
use std::os::windows::process::CommandExt;
use std::process::Command;

pub fn shell(line: &str) {
    let line = line.trim();
    let mut command = Command::new(env::var("COMSPEC").unwrap_or("cmd.exe".into()));
    if !line.is_empty() {
        // raw_arg: cmd.exe parses its command line itself, so pass it through as typed.
        command.raw_arg(format!("/C {line}"));
    }
    command.status().ok();
}

pub fn set_console_echo(on: bool) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(id: u32) -> isize;
        fn GetConsoleMode(handle: isize, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: isize, mode: u32) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const ENABLE_ECHO_INPUT: u32 = 4;
    // SAFETY: plain Win32 calls with a handle we just got and a valid pointer to a local u32.
    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleMode(
                handle,
                if on {
                    mode | ENABLE_ECHO_INPUT
                } else {
                    mode & !ENABLE_ECHO_INPUT
                },
            );
        }
    }
}

/// Decodes a non-UTF-8 script line with the OEM code page,
/// which is what `echo ... >> script.txt` in cmd.exe writes.
#[must_use]
pub fn decode_oem(bytes: &[u8]) -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            cp: u32,
            flags: u32,
            s: *const u8,
            len: i32,
            w: *mut u16,
            wn: i32,
        ) -> i32;
    }
    const CP_OEMCP: u32 = 1;
    let mut wide = vec![0u16; bytes.len()];
    // SAFETY: both pointers are valid for the lengths passed, and a code page never yields
    // more UTF-16 units than input bytes, so `w` is large enough.
    let len = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if len <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    String::from_utf16_lossy(&wide[..len as usize])
}
