//! Dialog to choose a program among those open, or a file or folder.

use std::cell::RefCell;
use std::rc::Rc;

use super::{
    search, Button, Column, Control, Event, Font, Frame, Handler, Table, TableEvent, TableRow, TextBox, Window,
};
use crate::platform::gui::{choose_folder, choose_program, run_modal, ENTER, ESCAPE};
use crate::platform::programs::{self, OpenProgram};

const ADD: u16 = 100;
const BROWSE: u16 = 101;
const FOLDER: u16 = 102;
const SEARCH: u16 = 103;
const CANCEL: u16 = ESCAPE;

const REFRESH_MS: u32 = 2000;

/// Lengths in 1/96 inch.
const SIZE: (i32, i32) = (740, 440);
const MARGIN: i32 = 14;
const BUTTON_HEIGHT: i32 = 28;
const SEARCH_HEIGHT: i32 = 24;

enum Answer {
    Waiting,
    Cancelled,
    /// Path of a program or, ending with `\`, of a folder.
    Chosen(String),
}

struct State {
    window: Window,
    /// Every program seen since the dialog opened. Rows are identified by their index, which
    /// therefore never changes.
    paths: RefCell<Vec<String>>,
    search: TextBox,
    programs: RefCell<Vec<OpenProgram>>,
    table: Table<usize>,
    browse: Button,
    folder: Button,
    add: Button,
    cancel: Button,
    answer: RefCell<Answer>,
}

/// Returns the path of a program or, ending with `\`, of a folder. Blocks like `dialog`.
pub fn choose(owner: Window, title: &str) -> Option<String> {
    let window = Window::top_level(title, Frame::ResizableDialog, Some(owner));
    let columns = [("Open programs", 170), ("Window", 210), ("Path", 300)];
    let columns = columns.map(|(title, width)| Column { title, width, is_right_aligned: false });
    let state = Rc::new(State {
        window,
        paths: RefCell::default(),
        search: TextBox::new(window, SEARCH, search::HINT),
        programs: RefCell::default(),
        table: Table::new(window, columns.into()),
        browse: Button::new(window, BROWSE, "Browse..."),
        folder: Button::new(window, FOLDER, "Folder..."),
        add: Button::new(window, ADD, "Choose"),
        cancel: Button::new(window, CANCEL, "Cancel"),
        answer: RefCell::new(Answer::Waiting),
    });
    window.attach(state.clone());

    let font = Font::for_window(window);
    for control in state.controls() {
        control.set_font(&font);
        control.apply_theme();
    }
    state.refresh();
    window.start_timer(REFRESH_MS);
    // Triggers the layout.
    window.place_centered(window.scale(SIZE.0), window.scale(SIZE.1));
    window.apply_theme();

    state.search.window().focus();
    run_modal(window, Some(owner), || !matches!(*state.answer.borrow(), Answer::Waiting));
    window.destroy();
    match state.answer.replace(Answer::Cancelled) {
        Answer::Chosen(path) => Some(path),
        Answer::Waiting | Answer::Cancelled => None,
    }
}

impl State {
    fn controls(&self) -> [&dyn Control; 6] {
        [&self.search, &self.table, &self.browse, &self.folder, &self.add, &self.cancel]
    }

    /// Looks for the programs open now.
    fn refresh(&self) {
        self.programs.replace(programs::open());
        self.show();
    }

    /// Lists the programs matching the search. The selection stays on the same one.
    fn show(&self) {
        let query = self.search.text();
        let score = |program: &OpenProgram| {
            let title = program.title.as_deref().unwrap_or_default();
            search::score(&query, programs::file_name(&program.path)).max(search::score(&query, title))
        };
        let found = search::filter(self.programs.borrow().clone(), score);
        let row = |OpenProgram { path, title }: OpenProgram| {
            let title = title.unwrap_or("(in the background)".into());
            TableRow::program(self.identify(&path), &path, [title, path.clone()])
        };
        self.table.set_rows(found.into_iter().map(row).collect());
        self.update_buttons();
    }

    fn identify(&self, path: &str) -> usize {
        let mut paths = self.paths.borrow_mut();
        paths.iter().position(|known| known == path).unwrap_or_else(|| {
            paths.push(path.into());
            paths.len() - 1
        })
    }

    /// The selected program may have closed, or not match the search.
    fn update_buttons(&self) {
        self.add.set_enabled(self.table.selected().is_some());
    }

    fn layout(&self) {
        let area = self.window.area().inset(MARGIN);
        let (search, area) = area.split_top(SEARCH_HEIGHT, 10);
        let (table, footer) = area.split_bottom(BUTTON_HEIGHT, MARGIN);
        let [browse, folder, _, add, cancel] = footer.columns(10);
        for (control, area) in self.controls().into_iter().zip([search, table, browse, folder, add, cancel]) {
            control.place(area);
        }
    }

    fn accept(&self, program: Option<usize>) {
        self.answer_with(program.and_then(|index| self.paths.borrow().get(index).cloned()));
    }

    fn answer_with(&self, path: Option<String>) {
        if let Some(path) = path {
            self.answer.replace(Answer::Chosen(path));
        }
    }

    fn command(&self, id: u16) {
        match id {
            ADD | ENTER => self.accept(self.table.selected()),
            SEARCH => self.show(),
            BROWSE => self.answer_with(choose_program(self.window)),
            FOLDER => {
                let folder = choose_folder(self.window, "Every program of this folder:");
                self.answer_with(folder.map(|folder| format!("{}\\", folder.trim_end_matches('\\'))));
            }
            CANCEL => self.close(self.window),
            _ => {}
        }
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Resized => self.layout(),
            Event::Timer => self.refresh(),
            Event::Command(id) => self.command(id),
            Event::Notify(notification) => match self.table.notify(notification) {
                Some(TableEvent::DoubleClicked(program)) => self.accept(Some(program)),
                Some(_) => self.update_buttons(),
                None => {}
            },
            _ => {}
        }
    }

    fn close(&self, _window: Window) {
        self.answer.replace(Answer::Cancelled);
    }
}
