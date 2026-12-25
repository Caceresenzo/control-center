//! Waiting for events.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::Window;

pub(super) const WM_WAKE: u32 = WM_APP + 1;

/// `Event::Command` sent by these keys during `run_modal`.
pub const ENTER: u16 = IDOK as u16;
pub const ESCAPE: u16 = IDCANCEL as u16;

/// Sends events to the windows of this thread until `quit`.
pub fn run() {
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

pub fn quit() {
    unsafe { PostQuitMessage(0) };
}

/// Shows a window and sends events until `is_done`, with `owner`, if any, disabled.
pub fn run_modal(window: Window, owner: Option<Window>, is_done: impl Fn() -> bool) {
    unsafe {
        let focus = GetFocus();
        if let Some(owner) = owner {
            owner.set_enabled(false);
        }
        window.activate();
        if IsChild(window.0, focus) != 0 {
            SetFocus(focus);
        }
        let mut message: MSG = std::mem::zeroed();
        while !is_done() {
            if GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) <= 0 {
                // The app is quitting: let the main loop know as well.
                PostQuitMessage(message.wParam as i32);
                break;
            }
            if IsDialogMessageW(window.0, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        // Before closing, or another program would be activated.
        if let Some(owner) = owner {
            owner.set_enabled(true);
        }
    }
}

/// Sends `Event::Woken` to a window from any thread.
#[derive(Clone)]
pub struct Waker {
    /// An integer, as pointers cannot change thread.
    window: usize,
}

impl Waker {
    pub(super) fn new(window: Window) -> Self {
        Self { window: window.0 as usize }
    }

    pub fn wake(&self) {
        unsafe { PostMessageW(self.window as HWND, WM_WAKE, 0, 0) };
    }
}
