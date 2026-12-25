//! Native controls. Most tell their parent about clicks and changes with `Event::Command`.

mod button;
mod label;
mod list_view;
mod slider;
mod text_area;
mod text_box;
mod tooltip;
mod tree;

use windows_sys::Win32::UI::Controls::{InitCommonControlsEx, INITCOMMONCONTROLSEX, INITCOMMONCONTROLSEX_ICC};

pub use button::{Button, Toggle};
pub use label::Label;
pub use list_view::{Column, ListEvent, ListKey, ListSource, ListView};
pub use slider::Slider;
pub use text_area::TextArea;
pub use text_box::TextBox;
pub use tooltip::Tooltip;
pub use tree::Tree;

use super::appearance::{self, Style};
use super::{Area, Font, Window};

/// What windows do with all of their controls.
pub trait Control {
    fn window(&self) -> Window;

    fn place(&self, area: Area) {
        self.window().place(area);
    }

    fn set_visible(&self, visible: bool) {
        self.window().set_visible(visible);
    }

    /// To call again when the window moves to a screen with another resolution. Keep the font.
    fn set_font(&self, font: &Font) {
        self.window().set_font(font);
    }

    /// To call again when the theme changes.
    fn apply_theme(&self) {
        appearance::apply_to_control(self.window(), Style::Default);
    }
}

/// Some controls must be loaded before creating the first one.
fn load(classes: INITCOMMONCONTROLSEX_ICC) {
    let classes = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: classes };
    unsafe { InitCommonControlsEx(&classes) };
}
