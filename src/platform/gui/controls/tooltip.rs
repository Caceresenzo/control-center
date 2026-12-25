use std::cell::RefCell;

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, WS_EX_TOPMOST, WS_POPUP};

use super::Control;
use crate::platform::gui::Window;
use crate::platform::wide;

/// Lengths in 1/96 inch.
const MAXIMUM_WIDTH: i32 = 600;
const DISTANCE: i32 = 18;

/// Tooltip placed near the mouse. Destroyed along with its owner.
pub struct Tooltip {
    window: Window,
    owner: Window,
    /// Text on screen, if any.
    shown: RefCell<Option<String>>,
}

impl Tooltip {
    pub fn new(owner: Window) -> Self {
        let style = WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP;
        let window = Window::create(WS_EX_TOPMOST, "tooltips_class32", "", style, 0, Some(owner), 0);
        let tooltip = Self { window, owner, shown: RefCell::default() };
        tooltip.send(TTM_ADDTOOLW, 0, "");
        tooltip
    }

    /// Shows `text` near the mouse. Lines are separated by `\n`.
    ///
    /// Does nothing if this text is already shown. Not only to save work: moving a window near the
    /// mouse makes Windows send another WM_MOUSEMOVE, which would lead back here endlessly.
    pub fn show(&self, text: &str) {
        if !self.remember(text) {
            return;
        }
        unsafe { self.window.send(TTM_SETMAXTIPWIDTH, 0, self.owner.scale(MAXIMUM_WIDTH) as isize) };
        self.send(TTM_UPDATETIPTEXTW, 0, &text.replace('\n', "\r\n"));
        let distance = self.owner.scale(DISTANCE);
        unsafe {
            let mut mouse = POINT { x: 0, y: 0 };
            GetCursorPos(&mut mouse);
            let position = (mouse.x + distance) as u16 as u32 | ((mouse.y + distance) as u16 as u32) << 16;
            self.window.send(TTM_TRACKPOSITION, 0, position as isize);
        }
        self.send(TTM_TRACKACTIVATE, 1, "");
    }

    /// Returns whether `text` differs from what is on screen.
    fn remember(&self, text: &str) -> bool {
        let is_new = self.shown.borrow().as_deref() != Some(text);
        if is_new {
            self.shown.replace(Some(text.into()));
        }
        is_new
    }

    pub fn hide(&self) {
        if self.shown.take().is_some() {
            self.send(TTM_TRACKACTIVATE, 0, "");
        }
    }

    fn send(&self, message: u32, wparam: usize, text: &str) {
        let mut text = wide(text);
        unsafe {
            let mut info: TTTOOLINFOW = std::mem::zeroed();
            info.cbSize = size_of::<TTTOOLINFOW>() as u32;
            info.uFlags = TTF_IDISHWND | TTF_TRACK | TTF_ABSOLUTE | TTF_TRANSPARENT;
            info.hwnd = self.owner.0;
            info.uId = self.owner.0 as usize;
            info.lpszText = text.as_mut_ptr();
            self.window.send(message, wparam, &raw const info as isize);
        }
    }
}

impl Control for Tooltip {
    fn window(&self) -> Window {
        self.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_text_updates_the_window() {
        let nowhere = Window(std::ptr::null_mut());
        let tooltip = Tooltip { window: nowhere, owner: nowhere, shown: RefCell::default() };
        assert!(tooltip.remember("a"));
        assert!((0..1000).all(|_| !tooltip.remember("a")));
        assert!(tooltip.remember("b"));
        tooltip.hide();
        assert!(tooltip.remember("b"));
    }
}
