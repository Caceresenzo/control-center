//! Makes the computer pleasant to watch something on: quiet fans, and normal screen colors.
//!
//! The features concerned do the work, in `Feature::watching_changed`.

use crate::app::{Cx, Feature, MenuItem};

const IS_ON: &str = "is_on";

#[derive(Default)]
pub struct Watch {
    is_on: bool,
}

impl Feature for Watch {
    fn id(&self) -> &'static str {
        "watch"
    }

    fn start(&mut self, cx: &Cx) {
        self.is_on = cx.get(IS_ON).unwrap_or(false);
        if self.is_on {
            cx.set_watching(true);
        }
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        vec![MenuItem::Action { id: 0, label: "Watch Content Mode".into(), checked: self.is_on }]
    }

    fn command(&mut self, cx: &Cx, _id: u8) {
        self.is_on = !self.is_on;
        cx.set(IS_ON, self.is_on);
        cx.set_watching(self.is_on);
    }
}
