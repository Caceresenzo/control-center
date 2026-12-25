//! Message boxes, as those of Windows have no dark mode. They block while events keep being
//! handled: never open one while borrowing shared state, nor from a `Feature` method.

use std::cell::Cell;
use std::rc::Rc;

use super::{Button, Control, Event, Font, Frame, Handler, Label, Window};
use crate::platform::gui::{run_modal, ENTER, ESCAPE};

/// Not `ENTER`, which is sent whatever the focused button.
const ACCEPT: u16 = 100;
const DISMISS: u16 = ESCAPE;

/// Lengths in 1/96 inch.
const TEXT_WIDTH: i32 = 380;
const MARGIN: i32 = 20;
const BUTTON_WIDTH: i32 = 90;
const BUTTON_HEIGHT: i32 = 26;
const BUTTON_GAP: i32 = 10;

struct State {
    window: Window,
    text: Label,
    /// From left to right.
    buttons: Vec<(u16, Button)>,
    /// Set once the user answers.
    answer: Cell<Option<bool>>,
}

/// Asks the user to confirm an action.
pub fn confirm(owner: Option<Window>, question: &str) -> bool {
    show(owner, question, &[(ACCEPT, "OK"), (DISMISS, "Cancel")])
}

pub fn error(owner: Window, text: &str) {
    show(Some(owner), text, &[(DISMISS, "Close")]);
}

/// The last button has the focus, so that Enter is harmless.
fn show(owner: Option<Window>, text: &str, buttons: &[(u16, &str)]) -> bool {
    let window = Window::top_level("Control Center", Frame::Dialog, owner);
    let state = Rc::new(State {
        window,
        text: Label::new(window, text),
        buttons: buttons.iter().map(|&(id, label)| (id, Button::new(window, id, label))).collect(),
        answer: Cell::new(None),
    });
    window.attach(state.clone());

    let font = Font::for_window(window);
    state.text.set_font(&font);
    for (_, button) in &state.buttons {
        button.set_font(&font);
        button.apply_theme();
    }
    let text_height = font.measure_height(text, window.scale(TEXT_WIDTH));
    let height = text_height + window.scale(3 * MARGIN + BUTTON_HEIGHT);
    let (width, height) = window.with_frame(window.scale(TEXT_WIDTH + 2 * MARGIN), height);
    // Triggers the layout.
    window.place_centered(width, height);
    window.apply_theme();

    if let Some((_, last)) = state.buttons.last() {
        last.window().focus();
    }
    run_modal(window, owner, || state.answer.get().is_some());
    window.destroy();
    state.answer.get().unwrap_or(false)
}

impl State {
    fn layout(&self) {
        let (text, mut footer) = self.window.area().inset(MARGIN).split_bottom(BUTTON_HEIGHT, MARGIN);
        self.text.place(text);
        for (_, button) in self.buttons.iter().rev() {
            let (rest, area) = footer.split_right(BUTTON_WIDTH, BUTTON_GAP);
            button.place(area);
            footer = rest;
        }
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Resized => self.layout(),
            Event::Command(ACCEPT) => self.answer.set(Some(true)),
            Event::Command(DISMISS) => self.answer.set(Some(false)),
            Event::Command(ENTER) => {
                let focused = self.buttons.iter().find(|(_, button)| button.window().has_focus());
                self.answer.set(Some(focused.is_some_and(|(id, _)| *id == ACCEPT)));
            }
            _ => {}
        }
    }

    fn close(&self, _window: Window) {
        self.answer.set(Some(false));
    }
}
