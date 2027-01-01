//! One setting in the settings window: a label, a control and an explanation.

use std::cell::RefCell;

use super::{Control as Kind, ProgramPreview, Setting, Value};
use crate::ui::{Area, Control, Font, Label, Notification, ProgramList, ProgramTable, Slider, TextArea, Window};

/// Lengths in 1/96 inch.
const LINE_HEIGHT: i32 = 20;
const HELP_HEIGHT: i32 = 52;
const SLIDER_HEIGHT: i32 = 32;
const TEXT_HEIGHT: i32 = 60;
/// When there is a list of programs below.
const PREVIEWED_TEXT_HEIGHT: i32 = 84;
const PREVIEW_HEIGHT: i32 = 96;
const PROGRAMS_HEIGHT: i32 = 240;

enum Input {
    Steps { slider: Slider, labels: Vec<String>, value: Label },
    Lines { text: TextArea, preview: Option<(ProgramList, ProgramPreview)> },
    Programs(ProgramTable),
}

impl Input {
    fn new(window: Window, id: u16, kind: Kind) -> Self {
        match kind {
            Kind::Steps { labels, selected } => Self::Steps {
                slider: Slider::new(window, id, labels.len(), selected),
                value: Label::right_aligned(window, &labels[selected]),
                labels,
            },
            Kind::Lines { lines, preview } => Self::Lines {
                text: TextArea::new(window, id, &lines),
                preview: preview.map(|preview| (ProgramList::new(window, preview.title), preview)),
            },
            Kind::Programs { rows, value_title, value } => {
                Self::Programs(ProgramTable::new(window, id, &rows, value_title, value))
            }
        }
    }

    fn value(&self) -> Value {
        match self {
            Self::Steps { slider, .. } => Value::Step(slider.position()),
            Self::Lines { text, .. } => Value::Lines(text.lines()),
            Self::Programs(table) => Value::Programs(table.rows()),
        }
    }

    fn set(&self, value: &Value) {
        match (self, value) {
            (Self::Steps { slider, .. }, Value::Step(step)) => slider.set_position(*step),
            (Self::Lines { text, .. }, Value::Lines(lines)) => text.set_lines(lines),
            (Self::Programs(table), Value::Programs(rows)) => table.set_rows(rows),
            _ => unreachable!("a control only holds its own kind of value"),
        }
    }
}

pub struct Field {
    key: &'static str,
    label: Label,
    input: Input,
    help: Label,
    /// Value in use, to tell whether there is something to apply or cancel.
    saved: RefCell<Value>,
}

impl Field {
    /// The window receives `Event::Command` with this `id` when the user changes the value.
    pub fn new(window: Window, id: u16, setting: Setting) -> Self {
        let input = Input::new(window, id, setting.control);
        let (label, help) = (Label::new(window, setting.label), Label::new(window, setting.help));
        let saved = RefCell::new(input.value());
        Self { key: setting.key, label, input, help, saved }
    }

    pub fn value(&self) -> (&'static str, Value) {
        (self.key, self.input.value())
    }

    pub fn is_changed(&self) -> bool {
        self.input.value() != *self.saved.borrow()
    }

    /// The current value was saved.
    pub fn accept(&self) {
        self.saved.replace(self.input.value());
    }

    /// Puts the saved value back.
    pub fn restore(&self) {
        let saved = self.saved.borrow().clone();
        self.input.set(&saved);
        self.describe();
    }

    /// Shows what the value means: the name of the selected step, or the programs concerned.
    pub fn describe(&self) {
        match &self.input {
            Input::Steps { slider, labels, value } => value.set_text(&labels[slider.position()]),
            Input::Lines { text, preview: Some((list, preview)) } => list.set_programs(&(preview.find)(&text.lines())),
            Input::Lines { .. } | Input::Programs(_) => {}
        }
    }

    pub fn notify(&self, notification: &Notification) {
        if let Input::Lines { preview: Some((list, _)), .. } = &self.input {
            list.notify(notification);
        }
    }

    fn controls(&self) -> Vec<&dyn Control> {
        let mut controls: Vec<&dyn Control> = vec![&self.label, &self.help];
        match &self.input {
            Input::Steps { slider, value, .. } => controls.extend([slider as &dyn Control, value]),
            Input::Lines { text, preview } => {
                controls.push(text);
                controls.extend(preview.iter().map(|(list, _)| list as &dyn Control));
            }
            Input::Programs(table) => controls.push(table),
        }
        controls
    }

    pub fn set_visible(&self, visible: bool) {
        self.controls().iter().for_each(|control| control.set_visible(visible));
    }

    pub fn set_font(&self, font: &Font) {
        self.controls().iter().for_each(|control| control.set_font(font));
    }

    pub fn apply_theme(&self) {
        self.controls().iter().for_each(|control| control.apply_theme());
    }

    /// Returns what is left of the area.
    pub fn place(&self, area: Area) -> Area {
        let (header, rest) = area.split_top(LINE_HEIGHT, 2);
        let mut label_area = header;
        let rest = match &self.input {
            Input::Steps { slider, value, .. } => {
                let [left, right] = header.columns(0);
                label_area = left;
                value.place(right);
                place_first(slider, rest, SLIDER_HEIGHT, 2)
            }
            Input::Lines { text, preview: None } => place_first(text, rest, TEXT_HEIGHT, 8),
            Input::Lines { text, preview: Some((list, _)) } => {
                let rest = place_first(text, rest, PREVIEWED_TEXT_HEIGHT, 8);
                place_first(list, rest, PREVIEW_HEIGHT, 8)
            }
            Input::Programs(table) => place_first(table, rest, PROGRAMS_HEIGHT, 8),
        };
        self.label.place(label_area);
        place_first(&self.help, rest, HELP_HEIGHT, 10)
    }
}

/// Places a control at the top of an area. Returns what is left under it.
fn place_first(control: &dyn Control, area: Area, height: i32, gap: i32) -> Area {
    let (top, rest) = area.split_top(height, gap);
    control.place(top);
    rest
}
