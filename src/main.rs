//! Control Center: a tiny tray app made of independent features.
//!
//! * `app`      - the host: event loop, tray icon and menu, settings
//! * `features` - one directory per feature, registered in `features::all`
//! * `platform` - everything that calls Windows, and the only `unsafe` code
//! * `ui`       - what the windows of the app and its features are made of
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod app;
mod features;
#[allow(unsafe_code)]
mod platform;
mod ui;

fn main() {
    app::run();
}
