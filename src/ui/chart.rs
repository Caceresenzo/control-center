//! Line chart of one value over time, with a crosshair to read any point.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{theme, Control, Event, Font, Handler, Window};
use crate::platform::gui::{Align, Canvas, Color, Point, Rect};

struct State {
    window: Window,
    title: RefCell<String>,
    /// Points of each line, oldest first. All lines have the same number.
    lines: RefCell<Vec<Vec<f32>>>,
    style: ChartStyle,
    span: Cell<Span>,
    font: RefCell<Option<Font>>,
    /// Horizontal position of the mouse.
    hover: Cell<Option<i32>>,
}

/// What does not change during the life of a chart.
pub struct ChartStyle {
    /// Seconds between two points.
    pub interval: u32,
    /// Name of each line, shown in the legend if there are several. At most as many as in `Palette::lines`.
    pub lines: Vec<&'static str>,
    /// Smallest value at the top of the scale.
    pub minimum_scale: f32,
    pub format: Box<dyn Fn(f32) -> String>,
    /// Lines of text shown when hovering a point. Called with its index.
    pub details: Box<dyn Fn(usize) -> Vec<String>>,
}

/// Time covered by a chart.
#[derive(Clone, Copy)]
pub struct Span {
    /// Number of points across the full width.
    pub capacity: usize,
    /// Age of the right edge, in seconds.
    pub end_age: u32,
}

pub struct Chart(Rc<State>);

impl Chart {
    pub fn new(parent: Window, style: ChartStyle) -> Self {
        let window = Window::canvas(parent, 0);
        let state = Rc::new(State {
            window,
            title: RefCell::default(),
            lines: RefCell::default(),
            style,
            span: Cell::new(Span { capacity: 2, end_age: 0 }),
            font: RefCell::default(),
            hover: Cell::new(None),
        });
        window.attach(state.clone());
        Self(state)
    }

    pub fn set(&self, span: Span, title: String, lines: Vec<Vec<f32>>) {
        self.0.span.set(span);
        self.0.title.replace(title);
        self.0.lines.replace(lines);
        self.0.window.redraw();
    }
}

impl Control for Chart {
    fn window(&self) -> Window {
        self.0.window
    }

    fn set_font(&self, font: &Font) {
        self.0.font.replace(Some(font.clone()));
        self.0.window.redraw();
    }

    /// Painted with the current theme each time.
    fn apply_theme(&self) {}
}

/// Smallest "round" number (1, 2 or 5 times a power of ten) not below `value` nor `minimum`.
fn round_up(value: f32, minimum: f32) -> f32 {
    let value = value.max(minimum);
    let magnitude = 10f32.powf(value.log10().floor());
    [1.0, 2.0, 5.0, 10.0].map(|step| step * magnitude).into_iter().find(|&step| step >= value).unwrap_or(value)
}

pub fn format_age(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, 0) => "now".into(),
        (0, seconds) => format!("{seconds} s ago"),
        (minutes, 0) => format!("{minutes} min ago"),
        (minutes, seconds) => format!("{minutes} min {seconds} s ago"),
    }
}

impl State {
    /// Index of the point under the mouse, in a chart `width` pixels wide.
    fn hovered_point(&self, width: i32) -> Option<usize> {
        let last = self.lines.borrow().first()?.len().checked_sub(1)?;
        let capacity = self.span.get().capacity.max(2);
        let step = (width - 1) as f32 / (capacity - 1) as f32;
        let slot = (self.hover.get()? as f32 / step).round().max(0.0) as usize;
        Some(slot.saturating_sub(capacity.saturating_sub(last + 1)).min(last))
    }

    fn paint(&self, canvas: &Canvas, bounds: Rect) {
        let colors = theme::palette();
        let px = |length| self.window.scale(length);
        let lines = self.lines.borrow();
        let count = lines.first().map_or(0, Vec::len);
        let Span { capacity, end_age } = self.span.get();
        let capacity = capacity.max(2);
        if let Some(font) = self.font.borrow().as_ref() {
            canvas.set_font(font);
        }
        canvas.fill(bounds, colors.surface);

        let line_height = px(18);
        let plot = Rect { top: line_height + px(6), bottom: bounds.bottom - line_height, ..bounds };
        let (width, height) = (plot.width() - 1, plot.height());
        let maximum = round_up(lines.iter().flatten().copied().fold(0.0, f32::max), self.style.minimum_scale);
        let step = width as f32 / (capacity - 1) as f32;
        let first = capacity.saturating_sub(count);
        let position = |line: &[f32], index: usize| Point {
            x: plot.left + ((first + index) as f32 * step) as i32,
            y: plot.bottom - (line[index] / maximum * height as f32) as i32,
        };

        for y in [plot.top, plot.top + height / 2, plot.bottom] {
            canvas.fill(Rect { top: y, bottom: y + 1, ..plot }, colors.grid);
        }
        if count > 1 {
            for (line, color) in lines.iter().zip(colors.lines) {
                let points: Vec<Point> = (0..count).map(|index| position(line, index)).collect();
                canvas.line(&points, px(2), color);
            }
        }

        let hovered = self.hovered_point(bounds.right);
        if let Some(index) = hovered {
            let x = position(&lines[0], index).x;
            canvas.fill(Rect { left: x, right: x + 1, ..plot }, colors.secondary_text);
            for (line, color) in lines.iter().zip(colors.lines) {
                canvas.dot(position(line, index), px(4), color, colors.surface);
            }
        }

        // Header: the title, then the values under the mouse or the latest ones.
        let header = Rect { bottom: line_height, ..bounds };
        let mut title_area = header;
        if let Some(index) = hovered.or(count.checked_sub(1)) {
            let values: Vec<f32> = lines.iter().map(|line| line[index]).collect();
            let age = end_age + (count - 1 - index) as u32 * self.style.interval;
            title_area.right = self.draw_values(canvas, header, &values, &format_age(age), px(4)) - px(8);
        }
        canvas.text(&self.title.borrow(), title_area, colors.text, Align::LeftShortened);

        let footer = Rect { top: plot.bottom + px(2), ..bounds };
        let start_age = end_age + capacity as u32 * self.style.interval;
        canvas.text(&format_age(start_age), footer, colors.secondary_text, Align::Left);
        canvas.text(&format_age(end_age), footer, colors.secondary_text, Align::Right);
        let scale = Rect { top: plot.top + px(1), bottom: plot.top + line_height, ..plot };
        canvas.text(&(self.style.format)(maximum), scale, colors.secondary_text, Align::Left);

        // Last, to cover the rest.
        if let Some(index) = hovered {
            let details = (self.style.details)(index);
            if !details.is_empty() {
                let area = Rect { bottom: bounds.bottom, ..plot };
                draw_details(canvas, &details, position(&lines[0], index).x, area, px(18), px(8));
            }
        }
    }

    /// Draws values on the right of the header, with a legend if there are several lines.
    /// Returns where they start.
    fn draw_values(&self, canvas: &Canvas, mut area: Rect, values: &[f32], age: &str, gap: i32) -> i32 {
        let colors = theme::palette();
        let mut write = |text: &str, legend: Option<Color>| {
            area.right -= canvas.text(text, area, colors.text, Align::Right);
            if let Some(color) = legend {
                area.right -= 2 * gap;
                let center = Point { x: area.right, y: (area.top + area.bottom) / 2 };
                canvas.dot(center, gap, color, colors.surface);
                area.right -= 4 * gap;
            }
        };
        if let [value] = values {
            write(&format!("{age}: {}", (self.style.format)(*value)), None);
        } else {
            for ((value, name), color) in values.iter().zip(&self.style.lines).zip(colors.lines).rev() {
                write(&format!("{name} {}", (self.style.format)(*value)), Some(color));
            }
            write(&format!("{age}:"), None);
        }
        area.right
    }

    fn hover(&self, x: Option<i32>) {
        let width = self.window.bounds().right;
        let previous = self.hovered_point(width);
        self.hover.set(x);
        // Most moves stay on the same point: nothing to redraw.
        if self.hovered_point(width) != previous {
            self.window.redraw();
        }
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Paint(canvas) => self.paint(canvas, self.window.bounds()),
            Event::MouseMoved(at) => self.hover(Some(at.x)),
            Event::MouseLeft => self.hover(None),
            _ => {}
        }
    }
}

/// Draws a box of text beside the crosshair, on the side with more room.
fn draw_details(canvas: &Canvas, lines: &[String], x: i32, area: Rect, line_height: i32, margin: i32) {
    let colors = theme::palette();
    let width = lines.iter().map(|line| canvas.measure(line)).max().unwrap_or(0) + 2 * margin;
    let left = if x > (area.left + area.right) / 2 { x - margin - width } else { x + margin };
    let height = lines.len() as i32 * line_height + margin;
    // Over the title rather than cut at the bottom.
    let top = (area.top + margin / 2).min(area.bottom - height).max(0);
    let frame = Rect { left, top, right: left + width, bottom: top + height };
    canvas.fill(frame, colors.secondary_text);
    canvas.fill(frame.inset(1), colors.surface);
    for (index, line) in lines.iter().enumerate() {
        let top = top + margin / 2 + index as i32 * line_height;
        let area = Rect { left: left + margin, top, right: frame.right, bottom: top + line_height };
        canvas.text(line, area, colors.text, Align::Left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::gui;

    #[test]
    fn rounds_the_scale_up() {
        assert_eq!(
            [0.0, 0.3, 3.0, 50.0, 51.0, 1300.0].map(|value| round_up(value, 1.0)),
            [1.0, 1.0, 5.0, 50.0, 100.0, 2000.0]
        );
        assert_eq!([0.0, 0.3].map(|value| round_up(value, 0.1)), [0.1, 0.5]);
    }

    #[test]
    fn formats_ages() {
        assert_eq!([0, 8, 120, 150].map(format_age), ["now", "8 s ago", "2 min ago", "2 min 30 s ago"]);
    }

    fn style(lines: &[&'static str], details: Vec<&'static str>) -> ChartStyle {
        ChartStyle {
            interval: 2,
            lines: lines.to_vec(),
            minimum_scale: 1.0,
            format: Box::new(|value| format!("{value:.1} MB/s")),
            details: Box::new(move |_| details.iter().map(|line| line.to_string()).collect()),
        }
    }

    const WIDTH: i32 = 420;
    const HEIGHT: i32 = 165;

    /// A chart in a hidden window, to destroy at the end.
    fn new_chart(style: ChartStyle) -> (Window, Chart) {
        let parent = Window::hidden("ControlCenterChartTest");
        (parent, Chart::new(parent, style))
    }

    fn render(chart: &Chart, hover: Option<i32>) -> Vec<u32> {
        chart.0.hover.set(hover);
        let bounds = Rect { left: 0, top: 0, right: WIDTH, bottom: HEIGHT };
        gui::render(WIDTH, HEIGHT, |canvas| chart.0.paint(canvas, bounds))
    }

    #[test]
    fn small_moves_stay_on_the_same_point() {
        let (parent, chart) = new_chart(style(&["CPU"], Vec::new()));
        chart.set(Span { capacity: 11, end_age: 0 }, String::new(), vec![vec![0.0; 5]]);
        // Points are 10 pixels apart, the first one at 60.
        let point = |x| {
            chart.0.hover.set(x);
            chart.0.hovered_point(101)
        };
        assert_eq!([Some(58), Some(63), Some(68), Some(100)].map(point), [Some(0), Some(0), Some(1), Some(4)]);
        assert_eq!([None, Some(0)].map(point), [None, Some(0)]);
        parent.destroy();
    }

    #[test]
    fn hovering_shows_details_beside_the_crosshair() {
        let details = vec!["12.0 MB/s  chrome.exe", "3.0 MB/s  Code.exe"];
        let (parent, chart) = new_chart(style(&["Read", "Write"], details));
        chart.set_font(&Font::for_window(parent));
        let points: Vec<f32> = (0..150).map(|i| 10.0 + (i % 30) as f32).collect();
        let opposite = points.iter().map(|point| 45.0 - point).collect();
        chart.set(Span { capacity: 150, end_age: 0 }, "Disk - All processes".into(), vec![points, opposite]);

        let (plain, hovered) = (render(&chart, None), render(&chart, Some(300)));
        let changed = |columns: std::ops::Range<i32>| {
            // Leaves out the header, which always shows a value on the right.
            let pixels = (WIDTH * HEIGHT / 4) as usize..plain.len();
            pixels.filter(|&index| columns.contains(&(index as i32 % WIDTH)) && plain[index] != hovered[index]).count()
        };
        // On the right half, the box goes to the left of the crosshair.
        assert!(changed(150..290) > 500);
        assert_eq!(changed(320..WIDTH), 0);
        parent.destroy();
    }

    #[test]
    fn long_details_are_not_cut() {
        // Too tall to fit under the title.
        let (parent, chart) = new_chart(style(&["CPU"], vec!["1.0%  a.exe"; 8]));
        chart.set_font(&Font::for_window(parent));
        chart.set(Span { capacity: 2, end_age: 0 }, String::new(), vec![vec![1.0, 1.0]]);
        let pixels = render(&chart, Some(0));
        let border = theme::palette().secondary_text;
        let border = u32::from_be_bytes([0, border.red, border.green, border.blue]);
        // The lower edge of the box is on the last row.
        let last_row = &pixels[(WIDTH * (HEIGHT - 1)) as usize..];
        assert!(last_row.iter().filter(|&&pixel| pixel & 0xFFFFFF == border).count() > 50);
        parent.destroy();
    }
}
