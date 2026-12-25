//! Popup menus. They block like a dialog.

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Rect, Window};
use crate::platform::wide;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    Normal,
    Checked,
    /// Chosen among several, with a bullet.
    Selected,
    Unavailable,
    /// Not to be chosen, but as readable as the others.
    Text,
}

pub struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        // Along with its submenus.
        unsafe { DestroyMenu(self.0) };
    }
}

impl Menu {
    pub fn new() -> Self {
        Self(unsafe { CreatePopupMenu() })
    }

    /// `id` is returned when the item is chosen. 0 means nothing was.
    pub fn add(&self, id: usize, label: &str, state: ItemState) {
        let flags = match state {
            ItemState::Normal | ItemState::Selected => MF_ENABLED,
            ItemState::Checked => MF_CHECKED,
            ItemState::Unavailable => MF_GRAYED,
            ItemState::Text => MF_DISABLED,
        };
        unsafe {
            let position = GetMenuItemCount(self.0) as u32;
            AppendMenuW(self.0, MF_STRING | flags, id, wide(label).as_ptr());
            if state == ItemState::Selected {
                CheckMenuRadioItem(self.0, position, position, position, MF_BYPOSITION);
            }
        }
    }

    pub fn add_submenu(&self, label: &str, submenu: Self) {
        unsafe { AppendMenuW(self.0, MF_POPUP, submenu.0 as usize, wide(label).as_ptr()) };
        // Now owned by this menu.
        std::mem::forget(submenu);
    }

    pub fn add_separator(&self) {
        unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, std::ptr::null()) };
    }

    /// Shows the menu at the mouse and returns the chosen identifier.
    pub fn show(self, owner: Window) -> usize {
        unsafe {
            let mut mouse = POINT { x: 0, y: 0 };
            GetCursorPos(&mut mouse);
            // Without this, the menu stays open when the user clicks elsewhere.
            SetForegroundWindow(owner.0);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            TrackPopupMenu(self.0, flags, mouse.x, mouse.y, 0, owner.0, std::ptr::null()) as usize
        }
    }

    /// Shows the menu under a rectangle of the screen, or above if there is no room.
    pub fn show_under(self, owner: Window, cell: Rect) -> usize {
        let around = TPMPARAMS { cbSize: size_of::<TPMPARAMS>() as u32, rcExclude: cell.raw() };
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_VERTICAL;
        unsafe { TrackPopupMenuEx(self.0, flags, cell.left, cell.bottom, owner.0, &around) as usize }
    }
}
