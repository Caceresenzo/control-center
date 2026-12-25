//! Small program icons, loaded the first time they are shown.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::platform::gui::{Color, Icon, ImageList};

/// Icon of a program in an image list.
#[derive(Clone, Copy)]
pub struct ProgramIcon {
    pub index: i32,
    /// Average color.
    pub color: Color,
}

const DEFAULT_ICON: ProgramIcon = ProgramIcon { index: 0, color: Color::new(0x909090) };

#[derive(Default)]
pub struct IconCache {
    images: RefCell<Option<ImageList>>,
    size: Cell<i32>,
    icons: RefCell<HashMap<Rc<str>, ProgramIcon>>,
}

impl IconCache {
    /// Starts again with an empty image list for icons of `size` pixels.
    pub fn reset(&self, size: i32) -> ImageList {
        let images = ImageList::of_icons(size);
        self.images.replace(Some(images.clone()));
        self.size.set(size);
        self.icons.borrow_mut().clear();
        images
    }

    pub fn images(&self) -> Option<ImageList> {
        self.images.borrow().clone()
    }

    /// Icon of the program at `path`.
    pub fn get(&self, path: Option<&Rc<str>>) -> ProgramIcon {
        let Some(path) = path else { return DEFAULT_ICON };
        if let Some(&icon) = self.icons.borrow().get(path) {
            return icon;
        }
        let icon = self.load(path).unwrap_or(DEFAULT_ICON);
        self.icons.borrow_mut().insert(path.clone(), icon);
        icon
    }

    fn load(&self, path: &str) -> Option<ProgramIcon> {
        let size = self.size.get();
        let icon = Icon::of_program(path, size)?;
        let index = self.images.borrow().as_ref()?.add(&icon)?;
        Some(ProgramIcon { index, color: icon.average_color(size).unwrap_or(DEFAULT_ICON.color) })
    }
}
