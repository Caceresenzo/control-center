//! Everything the app can do. To add a feature, create a directory implementing
//! [`Feature`] and register it in [`all`]; its order here is its order in the menu.

mod autoclose;
mod display;
mod fans;
mod hibernate;
mod leaks;
mod memory;
mod processes;
mod watch;

use crate::app::Feature;

pub fn all() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(display::Display::default()),
        Box::new(fans::Fans::default()),
        Box::new(memory::Memory::default()),
        Box::new(autoclose::AutoClose::default()),
        Box::new(leaks::Leaks::default()),
        Box::new(watch::Watch::default()),
        Box::new(hibernate::Hibernate::default()),
        Box::new(processes::Processes::default()),
    ]
}
