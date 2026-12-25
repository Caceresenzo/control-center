//! Notification area icon and its menu.

use super::feature::MenuItem;
use crate::platform::gui::{Align, Color, Font, Icon, ItemState, Menu, Rect, TrayIcon};
use crate::ui::Window;

const NAME: &str = "Control Center";

/// Percentages from which the icon warns the user.
const WARNING: u32 = 70;
const DANGER: u32 = 90;

const NORMAL_COLOR: Color = Color::new(0x1F5FAD);
const WARNING_COLOR: Color = Color::new(0xC25A00);
const DANGER_COLOR: Color = Color::new(0xC61B1B);
const TEXT_COLOR: Color = Color::new(0xFFFFFF);

/// Feature commands are `(index + 1) << 8 | id`, so they never collide with these.
const MENU_NONE: usize = 0;
const MENU_QUIT: usize = 1;
const MENU_SETTINGS: usize = 2;

pub struct Tray {
    icon: TrayIcon,
    percent: Option<u32>,
    status: String,
}

impl Tray {
    /// `window` receives the clicks.
    pub fn new(window: Window) -> Self {
        Self { icon: TrayIcon::new(window, draw_icon(None), NAME), percent: None, status: String::new() }
    }

    /// Shows the icon again after the taskbar restarted.
    pub fn show(&self) {
        self.icon.add();
    }

    pub fn remove(&self) {
        self.icon.remove();
    }

    pub fn notify(&mut self, text: &str) {
        self.icon.notify(NAME, text);
    }

    pub fn update(&mut self, percent: Option<u32>, status: &str) {
        if self.percent != percent {
            self.percent = percent;
            self.icon.set_icon(draw_icon(percent));
        }
        if self.status != status {
            self.status = status.into();
            self.icon.set_tooltip(status);
        }
    }
}

fn icon_color(percent: Option<u32>) -> Color {
    match percent {
        Some(DANGER..) => DANGER_COLOR,
        Some(WARNING..) => WARNING_COLOR,
        _ => NORMAL_COLOR,
    }
}

/// Draws the percentage as white digits on a colored square.
fn draw_icon(percent: Option<u32>) -> Icon {
    let size = Icon::small_size();
    let text = percent.map_or("C".into(), |value| value.min(99).to_string());
    let font = Font::bold("Tahoma", size * 3 / 4);
    Icon::draw(size, |canvas| {
        let area = Rect { left: 0, top: 0, right: size, bottom: size };
        canvas.fill(area, icon_color(percent));
        canvas.set_font(&font);
        canvas.text(&text, area, TEXT_COLOR, Align::Center);
    })
}

pub enum Choice {
    None,
    Settings,
    Quit,
    Command { feature: usize, id: u8 },
}

/// Shows the menu at the mouse, with one section per feature, and waits for a choice.
pub fn popup_menu(window: Window, sections: &[Vec<MenuItem>]) -> Choice {
    let menu = Menu::new();
    for (feature, items) in sections.iter().enumerate().filter(|(_, items)| !items.is_empty()) {
        add_items(&menu, feature, items);
        menu.add_separator();
    }
    menu.add(MENU_SETTINGS, "Settings...", ItemState::Normal);
    menu.add(MENU_QUIT, "Quit", ItemState::Normal);
    match menu.show(window) {
        MENU_NONE => Choice::None,
        MENU_QUIT => Choice::Quit,
        MENU_SETTINGS => Choice::Settings,
        command => Choice::Command { feature: (command >> 8) - 1, id: command as u8 },
    }
}

fn add_items(menu: &Menu, feature: usize, items: &[MenuItem]) {
    let command = |id: u8| ((feature + 1) << 8) | usize::from(id);
    let state = |is_set: bool, state: ItemState| if is_set { state } else { ItemState::Normal };
    for item in items {
        match item {
            MenuItem::Info(label) => menu.add(MENU_NONE, label, ItemState::Text),
            MenuItem::Action { id, label, checked } => {
                menu.add(command(*id), label, state(*checked, ItemState::Checked))
            }
            MenuItem::Choice { id, label, selected } => {
                menu.add(command(*id), label, state(*selected, ItemState::Selected));
            }
            MenuItem::Submenu { label, items } => {
                let submenu = Menu::new();
                add_items(&submenu, feature, items);
                menu.add_submenu(label, submenu);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_when_memory_runs_out() {
        let colors = [None, Some(69), Some(70), Some(89), Some(90), Some(100)].map(icon_color);
        let [normal, warning, danger] = [NORMAL_COLOR, WARNING_COLOR, DANGER_COLOR];
        assert_eq!(colors, [normal, normal, warning, warning, danger, danger]);
    }
}
