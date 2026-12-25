//! The process history window: a timeline to select a period, a table grouped by name, and charts.
//!
//! It is created on demand and destroyed when closed, to stay light.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::Range;
use std::rc::{Rc, Weak};

use super::columns::{self, Largest, COLUMN_CPU_AVERAGE, COLUMN_PID};
use super::history::{History, Key, Leader, Member, NameId, Period, Row};
use super::resource::{Channel, Resource};
use super::{system, text};
use crate::app::TICK_SECONDS;
use crate::platform::{process, shell};
use crate::ui::{
    dialog, format_age, menu, search, text_window, Button, Chart, ChartStyle, Control, Entry, Event, Font, Frame,
    Handler, Node, Span, Table, TableEvent, TextBox, Timeline, TimelineCell, Toggle, Window,
};

const PAUSE: u16 = 1;
const CLEAR: u16 = 2;
const SEARCH: u16 = 3;
const TIMELINE: u16 = 4;
const REAL_TIME: u16 = 5;
const SHOW_ALL: u16 = 6;

/// Lengths in 1/96 inch.
const SIZE: (i32, i32) = (1500, 900);
const MARGIN: i32 = 12;
const TOOLBAR_HEIGHT: i32 = 24;
const TIMELINE_HEIGHT: i32 = 22 * Resource::COUNT as i32;
const CHART_HEIGHT: i32 = 115;

/// Runs once the user pauses while dragging, however briefly.
const SELECTION_DELAY_MS: u32 = 10;

/// Number of processes listed when hovering a chart.
const TOP_COUNT: usize = 5;

struct State {
    window: Window,
    /// Keeps being recorded while the view is frozen.
    history: Rc<RefCell<History>>,
    /// Copy shown while the view is paused or a period is selected.
    frozen: RefCell<Option<History>>,
    /// Groups showing their processes.
    expanded: RefCell<HashSet<NameId>>,
    sort: Cell<(usize, bool)>,
    font: RefCell<Option<Font>>,
    search: TextBox,
    pause: Toggle,
    clear: Button,
    real_time: Button,
    /// Unselects the row.
    show_all: Button,
    timeline: Timeline,
    table: Table<Key>,
    /// One per resource, in the order of `Resource::ALL`.
    charts: [Chart; Resource::COUNT],
}

/// Its content is dropped when the user closes the window.
pub struct HistoryWindow(Weak<State>);

impl HistoryWindow {
    pub fn open(history: Rc<RefCell<History>>) -> Self {
        let window = Window::top_level("Process history", Frame::Resizable, None);
        let state = Rc::new_cyclic(|state: &Weak<State>| State {
            window,
            history,
            frozen: RefCell::default(),
            expanded: RefCell::default(),
            sort: Cell::new((COLUMN_CPU_AVERAGE, true)),
            font: RefCell::default(),
            search: TextBox::new(window, SEARCH, search::HINT),
            pause: Toggle::new(window, PAUSE, "Pause"),
            clear: Button::new(window, CLEAR, "Clear"),
            real_time: Button::new(window, REAL_TIME, "Back to real time"),
            show_all: Button::new(window, SHOW_ALL, "All processes"),
            timeline: Timeline::new(window, TIMELINE, Resource::ALL.map(Resource::short_name).into()),
            table: Table::new(window, columns::all()),
            charts: Resource::ALL.map(|resource| new_chart(window, resource, state.clone())),
        });
        window.attach(state.clone());

        state.apply_font();
        state.apply_theme();
        // Triggers the layout and first refresh.
        window.place_centered(window.scale(SIZE.0), window.scale(SIZE.1));
        window.activate();
        Self(Rc::downgrade(&state))
    }

    /// Returns `false` if the user closed it.
    pub fn activate(&self) -> bool {
        self.0.upgrade().inspect(|state| state.window.activate()).is_some()
    }

    /// To call when the length of the history changes.
    pub fn restart(&self) {
        if let Some(state) = self.0.upgrade() {
            state.return_to_real_time();
            state.refresh();
        }
    }

    /// Shows new samples.
    pub fn refresh(&self) {
        // A frozen view does not change, and nobody is looking at a minimized window.
        let state = self.0.upgrade();
        if let Some(state) = state.filter(|state| state.frozen.borrow().is_none() && !state.window.is_minimized()) {
            state.refresh();
        }
    }
}

/// Appearance.
impl State {
    fn controls(&self) -> impl Iterator<Item = &dyn Control> {
        let toolbar: [&dyn Control; 5] = [&self.search, &self.pause, &self.clear, &self.real_time, &self.show_all];
        let content: [&dyn Control; 2] = [&self.timeline, &self.table];
        toolbar.into_iter().chain(content).chain(self.charts.iter().map(|chart| chart as &dyn Control))
    }

    fn apply_font(&self) {
        let font = Font::for_window(self.window);
        self.controls().for_each(|control| control.set_font(&font));
        // Frees the previous one, once nothing uses it.
        self.font.replace(Some(font));
    }

    fn apply_theme(&self) {
        self.controls().for_each(Control::apply_theme);
        self.window.apply_theme();
    }

    fn layout(&self) {
        let area = self.window.area().inset(MARGIN);
        let (toolbar, rest) = area.split_top(TOOLBAR_HEIGHT, 10);
        let (search, toolbar) = toolbar.split_left(250, 16);
        let (pause, toolbar) = toolbar.split_left(70, 8);
        let (clear, toolbar) = toolbar.split_left(75, 8);
        let (real_time, toolbar) = toolbar.split_left(130, 8);
        let (show_all, _) = toolbar.split_left(110, 0);
        let (timeline, rest) = rest.split_top(TIMELINE_HEIGHT, 10);
        // The charts with two lines, in the last row, have more room for their legend.
        let (rest, last_row) = rest.split_bottom(CHART_HEIGHT, 6);
        let (table, first_row) = rest.split_bottom(CHART_HEIGHT, 10);
        let [cpu, memory, gpu] = first_row.columns(16);
        let [disk, network] = last_row.columns(16);
        let areas = [search, pause, clear, real_time, show_all, timeline, table, cpu, memory, gpu, disk, network];
        self.controls().zip(areas).for_each(|(control, area)| control.place(area));
    }
}

/// Content.
impl State {
    fn with_history<T>(&self, action: impl FnOnce(&History) -> T) -> T {
        match self.frozen.borrow().as_ref() {
            Some(frozen) => action(frozen),
            None => action(&self.history.borrow()),
        }
    }

    fn refresh(&self) {
        self.real_time.set_enabled(self.frozen.borrow().is_some());
        self.with_history(|history| self.refresh_timeline(history));
        self.refresh_selection();
    }

    /// Updates what depends on the selected period and row, not the timeline itself.
    fn refresh_selection(&self) {
        self.with_history(|history| {
            let samples = self.selected_samples(history);
            self.refresh_table(history, &samples);
            self.refresh_charts(history, &samples);
        });
    }

    /// Samples selected in the timeline, or all of them.
    fn selected_samples(&self, history: &History) -> Range<usize> {
        let all = history.all();
        let to_sample = |slot: usize| slot.saturating_sub(first_slot(history)).min(all.end);
        match self.timeline.selection() {
            Some(slots) => to_sample(slots.start)..to_sample(slots.end),
            None => all,
        }
    }

    fn refresh_timeline(&self, history: &History) {
        let first_slot = first_slot(history);
        let cell = |Period { samples, leaders }: Period| {
            let age = |sample: usize| format_age((history.all().end - sample) as u32 * TICK_SECONDS);
            let time = format!("{} to {}", age(samples.start), age(samples.end));
            let entry = |leader: Leader| Entry { tooltip: text::leader(&leader, &time), icon: leader.largest.path };
            TimelineCell {
                slots: first_slot + samples.start..first_slot + samples.end,
                lanes: leaders.map(|leader| leader.map(entry)).into(),
            }
        };
        self.timeline.set_capacity(history.capacity());
        let periods = history.periods(self.timeline.slots_per_cell());
        self.timeline.set_cells(periods.into_iter().map(cell).collect());
    }

    fn refresh_table(&self, history: &History, samples: &Range<usize>) {
        let mut groups = history.groups(samples.clone());
        let largest = Largest::of(&groups);
        let (column, descending) = self.sort.get();
        columns::sort(&mut groups, column, descending);
        self.filter(&mut groups);

        let expanded = self.expanded.borrow();
        let mut rows = Vec::with_capacity(groups.len());
        for group in &groups {
            let node = match (group.total, expanded.contains(&group.group)) {
                (1, _) => Node::Leaf,
                (_, false) => Node::Collapsed,
                (_, true) => Node::Expanded,
            };
            rows.push(largest.table_row(group, node));
            if node == Node::Expanded {
                let mut children = history.processes(group.group, samples.clone());
                columns::sort(&mut children, column, descending);
                rows.extend(children.iter().map(|child| largest.table_row(child, Node::Child)));
            }
        }
        self.table.set_sort(column, descending);
        self.table.set_rows(rows);
    }

    /// Keeps the rows matching the search, best matches first.
    fn filter(&self, rows: &mut Vec<Row>) {
        let query = self.search.text();
        if query.trim().is_empty() {
            return;
        }
        let found = std::mem::take(rows);
        *rows = search::filter(found, |row| search::score(&query, &row.name));
    }

    /// Charts the selected row or, without selection, everything with the largest processes.
    fn refresh_charts(&self, history: &History, samples: &Range<usize>) {
        let row = self.table.selected();
        self.show_all.set_enabled(row.is_some());
        let title = row.map_or("All processes".into(), |row| history.describe(row));

        let span = Span {
            capacity: if self.timeline.selection().is_some() { samples.len() } else { history.capacity() },
            end_age: (history.all().end - samples.end) as u32 * TICK_SECONDS,
        };
        let series = history.series(row, samples.clone());
        for (resource, chart) in Resource::ALL.into_iter().zip(&self.charts) {
            let line = |&channel: &Channel| series.iter().map(|amounts| amounts[channel]).collect();
            let lines = resource.channels().iter().map(line).collect();
            chart.set(span, format!("{} - {title}", resource.title()), lines);
        }
    }

    /// Largest processes at one point of a chart, among those of the selected row if any.
    fn describe_point(&self, resource: Resource, point: usize) -> Vec<String> {
        let top = self.with_history(|history| {
            let sample = self.selected_samples(history).start + point;
            history.top(resource, TOP_COUNT, sample, self.table.selected())
        });
        top.into_iter().map(|(name, amount)| format!("{}  {name}", resource.format(amount))).collect()
    }
}

/// Reactions to the user.
impl State {
    fn command(&self, id: u16) {
        match id {
            TIMELINE => {
                self.freeze();
                self.real_time.set_enabled(true);
                // Mouse moves come before timers: only the latest selection is computed.
                self.window.start_timer(SELECTION_DELAY_MS);
                return;
            }
            PAUSE if self.pause.is_checked() => self.freeze(),
            PAUSE | REAL_TIME => self.return_to_real_time(),
            SHOW_ALL => self.table.select(None),
            CLEAR => {
                self.history.borrow_mut().clear();
                self.return_to_real_time();
            }
            _ => {}
        }
        self.refresh();
    }

    /// Stops following new samples, which keep being recorded.
    fn freeze(&self) {
        if self.frozen.borrow().is_none() {
            let copy = self.history.borrow().clone();
            self.frozen.replace(Some(copy));
        }
        self.pause.set_checked(true);
    }

    fn return_to_real_time(&self) {
        self.frozen.replace(None);
        self.pause.set_checked(false);
        self.timeline.clear_selection();
    }

    fn table_event(&self, event: TableEvent<Key>) {
        match event {
            TableEvent::RightClicked(key) => return self.show_menu(key),
            TableEvent::Toggled(Key::Name(name)) => {
                let mut expanded = self.expanded.borrow_mut();
                if !expanded.remove(&name) {
                    expanded.insert(name);
                }
            }
            TableEvent::ColumnClicked(column) => {
                let (current, descending) = self.sort.get();
                // Numbers are more useful from the largest, names from A.
                let descending = if column == current { !descending } else { column > COLUMN_PID };
                self.sort.set((column, descending));
            }
            // The selection has its own event.
            TableEvent::CellClicked(..) | TableEvent::DoubleClicked(_) => return,
            TableEvent::Toggled(Key::Process(_)) | TableEvent::SelectionChanged => {}
        }
        self.refresh();
    }

    fn show_menu(&self, key: Key) {
        // The menu and dialogs are modal: the history must not stay borrowed.
        let members = self.with_history(|history| history.members(key));
        // Nothing can be done about memory outside processes.
        let Some(first) = members.first().filter(|member| member.pid != system::PID) else { return };
        let running: Vec<&Member> = members.iter().filter(|member| member.is_running).collect();
        let path = members.iter().find_map(|member| member.path.clone());

        let end_label = match running.len() {
            0 | 1 => "End process".into(),
            count => format!("End {count} processes"),
        };
        let items = [
            (end_label.as_str(), !running.is_empty()),
            ("Open file location", path.is_some()),
            ("Show startup command", true),
        ];
        match (menu::popup(self.window, &items), path) {
            (Some(0), _) => end_processes(self.window, &running),
            (Some(1), Some(path)) => shell::open_location(&path),
            (Some(2), _) => {
                let title = format!("Startup command - {}", first.name);
                text_window::open(self.window, &title, &text::commands(&members));
            }
            _ => {}
        }
    }
}

/// The timeline has one slot per sample, the newest on the right.
fn first_slot(history: &History) -> usize {
    history.capacity() - history.all().end
}

fn end_processes(owner: Window, processes: &[&Member]) {
    let Some(first) = processes.first() else { return };
    let question = match processes.len() {
        1 => format!("End {} (PID {})?", first.name, first.pid),
        count => format!("End the {count} running {} processes?", first.name),
    };
    if !dialog::confirm(Some(owner), &format!("{question}\nUnsaved work in it will be lost.")) {
        return;
    }
    // Ending one process of a program often makes the others end by themselves: not an error.
    let end = |member: &&Member| match process::end(member.pid, member.created) {
        Err(process::EndError::Failed(reason)) => Some(format!("PID {}: {reason}", member.pid)),
        Ok(()) | Err(process::EndError::AlreadyEnded) => None,
    };
    let errors: Vec<String> = processes.iter().filter_map(end).collect();
    if !errors.is_empty() {
        dialog::error(owner, &format!("Could not end {}:\n{}", first.name, errors.join("\n")));
    }
}

fn new_chart(parent: Window, resource: Resource, state: Weak<State>) -> Chart {
    let details = move |point| state.upgrade().map_or(Vec::new(), |state| state.describe_point(resource, point));
    let style = ChartStyle {
        interval: TICK_SECONDS,
        lines: resource.channels().iter().map(|channel| channel.name()).collect(),
        minimum_scale: resource.minimum_scale(),
        format: Box::new(move |amount| resource.format(amount)),
        details: Box::new(details),
    };
    Chart::new(parent, style)
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Resized => {
                self.layout();
                // The number of cells in the timeline depends on its width.
                self.refresh();
            }
            Event::Command(id) => self.command(id),
            Event::Timer => {
                self.window.stop_timer();
                self.refresh_selection();
            }
            Event::Notify(notification) => {
                if let Some(event) = self.table.notify(notification) {
                    self.table_event(event);
                }
            }
            Event::DpiChanged => self.apply_font(),
            Event::ThemeChanged => self.apply_theme(),
            _ => {}
        }
    }
}
