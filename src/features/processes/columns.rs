//! Columns of the table: their titles, content and order.

use std::cmp::Ordering;

use super::history::{Key, Row};
use super::resource::Channel;
use super::{system, text};
use crate::ui::{Column, Node, TableRow};

const COLUMN_NAME: usize = 0;
pub const COLUMN_PID: usize = 1;
pub const COLUMN_CPU_AVERAGE: usize = 2;
/// Columns before those of `VALUES`.
const TEXT_COLUMNS: [Column; 2] = [
    Column { title: "Process", width: 220, is_right_aligned: false },
    Column { title: "PID", width: 55, is_right_aligned: true },
];

/// Title, width and content of the other columns.
const VALUES: [(&str, i32, Value); 2 * Channel::COUNT] = [
    ("CPU avg", 70, Value::Average(Channel::Cpu)),
    ("CPU peak", 75, Value::Peak(Channel::Cpu)),
    ("Memory avg", 90, Value::Average(Channel::Memory)),
    ("Memory peak", 95, Value::Peak(Channel::Memory)),
    ("GPU avg", 70, Value::Average(Channel::Gpu)),
    ("GPU peak", 75, Value::Peak(Channel::Gpu)),
    ("Read avg", 80, Value::Average(Channel::Read)),
    ("Read peak", 80, Value::Peak(Channel::Read)),
    ("Write avg", 80, Value::Average(Channel::Write)),
    ("Write peak", 80, Value::Peak(Channel::Write)),
    ("Received avg", 95, Value::Average(Channel::Received)),
    ("Received peak", 100, Value::Peak(Channel::Received)),
    ("Sent avg", 80, Value::Average(Channel::Sent)),
    ("Sent peak", 80, Value::Peak(Channel::Sent)),
];

pub fn all() -> Vec<Column> {
    let values = VALUES.iter().map(|&(title, width, _)| Column { title, width, is_right_aligned: true });
    TEXT_COLUMNS.into_iter().chain(values).collect()
}

#[derive(Clone, Copy)]
enum Value {
    Average(Channel),
    Peak(Channel),
}

impl Value {
    fn of(self, row: &Row) -> f32 {
        match self {
            Self::Average(channel) => row.average[channel],
            Self::Peak(channel) => row.peak[channel],
        }
    }

    fn format(self, row: &Row) -> String {
        let (Self::Average(channel) | Self::Peak(channel)) = self;
        channel.format(self.of(row))
    }
}

pub fn sort(rows: &mut [Row], column: usize, descending: bool) {
    rows.sort_by(|a, b| {
        let order = compare(a, b, column);
        let order = if descending { order.reverse() } else { order };
        // The name breaks ties, so that idle processes do not jump around.
        order.then_with(|| compare(a, b, COLUMN_NAME)).then_with(|| compare(a, b, COLUMN_PID))
    });
}

fn compare(a: &Row, b: &Row, column: usize) -> Ordering {
    match column {
        COLUMN_NAME => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        COLUMN_PID => a.pid.cmp(&b.pid),
        _ => {
            let (.., value) = VALUES[column - TEXT_COLUMNS.len()];
            value.of(a).total_cmp(&value.of(b))
        }
    }
}

/// Largest value of each numeric column among groups, which sets the scale of the shading.
pub struct Largest([f32; VALUES.len()]);

impl Largest {
    pub fn of(rows: &[Row]) -> Self {
        Self(VALUES.map(|(.., value)| rows.iter().map(|row| value.of(row)).fold(f32::MIN_POSITIVE, f32::max)))
    }

    pub fn table_row(&self, row: &Row, node: Node) -> TableRow<Key> {
        let mut heat = vec![0.0, 0.0];
        heat.extend(VALUES.iter().zip(self.0).map(|((.., value), largest)| value.of(row) / largest));
        let mut cells = vec![
            text::row_name(row),
            row.pid.filter(|&pid| pid != system::PID).map_or(String::new(), |pid| pid.to_string()),
        ];
        cells.extend(VALUES.iter().map(|(.., value)| value.format(row)));
        TableRow { key: row.key, node, icon: row.path.clone(), cells, heat }
    }
}
