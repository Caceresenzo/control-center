use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_NOTIFY};
use windows_sys::Win32::UI::Controls::{EM_REPLACESEL, EM_SETCUEBANNER, EM_SETMARGINS, EM_UNDO};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::Control;
use crate::platform::gui::appearance::{self, Style};
use crate::platform::gui::event::show_cursor;
use crate::platform::gui::{Cursor, Font, Rect, Window};
use crate::platform::wide;

/// Width of the clear button, in 1/96 inch.
const CLEAR_WIDTH: i32 = 20;

/// Single-line text field with a button to empty it, as does Escape.
pub struct TextBox(Window);

impl TextBox {
    /// `hint` is shown while the field is empty.
    pub fn new(parent: Window, id: u16, hint: &str) -> Self {
        let style = WS_TABSTOP | WS_BORDER | WS_CLIPCHILDREN | ES_AUTOHSCROLL as u32;
        let edit = Window::control(parent, "EDIT", "", style, id);
        // Hidden until there is something to clear.
        let style = WS_CHILD | SS_NOTIFY | SS_CENTER | SS_CENTERIMAGE;
        Window::create(0, "STATIC", "\u{2715}", style, 0, Some(edit), 0);
        unsafe {
            edit.send(EM_SETCUEBANNER, 1, wide(hint).as_ptr() as isize);
            SetWindowSubclass(edit.0, Some(edit_proc), 0, 0);
        }
        Self(edit)
    }

    pub fn text(&self) -> String {
        self.0.text()
    }
}

impl Control for TextBox {
    fn window(&self) -> Window {
        self.0
    }

    fn set_font(&self, font: &Font) {
        self.0.set_font(font);
        clear_button(self.0).set_font(font);
        // Changing the font resets the margins.
        let margin = self.0.scale(CLEAR_WIDTH) as isize;
        unsafe { self.0.send(EM_SETMARGINS, EC_RIGHTMARGIN as usize, margin << 16) };
    }

    fn apply_theme(&self) {
        appearance::apply_to_control(self.0, Style::TextBox);
    }
}

fn clear_button(edit: Window) -> Window {
    Window(unsafe { GetWindow(edit.0, GW_CHILD) })
}

/// Adds the clear button to a standard edit control.
unsafe extern "system" fn edit_proc(
    edit: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let window = Window(edit);
    let is_escape = wparam == VK_ESCAPE as usize;
    match message {
        WM_COMMAND if (wparam >> 16) as u32 == STN_CLICKED => return clear(window),
        WM_KEYDOWN if is_escape => return clear(window),
        // Would beep.
        WM_CHAR if is_escape => return 0,
        WM_CTLCOLORSTATIC => return appearance::control_colors(wparam as HDC),
        // Over the button rather than the text.
        WM_SETCURSOR if wparam as HWND != edit => {
            show_cursor(Cursor::Arrow);
            return 1;
        }
        _ => {}
    }
    let result = DefSubclassProc(edit, message, wparam, lparam);
    match message {
        WM_SIZE => {
            let bounds = window.bounds();
            let place = Rect { left: bounds.right - window.scale(CLEAR_WIDTH), ..bounds };
            clear_button(window).set_position(place, 0);
        }
        WM_CHAR | WM_KEYDOWN | WM_SETTEXT | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO | EM_UNDO | EM_REPLACESEL => {
            clear_button(window).set_visible(GetWindowTextLengthW(edit) > 0);
        }
        _ => {}
    }
    result
}

fn clear(edit: Window) -> LRESULT {
    edit.set_text("");
    edit.focus();
    0
}
