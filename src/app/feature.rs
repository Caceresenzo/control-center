//! The contract between the host and its features.

use std::fmt::Display;
use std::str::FromStr;

use super::host::Host;
use super::settings::{Setting, Values};
use super::store::{Migration, Section};

/// Interval between two `Feature::tick` calls.
pub const TICK_SECONDS: u32 = 2;

/// Outcome of a background job: a message for the user either way.
pub type JobResult = Result<String, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    /// The computer woke up from sleep or hibernation.
    Resumed,
    /// A monitor was added, removed or reconfigured.
    DisplayChanged,
}

/// Tray menu entry. `id`s are local to the feature.
pub enum MenuItem {
    /// Read-only text.
    Info(String),
    /// Calls `Feature::command` with `id`.
    Action {
        id: u8,
        label: String,
        checked: bool,
    },
    /// One option among several; `selected` shows a bullet.
    Choice {
        id: u8,
        label: String,
        selected: bool,
    },
    Submenu {
        label: String,
        items: Vec<MenuItem>,
    },
}

impl MenuItem {
    pub fn action(id: u8, label: impl Into<String>) -> Self {
        Self::Action { id, label: label.into(), checked: false }
    }
}

/// A self-contained part of the app, controlled from the tray menu.
///
/// All methods run on the UI thread, so they must return quickly and must not open modal
/// dialogs; use `Cx::spawn` for slow work and `Cx::notify` to tell the user something.
pub trait Feature {
    /// Stable identifier, also the name of its registry key.
    fn id(&self) -> &'static str;

    /// Entries for this feature's part of the tray menu. Called each time the menu opens.
    fn menu(&mut self) -> Vec<MenuItem> {
        Vec::new()
    }
    /// A menu entry was chosen.
    fn command(&mut self, _cx: &Cx, _id: u8) {}

    fn start(&mut self, _cx: &Cx) {}
    fn stop(&mut self, _cx: &Cx) {}
    /// Called every `TICK_SECONDS`.
    fn tick(&mut self, _cx: &Cx) {}
    fn system_event(&mut self, _cx: &Cx, _event: SystemEvent) {}
    /// A program came to the foreground for the first time since it started.
    fn program_opened(&mut self, _cx: &Cx, _path: &str) {}
    /// The user starts or stops watching something. Also called after `start` if they still are.
    fn watching_changed(&mut self, _cx: &Cx, _is_watching: bool) {}
    /// A job started with `Cx::spawn` ended.
    fn job_done(&mut self, _cx: &Cx, _result: JobResult) {}

    /// Name of the page in the settings window.
    fn title(&self) -> &'static str {
        self.id()
    }
    /// Settings with their current values. The page only exists if there are some.
    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }
    /// The user is changing the settings, without having saved them yet.
    fn preview_settings(&mut self, _cx: &Cx, _values: &Values) {}
    /// Validates, stores and applies the settings.
    fn save_settings(&mut self, _cx: &Cx, _values: &Values) -> Result<(), String> {
        Ok(())
    }
    /// The user left the page or closed the window: undoes what was only previewed.
    fn end_preview(&mut self, _cx: &Cx) {}
    /// Upgrades of the stored settings, run before `start`. See `store`.
    fn migrations(&self) -> &'static [Migration] {
        &[]
    }

    /// The user left-clicked the tray icon. Return `true` if handled.
    fn activate(&mut self) -> bool {
        false
    }
    /// The user middle-clicked the tray icon. Return `true` if handled.
    fn middle_click(&mut self, _cx: &Cx) -> bool {
        false
    }
    /// A line for the tray icon tooltip.
    fn tray_status(&self) -> Option<String> {
        None
    }
    /// Percentage drawn on the tray icon. The first feature returning one wins.
    fn tray_percent(&self) -> Option<u32> {
        None
    }
}

/// Access to the host, scoped to one feature.
pub struct Cx<'a> {
    pub(super) host: &'a Host,
    pub(super) index: usize,
    pub(super) section: Section,
}

impl Cx<'_> {
    /// Reads one of this feature's settings.
    pub fn get<T: FromStr>(&self, key: &str) -> Option<T> {
        self.section.get(key)
    }

    /// Stores one of this feature's settings.
    pub fn set(&self, key: &str, value: impl Display) {
        self.section.set(key, value);
    }

    pub fn get_list(&self, key: &str) -> Option<Vec<String>> {
        self.section.get_list(key)
    }

    pub fn set_list(&self, key: &str, values: &[String]) {
        self.section.set_list(key, values);
    }

    /// Shows a desktop notification.
    pub fn notify(&self, text: &str) {
        self.host.notify(text);
    }

    /// Calls `Feature::watching_changed` on every feature, once this one returns.
    pub fn set_watching(&self, is_watching: bool) {
        self.host.set_watching(is_watching);
    }

    /// Runs `job` on another thread, then calls `Feature::job_done` on the UI thread.
    pub fn spawn(&self, job: impl FnOnce() -> JobResult + Send + 'static) {
        self.host.spawn(self.index, job);
    }
}
