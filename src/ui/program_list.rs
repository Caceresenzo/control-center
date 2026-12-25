use super::{Column, Control, Font, Notification, Table, TableRow, Window};

/// Read-only list of programs, with their icon and name.
pub struct ProgramList(Table<usize>);

impl ProgramList {
    pub fn new(parent: Window, title: &'static str) -> Self {
        Self(Table::new(parent, vec![Column { title, width: 400, is_right_aligned: false }]))
    }

    pub fn set_programs(&self, paths: &[String]) {
        self.0.set_rows(paths.iter().enumerate().map(|(key, path)| TableRow::program(key, path, [])).collect());
    }

    /// Answers `Event::Notify`, if it is about this list.
    pub fn notify(&self, notification: &Notification) {
        self.0.notify(notification);
    }
}

impl Control for ProgramList {
    fn window(&self) -> Window {
        self.0.window()
    }

    fn set_font(&self, font: &Font) {
        self.0.set_font(font);
    }

    fn apply_theme(&self) {
        self.0.apply_theme();
    }
}
