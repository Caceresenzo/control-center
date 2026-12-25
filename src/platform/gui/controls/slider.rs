use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_USER, WS_TABSTOP};

use super::Control;
use crate::platform::gui::Window;

/// Missing from windows-sys.
const TBM_GETPOS: u32 = WM_USER;

/// Slider with a fixed number of steps.
pub struct Slider(Window);

impl Slider {
    pub fn new(parent: Window, id: u16, steps: usize, position: usize) -> Self {
        super::load(ICC_BAR_CLASSES);
        let slider = Self(Window::control(parent, "msctls_trackbar32", "", WS_TABSTOP | TBS_AUTOTICKS, id));
        unsafe {
            slider.0.send(TBM_SETRANGEMAX, 0, steps as isize - 1);
            slider.0.send(TBM_SETPAGESIZE, 0, 1);
        }
        slider.set_position(position);
        slider
    }

    pub fn set_position(&self, position: usize) {
        unsafe { self.0.send(TBM_SETPOS, 1, position as isize) };
    }

    pub fn position(&self) -> usize {
        unsafe { self.0.send(TBM_GETPOS, 0, 0) as usize }
    }
}

impl Control for Slider {
    fn window(&self) -> Window {
        self.0
    }
}
