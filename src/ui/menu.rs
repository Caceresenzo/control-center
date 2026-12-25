//! Context menus. They block like a dialog.

use crate::platform::gui::{ItemState, Menu, Rect, Window};

/// Shows a menu at the mouse and returns the index of the choice. Each item is a label and
/// whether it is enabled.
pub fn popup(owner: Window, items: &[(&str, bool)]) -> Option<usize> {
    let menu = Menu::new();
    for (index, (label, is_enabled)) in items.iter().enumerate() {
        menu.add(index + 1, label, if *is_enabled { ItemState::Normal } else { ItemState::Unavailable });
    }
    menu.show(owner).checked_sub(1)
}

/// Shows options under a cell, given in screen coordinates, with a bullet on the current one.
/// Returns the index of the choice.
pub fn drop_down(owner: Window, cell: Rect, options: &[&str], current: usize) -> Option<usize> {
    let menu = Menu::new();
    for (index, label) in options.iter().enumerate() {
        menu.add(index + 1, label, if index == current { ItemState::Selected } else { ItemState::Normal });
    }
    menu.show_under(owner, cell).checked_sub(1)
}
