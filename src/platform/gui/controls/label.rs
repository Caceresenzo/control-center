use windows_sys::Win32::System::SystemServices::{SS_NOPREFIX, SS_RIGHT};

use super::Control;
use crate::platform::gui::Window;

/// Text, on several lines if needed.
pub struct Label(Window);

impl Label {
    pub fn new(parent: Window, text: &str) -> Self {
        Self(Window::control(parent, "STATIC", text, SS_NOPREFIX, 0))
    }

    pub fn right_aligned(parent: Window, text: &str) -> Self {
        Self(Window::control(parent, "STATIC", text, SS_NOPREFIX | SS_RIGHT, 0))
    }

    pub fn set_text(&self, text: &str) {
        self.0.set_text(text);
    }
}

impl Control for Label {
    fn window(&self) -> Window {
        self.0
    }
}
