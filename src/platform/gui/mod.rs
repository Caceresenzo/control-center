//! Safe windows, drawing and native controls. Knows nothing about what the app shows.

mod appearance;
mod area;
mod canvas;
pub mod controls;
mod event;
mod file_dialog;
mod images;
mod menu;
mod message_loop;
mod tray_icon;
mod window;

pub use appearance::{is_dark, start, Colors};
pub use area::{Area, Color, Point, Rect};
#[cfg(test)]
pub use canvas::render;
pub use canvas::{Align, Canvas, Font};
pub use event::{Cursor, Event, Handler, Notification, TrayClick};
pub use file_dialog::{choose_folder, choose_program};
pub use images::{Icon, ImageList};
pub use menu::{ItemState, Menu};
pub use message_loop::{quit, run, run_modal, Waker, ENTER, ESCAPE};
pub use tray_icon::TrayIcon;
pub use window::{Frame, Window};
