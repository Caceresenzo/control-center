use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{WS_BORDER, WS_TABSTOP};

use super::Control;
use crate::platform::gui::appearance::{self, Colors, Style};
use crate::platform::gui::{Font, Notification, Window};
use crate::platform::wide;

/// In 1/96 inch.
const ITEM_HEIGHT: i32 = 22;

/// List of names joined by lines, one of which is selected.
pub struct Tree {
    window: Window,
    items: Vec<HTREEITEM>,
}

impl Tree {
    pub fn new(parent: Window, names: &[&str]) -> Self {
        super::load(ICC_TREEVIEW_CLASSES);
        let style = TVS_HASLINES | TVS_LINESATROOT | TVS_SHOWSELALWAYS | TVS_DISABLEDRAGDROP;
        let window = Window::control(parent, "SysTreeView32", "", WS_TABSTOP | WS_BORDER | style, 0);
        let insert = |(index, name): (usize, &&str)| unsafe {
            let mut text = wide(name);
            let mut item: TVINSERTSTRUCTW = std::mem::zeroed();
            item.hInsertAfter = TVI_LAST;
            item.Anonymous.item.mask = TVIF_TEXT | TVIF_PARAM;
            item.Anonymous.item.pszText = text.as_mut_ptr();
            item.Anonymous.item.lParam = index as isize;
            window.send(TVM_INSERTITEMW, 0, &raw const item as isize) as HTREEITEM
        };
        Self { window, items: names.iter().enumerate().map(insert).collect() }
    }

    pub fn select(&self, index: usize) {
        if let Some(&item) = self.items.get(index) {
            unsafe { self.window.send(TVM_SELECTITEM, TVGN_CARET as usize, item) };
        }
    }

    /// Returns the index of the name the user selected, if this is what `notification` is about.
    pub fn notify(&self, notification: &Notification) -> Option<usize> {
        let is_selection = notification.is_from(self.window) && notification.code() == TVN_SELCHANGEDW;
        // SAFETY: the structure documented for this code.
        is_selection.then(|| unsafe { (*notification.content::<NMTREEVIEWW>()).itemNew.lParam as usize })
    }
}

impl Control for Tree {
    fn window(&self) -> Window {
        self.window
    }

    fn set_font(&self, font: &Font) {
        self.window.set_font(font);
        unsafe { self.window.send(TVM_SETITEMHEIGHT, self.window.scale(ITEM_HEIGHT) as usize, 0) };
    }

    fn apply_theme(&self) {
        appearance::apply_to_control(self.window, Style::Default);
        let Colors { surface, text, secondary_text } = appearance::colors();
        for (message, color) in
            [(TVM_SETBKCOLOR, surface), (TVM_SETTEXTCOLOR, text), (TVM_SETLINECOLOR, secondary_text)]
        {
            unsafe { self.window.send(message, 0, color.raw() as isize) };
        }
    }
}
