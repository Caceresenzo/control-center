use windows_sys::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::Control;
use crate::platform::gui::Window;

pub struct Button(Window);

impl Button {
    pub fn new(parent: Window, id: u16, label: &str) -> Self {
        Self(Window::control(parent, "BUTTON", label, WS_TABSTOP | BS_PUSHBUTTON as u32, id))
    }

    pub fn set_text(&self, text: &str) {
        self.0.set_text(text);
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.0.set_enabled(enabled);
    }
}

impl Control for Button {
    fn window(&self) -> Window {
        self.0
    }
}

/// Button that stays pressed.
pub struct Toggle(Window);

impl Toggle {
    pub fn new(parent: Window, id: u16, label: &str) -> Self {
        let style = WS_TABSTOP | (BS_AUTOCHECKBOX | BS_PUSHLIKE) as u32;
        Self(Window::control(parent, "BUTTON", label, style, id))
    }

    pub fn set_checked(&self, checked: bool) {
        let state = if checked { BST_CHECKED } else { BST_UNCHECKED };
        unsafe { self.0.send(BM_SETCHECK, state as usize, 0) };
    }

    pub fn is_checked(&self) -> bool {
        unsafe { self.0.send(BM_GETCHECK, 0, 0) == BST_CHECKED as isize }
    }
}

impl Control for Toggle {
    fn window(&self) -> Window {
        self.0
    }
}
