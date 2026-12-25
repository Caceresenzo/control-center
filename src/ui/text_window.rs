//! Window showing text that can be selected and copied.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Control, Event, Font, Frame, Handler, TextArea, Window};

/// In 1/96 inch.
const SIZE: (i32, i32) = (700, 300);

struct State {
    window: Window,
    text: TextArea,
    font: RefCell<Font>,
}

/// Opens an independent window, closed by the user or along with `owner`.
pub fn open(owner: Window, title: &str, text: &str) {
    let window = Window::top_level(title, Frame::Resizable, Some(owner));
    let (text, font) = (TextArea::read_only(window, text), RefCell::new(Font::for_window(window)));
    let state = Rc::new(State { window, text, font });
    window.attach(state.clone());
    state.text.set_font(&state.font.borrow());
    state.apply_theme();
    window.resize(window.scale(SIZE.0), window.scale(SIZE.1));
    window.activate();
}

impl State {
    fn apply_theme(&self) {
        self.text.apply_theme();
        self.window.apply_theme();
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Resized => self.text.place(self.window.area()),
            Event::ThemeChanged => self.apply_theme(),
            Event::DpiChanged => {
                let font = Font::for_window(self.window);
                self.text.set_font(&font);
                self.font.replace(font);
            }
            _ => {}
        }
    }
}
