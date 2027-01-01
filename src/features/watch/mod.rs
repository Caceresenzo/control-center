//! Makes the computer pleasant to watch something on: quiet fans, and normal screen colors.
//!
//! Lasts until the user turns it off, or the computer wakes up from sleep or hibernation.
//! The features concerned do the work, in `Feature::watching_changed`.

use crate::app::{Cx, Feature, MenuItem, SystemEvent};

const IS_ON: &str = "is_on";

#[derive(Default)]
pub struct Watch {
    is_on: bool,
}

impl Watch {
    fn set(&mut self, cx: &Cx, is_on: bool) {
        self.is_on = is_on;
        cx.set(IS_ON, is_on);
        cx.set_watching(is_on);
    }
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

    fn system_event(&mut self, cx: &Cx, event: SystemEvent) {
        if event == SystemEvent::Resumed && self.is_on {
            self.set(cx, false);
        }
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        vec![MenuItem::Action { id: 0, label: "Watch Content Mode".into(), checked: self.is_on }]
    }

    fn command(&mut self, cx: &Cx, _id: u8) {
        self.set(cx, !self.is_on);
    }
}
