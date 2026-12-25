//! How features describe their settings, without knowing how they are shown.

mod field;
mod window;

pub use window::{PageContent, SettingsWindow};

pub use crate::ui::{ProgramRow, RowValue};

/// One setting, as shown in the settings window.
pub struct Setting {
    /// Identifies it in `Values`.
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub control: Control,
}

/// List of programs under a text field, kept up to date.
pub struct ProgramPreview {
    pub title: &'static str,
    /// Paths of the programs concerned by these lines. Called often, on the UI thread.
    pub find: fn(&[String]) -> Vec<String>,
}

pub enum Control {
    /// One of several steps, on a slider.
    Steps { labels: Vec<String>, selected: usize },
    /// Free text, one item per line.
    Lines { lines: Vec<String>, preview: Option<ProgramPreview> },
    /// Table giving a value to programs.
    Programs { rows: Vec<ProgramRow>, value_title: &'static str, value: RowValue },
}

#[derive(Clone, PartialEq)]
pub enum Value {
    Step(usize),
    Lines(Vec<String>),
    Programs(Vec<ProgramRow>),
}

/// What the user entered for the settings of a feature.
#[derive(Default)]
pub struct Values(pub Vec<(&'static str, Value)>);

impl Values {
    fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(name, _)| *name == key).map(|(_, value)| value)
    }

    /// Selected step of a `Control::Steps`.
    pub fn step(&self, key: &str) -> Option<usize> {
        match self.get(key)? {
            Value::Step(step) => Some(*step),
            _ => None,
        }
    }

    /// Lines of a `Control::Lines`, without blank ones.
    pub fn lines(&self, key: &str) -> Option<&[String]> {
        match self.get(key)? {
            Value::Lines(lines) => Some(lines),
            _ => None,
        }
    }

    /// Rows of a `Control::Programs`.
    pub fn programs(&self, key: &str) -> Option<&[ProgramRow]> {
        match self.get(key)? {
            Value::Programs(rows) => Some(rows),
            _ => None,
        }
    }
}
