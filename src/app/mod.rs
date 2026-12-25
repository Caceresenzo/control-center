//! The application host. It knows nothing about individual features.

mod feature;
mod foreground;
mod host;
mod settings;
mod store;
mod tray;

pub use feature::{Cx, Feature, JobResult, MenuItem, SystemEvent, TICK_SECONDS};
pub use host::run;
#[cfg(test)]
pub use settings::Value;
pub use settings::{Control, ProgramPreview, ProgramRow, RowValue, Setting, Values};
pub use store::Section;
