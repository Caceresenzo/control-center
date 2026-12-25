//! Editable table giving a value to programs, or to every program of a folder.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{
    menu, program_picker, Button, Column, Control, Event, Font, Handler, Node, Table, TableEvent, TableRow, Window,
};

const ADD: u16 = 1;
const REMOVE: u16 = 2;
const VALUE_COLUMN: usize = 2;

/// Lengths in 1/96 inch.
const BUTTON_WIDTH: i32 = 90;
const BUTTON_HEIGHT: i32 = 26;

#[derive(Clone, PartialEq, Debug)]
pub struct ProgramRow {
    /// Path or name of a program or, ending with `\`, part of the path of a folder.
    pub program: String,
    pub value: String,
}

/// What `ProgramRow::value` can be.
#[derive(Clone)]
pub enum RowValue {
    /// One of several names, in a drop-down list. New rows get the default one.
    Option { names: Vec<&'static str>, default: &'static str },
    /// Another program.
    Program,
}

struct State {
    window: Window,
    value: RowValue,
    /// With an identifier that does not change when others are removed.
    rows: RefCell<Vec<(usize, ProgramRow)>>,
    next_key: Cell<usize>,
    table: Table<usize>,
    add: Button,
    remove: Button,
}

/// Sends `Event::Command` to its parent when the user changes it.
pub struct ProgramTable(Rc<State>);

impl ProgramTable {
    pub fn new(parent: Window, id: u16, rows: &[ProgramRow], value_title: &'static str, value: RowValue) -> Self {
        let window = Window::container(parent, id);
        let columns = [("Program", 140), ("Folder", 170), (value_title, 130)];
        let columns = columns.map(|(title, width)| Column { title, width, is_right_aligned: false });
        let state = Rc::new(State {
            window,
            value,
            rows: RefCell::default(),
            next_key: Cell::new(0),
            table: Table::new(window, columns.into()),
            add: Button::new(window, ADD, "Add..."),
            remove: Button::new(window, REMOVE, "Remove"),
        });
        window.attach(state.clone());
        let table = Self(state);
        table.set_rows(rows);
        table
    }

    /// Does not notify the parent.
    pub fn set_rows(&self, rows: &[ProgramRow]) {
        // New identifiers, as these may not be the same programs as before.
        let first = self.0.next_key.get();
        self.0.next_key.set(first + rows.len());
        self.0.rows.replace((first..).zip(rows.iter().cloned()).collect());
        self.0.refresh();
    }

    pub fn rows(&self) -> Vec<ProgramRow> {
        self.0.rows.borrow().iter().map(|(_, row)| row.clone()).collect()
    }
}

impl Control for ProgramTable {
    fn window(&self) -> Window {
        self.0.window
    }

    fn set_font(&self, font: &Font) {
        self.0.controls().iter().for_each(|control| control.set_font(font));
    }

    fn apply_theme(&self) {
        self.0.controls().iter().for_each(|control| control.apply_theme());
    }
}

impl State {
    fn controls(&self) -> [&dyn Control; 3] {
        [&self.table, &self.add, &self.remove]
    }

    fn refresh(&self) {
        let row = |(key, row): &(usize, ProgramRow)| {
            let (name, folder) = describe(&row.program);
            let value = match self.value {
                RowValue::Option { .. } => row.value.clone(),
                RowValue::Program => describe(&row.value).0,
            };
            let value = format!("{value}  \u{25BE}");
            let icon = (!row.program.ends_with('\\')).then(|| row.program.as_str().into());
            TableRow { key: *key, node: Node::Leaf, icon, cells: vec![name, folder, value], heat: Vec::new() }
        };
        let rows = self.rows.borrow().iter().map(row).collect();
        self.table.set_rows(rows);
        self.update_buttons();
    }

    fn update_buttons(&self) {
        self.remove.set_enabled(self.table.selected().is_some());
    }

    fn changed(&self) {
        self.refresh();
        self.window.notify_parent();
    }

    fn choose_program(&self, title: &str) -> Option<String> {
        program_picker::choose(self.window.root(), title)
    }

    fn add_program(&self) {
        let Some(program) = self.choose_program("Add a program") else { return };
        let value = match &self.value {
            RowValue::Option { default, .. } => default.to_string(),
            RowValue::Program => match self.choose_program("Program to end when it opens") {
                Some(value) => value,
                None => return,
            },
        };
        // A program has only one option, but can go with several programs.
        let has_one = matches!(self.value, RowValue::Option { .. });
        let is_same = |row: &ProgramRow| {
            row.program.eq_ignore_ascii_case(&program) && (has_one || row.value.eq_ignore_ascii_case(&value))
        };
        let known = self.rows.borrow().iter().find(|(_, row)| is_same(row)).map(|(key, _)| *key);
        let key = known.unwrap_or_else(|| {
            let key = self.next_key.replace(self.next_key.get() + 1);
            self.rows.borrow_mut().push((key, ProgramRow { program, value }));
            key
        });
        self.table.select(Some(key));
        self.changed();
    }

    fn remove_selected(&self) {
        if let Some(selected) = self.table.selected() {
            self.rows.borrow_mut().retain(|(key, _)| *key != selected);
            self.changed();
        }
    }

    /// Opens the list of options under the cell, or the dialog to choose a program.
    fn change_value(&self, key: usize) {
        let current = self.rows.borrow().iter().find(|(row, _)| *row == key).map(|(_, row)| row.value.clone());
        let Some(current) = current else { return };
        let value = match &self.value {
            RowValue::Program => self.choose_program("Program to end when it opens"),
            RowValue::Option { names, .. } => {
                let selected = names.iter().position(|name| *name == current).unwrap_or(0);
                let Some(cell) = self.table.cell(key, VALUE_COLUMN) else { return };
                menu::drop_down(self.window, cell, names, selected).map(|choice| names[choice].to_string())
            }
        };
        if let Some(value) = value {
            // Borrowed only now: menus and dialogs are modal.
            if let Some((_, row)) = self.rows.borrow_mut().iter_mut().find(|(row, _)| *row == key) {
                row.value = value;
            }
            self.changed();
        }
    }

    fn layout(&self) {
        let (table, footer) = self.window.area().split_bottom(BUTTON_HEIGHT, 8);
        let (add, footer) = footer.split_left(BUTTON_WIDTH, 8);
        let (remove, _) = footer.split_left(BUTTON_WIDTH, 0);
        self.table.place(table);
        self.add.place(add);
        self.remove.place(remove);
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Resized => self.layout(),
            Event::Command(ADD) => self.add_program(),
            Event::Command(REMOVE) => self.remove_selected(),
            Event::Notify(notification) => match self.table.notify(notification) {
                Some(TableEvent::CellClicked(key, VALUE_COLUMN)) => self.change_value(key),
                Some(_) => self.update_buttons(),
                None => {}
            },
            _ => {}
        }
    }
}

/// Name and folder shown for a program.
fn describe(program: &str) -> (String, String) {
    if program.ends_with('\\') {
        return ("Every program".into(), program.into());
    }
    match program.rsplit_once('\\') {
        Some((folder, name)) => (name.into(), folder.into()),
        None => (program.into(), "Any folder".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_programs_and_folders() {
        let text = |program| {
            let (name, folder) = describe(program);
            format!("{name} in {folder}")
        };
        assert_eq!(text(r"D:\Games\a.exe"), r"a.exe in D:\Games");
        assert_eq!(text("a.exe"), "a.exe in Any folder");
        assert_eq!(text(r"\steamapps\common\"), r"Every program in \steamapps\common\");
    }
}
