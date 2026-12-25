//! Tall bar covering a period, divided in cells showing icons, in which a window of time can be
//! selected: press, drag and release to create it, then drag it or its ends, or scroll to resize it.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use super::icons::IconCache;
use super::{theme, Control, Event, Font, Handler, Window};
use crate::platform::gui::controls::Tooltip;
use crate::platform::gui::{Align, Canvas, Cursor, Point, Rect};

/// Lengths in 1/96 inch.
const LABEL_WIDTH: i32 = 36;
const ICON_SIZE: i32 = 16;
const MINIMUM_CELL_WIDTH: i32 = 20;
const HANDLE_WIDTH: i32 = 3;
const HANDLE_REACH: i32 = 6;

/// Of the veil over what is outside of the selection, up to 255.
const FADE_OPACITY: u8 = 170;

/// What a lane shows during a cell.
pub struct Entry {
    /// Program whose icon is shown.
    pub icon: Option<Rc<str>>,
    pub tooltip: String,
}

/// Consecutive slots showing the same thing.
pub struct TimelineCell {
    pub slots: Range<usize>,
    /// One per lane, from the top. `None` leaves it empty.
    pub lanes: Vec<Option<Entry>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grip {
    Start,
    End,
    Whole,
    /// Draws a new selection from this slot.
    New,
}

#[derive(Clone)]
struct Drag {
    grip: Grip,
    from: usize,
    original: Range<usize>,
}

impl Drag {
    /// Selection once the mouse is over `slot`. It never leaves `bounds` nor becomes empty.
    fn update(&self, slot: usize, bounds: &Range<usize>) -> Range<usize> {
        let slot = slot.clamp(bounds.start, bounds.end - 1);
        let Range { start, end } = self.original;
        match self.grip {
            Grip::New => self.from.min(slot)..self.from.max(slot) + 1,
            Grip::Start => slot.min(end - 1)..end,
            Grip::End => start..(slot + 1).max(start + 1),
            Grip::Whole => {
                let length = end - start;
                let start = (start + slot).saturating_sub(self.from).clamp(bounds.start, bounds.end - length);
                start..start + length
            }
        }
    }
}

/// Widens (or shrinks, if `notches` is negative) a selection around `slot`, within `bounds`.
fn resize(selection: &Range<usize>, slot: usize, notches: i32, bounds: &Range<usize>) -> Range<usize> {
    let length = selection.len();
    // Faster for long selections, but always by something.
    let change = (length / 5).max(1) * notches.unsigned_abs() as usize;
    let new_length = if notches > 0 { length + change } else { length.saturating_sub(change) };
    let new_length = new_length.clamp(1, bounds.len());
    // What is under the mouse stays there.
    let slot = slot.clamp(selection.start, selection.end);
    let before = (slot - selection.start) * new_length / length;
    let start = slot.saturating_sub(before).clamp(bounds.start, bounds.end - new_length);
    start..start + new_length
}

struct State {
    window: Window,
    /// Number of slots across the full width.
    capacity: Cell<usize>,
    /// One per lane, from the top.
    labels: Vec<&'static str>,
    cells: RefCell<Vec<TimelineCell>>,
    selection: RefCell<Option<Range<usize>>>,
    drag: RefCell<Option<Drag>>,
    icons: IconCache,
    font: RefCell<Option<Font>>,
    tooltip: Tooltip,
    /// Part of a wheel notch not used yet, for precise touchpads.
    wheel: Cell<i32>,
}

/// Sends `Event::Command` to its parent when the user changes the selection.
pub struct Timeline(Rc<State>);

impl Timeline {
    pub fn new(parent: Window, id: u16, labels: Vec<&'static str>) -> Self {
        let window = Window::canvas(parent, id);
        let state = Rc::new(State {
            window,
            capacity: Cell::new(1),
            labels,
            cells: RefCell::default(),
            selection: RefCell::default(),
            drag: RefCell::default(),
            icons: IconCache::default(),
            font: RefCell::default(),
            tooltip: Tooltip::new(window),
            wheel: Cell::new(0),
        });
        window.attach(state.clone());
        Self(state)
    }

    /// Number of slots needed for a cell to have room for an icon.
    pub fn slots_per_cell(&self) -> usize {
        let width = self.0.plot().width().max(1) as usize;
        (self.0.window.scale(MINIMUM_CELL_WIDTH) as usize * self.0.capacity.get()).div_ceil(width)
    }

    /// Sets the number of slots across the full width.
    pub fn set_capacity(&self, capacity: usize) {
        self.0.capacity.set(capacity);
    }

    pub fn set_cells(&self, cells: Vec<TimelineCell>) {
        self.0.cells.replace(cells);
        self.0.window.redraw();
    }

    pub fn selection(&self) -> Option<Range<usize>> {
        self.0.selection.borrow().clone()
    }

    pub fn clear_selection(&self) {
        self.0.selection.replace(None);
        self.0.drag.replace(None);
        self.0.window.redraw();
    }
}

impl Control for Timeline {
    fn window(&self) -> Window {
        self.0.window
    }

    fn set_font(&self, font: &Font) {
        self.0.font.replace(Some(font.clone()));
        self.0.icons.reset(self.0.window.scale(ICON_SIZE));
    }

    fn apply_theme(&self) {
        self.0.tooltip.apply_theme();
    }
}

impl State {
    /// Everything but the labels.
    fn plot(&self) -> Rect {
        Rect { left: self.window.scale(LABEL_WIDTH), ..self.window.bounds() }
    }

    fn slot_to_x(&self, plot: &Rect, slot: usize) -> i32 {
        plot.left + (i64::from(plot.width()) * slot as i64 / self.capacity.get() as i64) as i32
    }

    fn x_to_slot(&self, plot: &Rect, x: i32) -> usize {
        let width = i64::from(plot.width().max(1));
        let slot = i64::from(x - plot.left).max(0) * self.capacity.get() as i64 / width;
        (slot as usize).min(self.capacity.get() - 1)
    }

    /// Slots holding data.
    fn bounds(&self) -> Option<Range<usize>> {
        let cells = self.cells.borrow();
        Some(cells.first()?.slots.start..cells.last()?.slots.end)
    }

    fn grip_at(&self, x: i32) -> Grip {
        let Some(selection) = self.selection.borrow().clone() else { return Grip::New };
        let plot = self.plot();
        let (start, end) = (self.slot_to_x(&plot, selection.start), self.slot_to_x(&plot, selection.end));
        let reach = self.window.scale(HANDLE_REACH);
        // The nearest end wins, so that both stay reachable in a narrow selection.
        if (x - end).abs() <= reach && (x - end).abs() <= (x - start).abs() {
            Grip::End
        } else if (x - start).abs() <= reach {
            Grip::Start
        } else if (start..end).contains(&x) {
            Grip::Whole
        } else {
            Grip::New
        }
    }

    fn press(&self, x: i32) {
        let plot = self.plot();
        let Some(bounds) = self.bounds().filter(|_| x >= plot.left) else { return };
        let grip = self.grip_at(x);
        let slot = self.x_to_slot(&plot, x).clamp(bounds.start, bounds.end - 1);
        let original = self.selection.borrow().clone().unwrap_or(slot..slot + 1);
        self.drag.replace(Some(Drag { grip, from: slot, original }));
        self.tooltip.hide();
        self.window.capture_mouse();
        self.drag_to(x);
    }

    fn drag_to(&self, x: i32) {
        let Some(drag) = self.drag.borrow().clone() else { return };
        let Some(bounds) = self.bounds() else { return };
        self.select(drag.update(self.x_to_slot(&self.plot(), x), &bounds));
    }

    fn release(&self) {
        let Some(drag) = self.drag.take() else { return };
        // A click without moving selects the whole cell.
        let is_click = drag.grip == Grip::New && self.selection.borrow().as_ref().is_some_and(|s| s.len() == 1);
        if is_click {
            let cell = self.cells.borrow().iter().map(|cell| cell.slots.clone()).find(|s| s.contains(&drag.from));
            if let Some(slots) = cell {
                self.select(slots);
            }
        }
    }

    /// `delta` is in `Event::SCROLL_NOTCH`, positive when scrolling up.
    fn scroll(&self, x: i32, delta: i32) {
        let total = self.wheel.get() + delta;
        let notches = total / Event::SCROLL_NOTCH;
        self.wheel.set(total % Event::SCROLL_NOTCH);
        let (Some(selection), Some(bounds)) = (self.selection.borrow().clone(), self.bounds()) else { return };
        if notches != 0 && self.drag.borrow().is_none() {
            self.tooltip.hide();
            self.select(resize(&selection, self.x_to_slot(&self.plot(), x), notches, &bounds));
        }
    }

    fn select(&self, slots: Range<usize>) {
        if self.selection.replace(Some(slots.clone())) != Some(slots) {
            // No borrow may be held here: the parent answers by updating this control.
            self.window.notify_parent();
            // Now, so that the selection follows the mouse even if the parent is busy.
            self.window.redraw_now();
        }
    }

    fn hover(&self, Point { x, y }: Point) {
        let plot = self.plot();
        let slot = self.x_to_slot(&plot, x);
        let lane = (y.max(0) * self.labels.len() as i32 / plot.bottom.max(1)) as usize;
        let cells = self.cells.borrow();
        let cell = cells.iter().find(|cell| cell.slots.contains(&slot)).filter(|_| x >= plot.left);
        match cell.and_then(|cell| cell.lanes.get(lane)?.as_ref()) {
            Some(entry) => self.tooltip.show(&entry.tooltip),
            None => self.tooltip.hide(),
        }
    }

    fn paint(&self, canvas: &Canvas) {
        let colors = theme::palette();
        let px = |length| self.window.scale(length);
        let plot = self.plot();
        if let Some(font) = self.font.borrow().as_ref() {
            canvas.set_font(font);
        }
        canvas.fill(Rect { left: 0, ..plot }, colors.surface);
        canvas.fill(plot, colors.empty);

        let count = self.labels.len() as i32;
        for (lane, label) in self.labels.iter().enumerate() {
            let top = plot.bottom * lane as i32 / count;
            let bottom = plot.bottom * (lane as i32 + 1) / count - 1;
            let label_area = Rect { left: 0, top, right: plot.left, bottom };
            canvas.text(label, label_area, colors.secondary_text, Align::LeftMiddle);
            for cell in self.cells.borrow().iter() {
                if let Some(entry) = &cell.lanes[lane] {
                    let (left, right) = self.edges(&plot, &cell.slots);
                    self.paint_entry(canvas, entry, Rect { left, top, right, bottom });
                }
            }
        }

        if let Some(selection) = self.selection.borrow().as_ref() {
            let (start, end) = self.edges(&plot, selection);
            canvas.fade(Rect { right: start, ..plot }, colors.surface, FADE_OPACITY);
            canvas.fade(Rect { left: end, ..plot }, colors.surface, FADE_OPACITY);
            let (width, line) = (px(HANDLE_WIDTH), px(1).max(1));
            let frame = Rect { left: start, right: end, ..plot };
            canvas.fill(Rect { bottom: line, ..frame }, colors.text);
            canvas.fill(Rect { top: plot.bottom - line, ..frame }, colors.text);
            canvas.fill(Rect { right: start + width, ..frame }, colors.text);
            canvas.fill(Rect { left: end - width, ..frame }, colors.text);
        }
    }

    /// Left and right of some slots.
    fn edges(&self, plot: &Rect, slots: &Range<usize>) -> (i32, i32) {
        (self.slot_to_x(plot, slots.start), self.slot_to_x(plot, slots.end))
    }

    fn paint_entry(&self, canvas: &Canvas, entry: &Entry, area: Rect) {
        let icon = self.icons.get(entry.icon.as_ref());
        canvas.fill(area, theme::palette().surface.blend(icon.color, 0.4));
        // Cells entering or leaving the period may be narrower than their icon.
        let size = self.window.scale(ICON_SIZE);
        if let Some(images) = self.icons.images().filter(|_| area.width() >= size) {
            let at = Point { x: area.left + (area.width() - size) / 2, y: area.top + (area.height() - size) / 2 };
            canvas.image(&images, icon.index, at);
        }
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Paint(canvas) => self.paint(canvas),
            Event::Pressed(at) => self.press(at.x),
            Event::Released => self.release(),
            Event::Scrolled { at, delta } => self.scroll(at.x, delta),
            Event::CaptureLost => drop(self.drag.take()),
            Event::MouseMoved(at) if self.drag.borrow().is_some() => self.drag_to(at.x),
            Event::MouseMoved(at) => self.hover(at),
            Event::MouseLeft => self.tooltip.hide(),
            _ => {}
        }
    }

    fn cursor(&self, at: Point) -> Option<Cursor> {
        Some(match self.grip_at(at.x) {
            Grip::Start | Grip::End => Cursor::ResizeHorizontally,
            Grip::Whole => Cursor::Move,
            Grip::New => Cursor::Arrow,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Range<usize> = 50..150;

    fn drag(grip: Grip, from: usize) -> Drag {
        Drag { grip, from, original: 80..100 }
    }

    #[test]
    fn a_new_selection_follows_the_mouse_both_ways() {
        assert_eq!(drag(Grip::New, 90).update(95, &BOUNDS), 90..96);
        assert_eq!(drag(Grip::New, 90).update(70, &BOUNDS), 70..91);
        assert_eq!(drag(Grip::New, 90).update(0, &BOUNDS), 50..91);
    }

    #[test]
    fn ends_move_without_crossing() {
        assert_eq!(drag(Grip::Start, 80).update(60, &BOUNDS), 60..100);
        assert_eq!(drag(Grip::Start, 80).update(140, &BOUNDS), 99..100);
        assert_eq!(drag(Grip::End, 100).update(149, &BOUNDS), 80..150);
        assert_eq!(drag(Grip::End, 100).update(60, &BOUNDS), 80..81);
    }

    #[test]
    fn scrolling_resizes_around_the_mouse() {
        assert_eq!(resize(&(80..100), 90, 1, &BOUNDS), 78..102);
        assert_eq!(resize(&(80..100), 90, -1, &BOUNDS), 82..98);
        assert_eq!(resize(&(80..100), 80, 1, &BOUNDS), 80..104);
        // The mouse can be outside the selection.
        assert_eq!(resize(&(80..100), 140, 1, &BOUNDS), 76..100);
        assert_eq!(resize(&(80..100), 90, 99, &BOUNDS), BOUNDS);
        assert_eq!(resize(&(80..100), 90, -99, &BOUNDS).len(), 1);
        assert_eq!(resize(&(80..81), 80, 1, &BOUNDS).len(), 2);
    }

    #[test]
    fn moving_keeps_the_length_within_bounds() {
        assert_eq!(drag(Grip::Whole, 90).update(100, &BOUNDS), 90..110);
        assert_eq!(drag(Grip::Whole, 90).update(149, &BOUNDS), 130..150);
        assert_eq!(drag(Grip::Whole, 90).update(0, &BOUNDS), 50..70);
    }
}
