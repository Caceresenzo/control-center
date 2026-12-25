//! The settings window: one page per feature, built from their descriptions.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::field::Field;
use super::{Setting, Values};
use crate::app::host::Host;
use crate::ui::{dialog, Button, Control, Event, Font, Frame, Handler, Tree, Window};

const APPLY: u16 = 1;
const CLOSE: u16 = 2;
const FIELD: u16 = 3;

/// Programs start and end: their lists are updated regularly.
const REFRESH_MS: u32 = 2000;

/// Lengths in 1/96 inch.
const MARGIN: i32 = 16;
const TREE_WIDTH: i32 = 150;
const PAGE_WIDTH: i32 = 460;
const PAGE_HEIGHT: i32 = 330;
const BUTTONS_WIDTH: i32 = 200;
const BUTTON_HEIGHT: i32 = 28;

/// Settings of a feature.
pub struct PageContent {
    /// Position of the feature in the host.
    pub feature: usize,
    pub title: &'static str,
    pub settings: Vec<Setting>,
}

struct Page {
    feature: usize,
    fields: Vec<Field>,
}

impl Page {
    fn new(window: Window, content: PageContent) -> Self {
        let fields = content.settings.into_iter().map(|setting| Field::new(window, FIELD, setting)).collect();
        Self { feature: content.feature, fields }
    }

    fn values(&self) -> Values {
        Values(self.fields.iter().map(Field::value).collect())
    }

    fn is_changed(&self) -> bool {
        self.fields.iter().any(Field::is_changed)
    }
}

struct State {
    host: Rc<Host>,
    window: Window,
    tree: Tree,
    pages: Vec<Page>,
    current: Cell<usize>,
    apply: Button,
    close: Button,
    font: RefCell<Option<Font>>,
}

/// Its content is dropped when the user closes the window.
pub struct SettingsWindow(Weak<State>);

impl SettingsWindow {
    pub fn open(host: Rc<Host>, contents: Vec<PageContent>) -> Self {
        let window = Window::top_level("Control Center settings", Frame::Fixed, None);
        let titles: Vec<&str> = contents.iter().map(|content| content.title).collect();
        let state = Rc::new(State {
            host,
            window,
            tree: Tree::new(window, &titles),
            pages: contents.into_iter().map(|content| Page::new(window, content)).collect(),
            current: Cell::new(0),
            apply: Button::new(window, APPLY, "Apply"),
            close: Button::new(window, CLOSE, "Close"),
            font: RefCell::default(),
        });
        // Last, so that filling the controls does not count as a change.
        window.attach(state.clone());

        state.apply_font();
        state.apply_theme();
        state.tree.select(0);
        state.show_page(0);
        state.update_buttons();
        // Triggers the layout.
        let (width, height) = (3 * MARGIN + TREE_WIDTH + PAGE_WIDTH, 3 * MARGIN + PAGE_HEIGHT + BUTTON_HEIGHT);
        let (width, height) = window.with_frame(window.scale(width), window.scale(height));
        window.resize(width, height);
        window.start_timer(REFRESH_MS);
        window.activate();
        Self(Rc::downgrade(&state))
    }

    /// Returns `false` if the user closed it.
    pub fn activate(&self) -> bool {
        self.0.upgrade().inspect(|state| state.window.activate()).is_some()
    }
}

impl State {
    fn fields(&self) -> impl Iterator<Item = &Field> {
        self.pages.iter().flat_map(|page| &page.fields)
    }

    fn page(&self) -> Option<&Page> {
        self.pages.get(self.current.get())
    }

    fn apply_font(&self) {
        let font = Font::for_window(self.window);
        self.fields().for_each(|field| field.set_font(&font));
        self.tree.set_font(&font);
        self.apply.set_font(&font);
        self.close.set_font(&font);
        // Frees the previous one, once nothing uses it.
        self.font.replace(Some(font));
    }

    fn apply_theme(&self) {
        self.fields().for_each(Field::apply_theme);
        self.tree.apply_theme();
        self.apply.apply_theme();
        self.close.apply_theme();
        self.window.apply_theme();
    }

    fn layout(&self) {
        let (content, footer) = self.window.area().inset(MARGIN).split_bottom(BUTTON_HEIGHT, MARGIN);
        let (tree, page_area) = content.split_left(TREE_WIDTH, MARGIN);
        self.tree.place(tree);
        for page in &self.pages {
            page.fields.iter().fold(page_area, |area, field| field.place(area));
        }
        let (_, buttons) = footer.split_right(BUTTONS_WIDTH, 0);
        let [apply, close] = buttons.columns(10);
        self.apply.place(apply);
        self.close.place(close);
    }

    fn show_page(&self, shown: usize) {
        self.current.set(shown);
        // Previews only last while their page is shown. Changes not applied yet are kept.
        self.host.end_preview();
        if let Some(page) = self.page().filter(|page| page.is_changed()) {
            self.host.preview_settings(page.feature, &page.values());
        }
        self.describe_values();
        for (index, page) in self.pages.iter().enumerate() {
            page.fields.iter().for_each(|field| field.set_visible(index == shown));
        }
    }

    /// On the current page only, as looking for programs takes some time.
    fn describe_values(&self) {
        if let Some(page) = self.page() {
            page.fields.iter().for_each(Field::describe);
        }
    }

    fn is_changed(&self) -> bool {
        self.pages.iter().any(Page::is_changed)
    }

    fn update_buttons(&self) {
        let is_changed = self.is_changed();
        self.apply.set_enabled(is_changed);
        self.close.set_text(if is_changed { "Cancel" } else { "Close" });
    }

    fn command(&self, id: u16) {
        match id {
            APPLY => self.save(),
            CLOSE if self.is_changed() => self.restore(),
            CLOSE => self.window.destroy(),
            FIELD => {
                self.describe_values();
                self.update_buttons();
                if let Some(page) = self.page() {
                    self.host.preview_settings(page.feature, &page.values());
                }
            }
            _ => {}
        }
    }

    fn save(&self) {
        let mut errors = Vec::new();
        for page in self.pages.iter().filter(|page| page.is_changed()) {
            match self.host.save_settings(page.feature, &page.values()) {
                Ok(()) => page.fields.iter().for_each(Field::accept),
                Err(error) => errors.push(error),
            }
        }
        self.update_buttons();
        if !errors.is_empty() {
            dialog::error(self.window, &errors.join("\n"));
        }
    }

    /// Puts the saved values back on every page.
    fn restore(&self) {
        self.fields().for_each(Field::restore);
        self.host.end_preview();
        self.update_buttons();
    }
}

impl Handler for State {
    fn event(&self, event: Event) {
        match event {
            Event::Resized => self.layout(),
            Event::Command(id) => self.command(id),
            Event::Timer => self.describe_values(),
            Event::Notify(notification) => {
                self.fields().for_each(|field| field.notify(notification));
                if let Some(page) = self.tree.notify(notification) {
                    self.show_page(page);
                }
            }
            Event::DpiChanged => self.apply_font(),
            Event::ThemeChanged => self.apply_theme(),
            Event::Destroyed => self.host.end_preview(),
            _ => {}
        }
    }
}
