//! Everything that calls Windows, behind safe functions and types.
//!
//! This is the only module where the compiler accepts `unsafe` code. Nothing from `windows-sys`
//! appears in what it offers, and it knows nothing about the app.

pub mod clevo;
pub mod clock;
pub mod gamma;
pub mod gpu;
pub mod gui;
mod handle;
pub mod memory;
pub mod memory_lists;
pub mod network;
pub mod power;
pub mod privilege;
pub mod process;
pub mod programs;
pub mod registry;
pub mod services;
pub mod shell;

/// NUL-terminated UTF-16, as expected by the `*W` functions.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Reads a NUL-terminated string.
///
/// # Safety
/// `text` must point to one.
unsafe fn from_wide(text: *const u16) -> String {
    let length = (0..).take_while(|&index| *text.add(index) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
}

/// Copies `text` into a fixed-size field, truncating it and keeping it NUL-terminated.
fn copy_wide(target: &mut [u16], text: &str) {
    let capacity = target.len() - 1;
    let mut length = 0;
    for (slot, unit) in target[..capacity].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
        length += 1;
    }
    target[length] = 0;
}

/// Message for the calling thread's last Win32 error.
fn last_error(action: &str) -> String {
    format!("{action}: {}", std::io::Error::last_os_error())
}
