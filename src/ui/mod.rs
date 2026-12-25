//! What windows are made of: native controls, and others drawn by the app.

mod chart;
pub mod dialog;
mod icons;
pub mod menu;
mod program_list;
mod program_picker;
mod program_table;
pub mod search;
mod table;
pub mod text_window;
pub mod theme;
mod timeline;

pub use crate::platform::gui::controls::{Button, Column, Control, Label, Slider, TextArea, TextBox, Toggle, Tree};
pub use crate::platform::gui::{Area, Event, Font, Frame, Handler, Notification, Window};
pub use chart::{format_age, Chart, ChartStyle, Span};
pub use program_list::ProgramList;
pub use program_table::{ProgramRow, ProgramTable, RowValue};
pub use table::{Node, Table, TableEvent, TableRow};
pub use timeline::{Entry, Timeline, TimelineCell};
