use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::Control;
use crate::platform::gui::Window;

/// Text field with several lines.
pub struct TextArea(Window);

impl TextArea {
    pub fn new(parent: Window, id: u16, lines: &[String]) -> Self {
        let style = (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32;
        let style = WS_TABSTOP | WS_BORDER | WS_VSCROLL | style;
        Self(Window::control(parent, "EDIT", &join(lines), style, id))
    }

    /// Text that can only be selected and copied.
    pub fn read_only(parent: Window, text: &str) -> Self {
        let style = WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32;
        Self(Window::control(parent, "EDIT", &text.replace('\n', "\r\n"), style, 0))
    }

    pub fn set_lines(&self, lines: &[String]) {
        self.0.set_text(&join(lines));
    }

    /// The lines, without blank ones.
    pub fn lines(&self) -> Vec<String> {
        self.0.text().lines().map(str::trim).filter(|line| !line.is_empty()).map(String::from).collect()
    }
}

fn join(lines: &[String]) -> String {
    lines.join("\r\n")
}

impl Control for TextArea {
    fn window(&self) -> Window {
        self.0
    }
}
