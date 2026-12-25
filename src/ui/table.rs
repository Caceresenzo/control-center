//! Table with collapsible groups, icons and shaded cells.

use std::cell::{Cell, Ref, RefCell};
use std::rc::Rc;

use super::icons::IconCache;
use super::{theme, Column, Control, Font, Notification, Window};
use crate::platform::gui::controls::{ListEvent, ListKey, ListSource, ListView};
use crate::platform::gui::{Canvas, Color, ImageList, Point, Rect};
use crate::platform::programs;

/// In 1/96 inch.
const ICON_SIZE: i32 = 16;

/// Place of a row in the hierarchy.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Node {
    Leaf,
    Collapsed,
    Expanded,
    Child,
}

/// Each one has an arrow, possibly empty, at its index in the image list.
const NODES: [Node; 4] = [Node::Leaf, Node::Collapsed, Node::Expanded, Node::Child];

pub struct TableRow<K> {
    /// Identifies the row, so that the selection follows it when the order changes.
    pub key: K,
    pub node: Node,
    /// Program whose icon is shown.
    pub icon: Option<Rc<str>>,
    pub cells: Vec<String>,
    /// Background intensity of each cell, from 0 to 1. The missing ones have none.
    pub heat: Vec<f32>,
}

impl<K> TableRow<K> {
    /// A program, with its icon and name, then other cells.
    pub fn program(key: K, path: &str, cells: impl IntoIterator<Item = String>) -> Self {
        let cells = std::iter::once(programs::file_name(path).into()).chain(cells).collect();
        Self { key, node: Node::Leaf, icon: Some(path.into()), cells, heat: Vec::new() }
    }
}

pub enum TableEvent<K> {
    ColumnClicked(usize),
    SelectionChanged,
    /// The user wants to expand or collapse this row.
    Toggled(K),
    RightClicked(K),
    DoubleClicked(K),
    /// Row and column.
    CellClicked(K, usize),
}

pub struct Table<K> {
    list: ListView,
    columns: Vec<Column>,
    rows: RefCell<Vec<TableRow<K>>>,
    icons: IconCache,
    selected: Cell<Option<K>>,
}

impl<K: Copy + PartialEq> Table<K> {
    pub fn new(parent: Window, columns: Vec<Column>) -> Self {
        Self {
            list: ListView::new(parent, &columns),
            columns,
            rows: RefCell::default(),
            icons: IconCache::default(),
            selected: Cell::new(None),
        }
    }

    /// Shows the sort arrow.
    pub fn set_sort(&self, column: usize, descending: bool) {
        self.list.set_sort(column, descending);
    }

    pub fn set_rows(&self, rows: Vec<TableRow<K>>) {
        let count = rows.len();
        let selected = rows.iter().position(|row| Some(row.key) == self.selected.get());
        if selected.is_none() {
            self.selected.set(None);
        }
        self.rows.replace(rows);
        self.list.set_rows(count, selected);
    }

    /// Takes effect on screen with the next `set_rows`.
    pub fn select(&self, key: Option<K>) {
        self.selected.set(key);
    }

    pub fn selected(&self) -> Option<K> {
        self.selected.get()
    }

    /// Place of a cell on the screen.
    pub fn cell(&self, key: K, column: usize) -> Option<Rect> {
        Some(self.list.cell(self.position(key)?, column))
    }

    fn position(&self, key: K) -> Option<usize> {
        self.rows.borrow().iter().position(|row| row.key == key)
    }

    /// Answers `Event::Notify`, if it is about this table, and tells what the user did.
    pub fn notify(&self, notification: &Notification) -> Option<TableEvent<K>> {
        let event = self.list.notify(notification, &self.content())?;
        let key = |row: usize| Some(self.rows.borrow().get(row)?.key);
        match event {
            ListEvent::ColumnClicked(column) => Some(TableEvent::ColumnClicked(column)),
            ListEvent::SelectionChanged(row) => {
                let selected = row.and_then(key);
                (self.selected.replace(selected) != selected).then_some(TableEvent::SelectionChanged)
            }
            ListEvent::Clicked { row, is_on_mark: true, .. } => self.toggle(row, None),
            ListEvent::Clicked { row, column, .. } => Some(TableEvent::CellClicked(key(row)?, column)),
            // The arrow already reacted to the first click.
            ListEvent::DoubleClicked { is_on_mark: true, .. } => None,
            ListEvent::DoubleClicked { row, .. } => {
                self.toggle(row, None).or_else(|| Some(TableEvent::DoubleClicked(key(row)?)))
            }
            ListEvent::RightClicked(row) => Some(TableEvent::RightClicked(key(row)?)),
            ListEvent::KeyPressed(ListKey::Right) => self.toggle(self.selected_row()?, Some(Node::Collapsed)),
            ListEvent::KeyPressed(ListKey::Left) => self.toggle(self.selected_row()?, Some(Node::Expanded)),
            ListEvent::KeyPressed(ListKey::Escape) => {
                self.select(None);
                Some(TableEvent::SelectionChanged)
            }
        }
    }

    fn selected_row(&self) -> Option<usize> {
        self.position(self.selected.get()?)
    }

    /// Toggles a row if it is a group, in the `only` state if given.
    fn toggle(&self, row: usize, only: Option<Node>) -> Option<TableEvent<K>> {
        let rows = self.rows.borrow();
        let row = rows.get(row)?;
        let is_group = matches!(row.node, Node::Collapsed | Node::Expanded);
        (is_group && only.is_none_or(|node| node == row.node)).then_some(TableEvent::Toggled(row.key))
    }

    fn content(&self) -> Content<'_, K> {
        Content { rows: self.rows.borrow(), icons: &self.icons, selected: self.selected.get() }
    }

    /// Prepares arrows and icons for the resolution and theme of the window.
    fn update_images(&self) {
        let size = self.window().scale(ICON_SIZE);
        let arrows = ImageList::of_drawings(size, NODES.len(), ARROW_BACKGROUND, |canvas, index| {
            draw_arrow(canvas, size, NODES[index]);
        });
        self.list.set_images(arrows, self.icons.reset(size));
    }
}

impl<K: Copy + PartialEq> Control for Table<K> {
    fn window(&self) -> Window {
        self.list.window()
    }

    fn set_font(&self, font: &Font) {
        self.list.set_font(font);
        self.list.set_column_widths(&self.columns);
        self.update_images();
    }

    fn apply_theme(&self) {
        self.list.apply_theme();
        self.update_images();
    }
}

/// What the list shows.
struct Content<'a, K> {
    rows: Ref<'a, Vec<TableRow<K>>>,
    icons: &'a IconCache,
    selected: Option<K>,
}

impl<K: Copy + PartialEq> ListSource for Content<'_, K> {
    fn text(&self, row: usize, column: usize) -> &str {
        self.rows.get(row).and_then(|row| row.cells.get(column)).map_or("", String::as_str)
    }

    fn background(&self, row: usize, column: usize) -> Color {
        let colors = theme::palette();
        let Some(row) = self.rows.get(row) else { return colors.surface };
        let background = if Some(row.key) == self.selected { colors.selection } else { colors.surface };
        background.blend(colors.heat, row.heat.get(column).copied().unwrap_or(0.0))
    }

    fn mark(&self, row: usize) -> usize {
        self.rows.get(row).and_then(|row| NODES.iter().position(|node| *node == row.node)).unwrap_or(0)
    }

    fn icon(&self, row: usize) -> i32 {
        self.icons.get(self.rows.get(row).and_then(|row| row.icon.as_ref())).index
    }

    fn is_indented(&self, row: usize) -> bool {
        self.rows.get(row).is_some_and(|row| row.node == Node::Child)
    }
}

/// Not drawn.
const ARROW_BACKGROUND: Color = Color::new(0xFFFFFF);

/// A gray triangle, or nothing for rows that cannot be expanded.
fn draw_arrow(canvas: &Canvas, size: i32, node: Node) {
    canvas.fill(Rect { left: 0, top: 0, right: size, bottom: size }, ARROW_BACKGROUND);
    let (center, half) = (size / 2, size / 4);
    let quarter = half / 2;
    let corners = match node {
        Node::Collapsed => [(-quarter, -half), (-quarter, half), (half - quarter, 0)],
        Node::Expanded => [(-half, -quarter), (half, -quarter), (0, half - quarter)],
        Node::Leaf | Node::Child => return,
    };
    let corners = corners.map(|(x, y)| Point { x: center + x, y: center + y });
    canvas.polygon(&corners, theme::palette().secondary_text);
}
