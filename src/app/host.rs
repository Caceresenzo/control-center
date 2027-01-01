//! Owns the features and drives them for the app's lifetime, from a hidden window.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{self, Receiver, Sender};

use super::feature::{Cx, Feature, JobResult, MenuItem, SystemEvent, TICK_SECONDS};
use super::foreground::Watcher;
use super::settings::{PageContent, SettingsWindow, Values};
use super::store::{self, Section};
use super::tray::{self, Choice, Tray};
use crate::platform::gui::{self, TrayClick};
use crate::ui::{theme, Event, Handler, Window};

/// Also identifies the running instance. Debug builds can run next to the installed app.
const NAME: &str = if cfg!(debug_assertions) { "ControlCenterHostDebug" } else { "ControlCenterHost" };

/// Position of a feature, and what its job returned.
type FinishedJob = (usize, JobResult);

pub struct Host {
    /// For the windows it opens.
    this: Weak<Host>,
    window: Window,
    features: RefCell<Vec<Box<dyn Feature>>>,
    tray: RefCell<Tray>,
    settings: RefCell<Option<SettingsWindow>>,
    foreground: RefCell<Watcher>,
    /// What features must be told, once none is borrowed.
    new_watching: Cell<Option<bool>>,
    finished_jobs: Receiver<FinishedJob>,
    /// Copied to each job.
    job_sender: Sender<FinishedJob>,
}

/// Runs the app until the user quits. Does nothing if it is already running.
pub fn run() {
    if Window::exists(NAME) {
        return;
    }
    theme::start();
    let host = Host::new(Window::hidden(NAME));
    store::migrate_root();
    host.for_each(|feature, cx| {
        cx.section.migrate(feature.migrations());
        feature.start(cx);
    });
    host.tell_watching();
    host.update_tray();
    host.window.attach(host.clone());
    host.window.start_timer(TICK_SECONDS * 1000);
    gui::run();
}

impl Host {
    fn new(window: Window) -> Rc<Self> {
        let (job_sender, finished_jobs) = mpsc::channel();
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            window,
            features: RefCell::new(crate::features::all()),
            tray: RefCell::new(Tray::new(window)),
            settings: RefCell::default(),
            foreground: RefCell::default(),
            new_watching: Cell::default(),
            finished_jobs,
            job_sender,
        })
    }

    fn cx(&self, index: usize, feature: &dyn Feature) -> Cx<'_> {
        Cx { host: self, index, section: Section::of(feature.id()) }
    }

    fn for_each(&self, mut action: impl FnMut(&mut dyn Feature, &Cx)) {
        for (index, feature) in self.features.borrow_mut().iter_mut().enumerate() {
            let cx = self.cx(index, feature.as_ref());
            action(feature.as_mut(), &cx);
        }
    }

    fn with_feature<T>(&self, index: usize, action: impl FnOnce(&mut dyn Feature, &Cx) -> T) -> T {
        let feature = &mut self.features.borrow_mut()[index];
        let cx = self.cx(index, feature.as_ref());
        action(feature.as_mut(), &cx)
    }

    fn system_event(&self, event: SystemEvent) {
        self.for_each(|feature, cx| feature.system_event(cx, event));
        self.tell_watching();
    }

    fn tick(&self) {
        self.for_each(|feature, cx| feature.tick(cx));
        if let Some(path) = self.foreground.borrow_mut().opened() {
            self.for_each(|feature, cx| feature.program_opened(cx, &path));
        }
        self.update_tray();
    }

    pub(super) fn set_watching(&self, is_watching: bool) {
        self.new_watching.set(Some(is_watching));
    }

    fn tell_watching(&self) {
        if let Some(is_watching) = self.new_watching.take() {
            self.for_each(|feature, cx| feature.watching_changed(cx, is_watching));
        }
    }

    fn stop(&self) {
        self.for_each(|feature, cx| feature.stop(cx));
    }
}

/// Background jobs.
impl Host {
    pub(super) fn spawn(&self, feature: usize, job: impl FnOnce() -> JobResult + Send + 'static) {
        let (sender, waker) = (self.job_sender.clone(), self.window.waker());
        std::thread::spawn(move || {
            // Fails if the app is quitting: nobody is interested any more.
            if sender.send((feature, job())).is_ok() {
                waker.wake();
            }
        });
    }

    fn finish_jobs(&self) {
        while let Ok((feature, result)) = self.finished_jobs.try_recv() {
            self.with_feature(feature, |feature, cx| feature.job_done(cx, result));
        }
        self.update_tray();
    }
}

/// Tray icon.
impl Host {
    pub(super) fn notify(&self, text: &str) {
        self.tray.borrow_mut().notify(text);
    }

    fn update_tray(&self) {
        let features = self.features.borrow();
        let percent = features.iter().find_map(|feature| feature.tray_percent());
        let status: Vec<String> = features.iter().filter_map(|feature| feature.tray_status()).collect();
        self.tray.borrow_mut().update(percent, &status.join("\n"));
    }

    fn tray_clicked(&self, click: TrayClick) {
        match click {
            TrayClick::Left => {
                let handled = self.features.borrow_mut().iter_mut().any(|feature| feature.activate());
                if !handled {
                    self.show_menu();
                }
            }
            TrayClick::Middle => {
                let mut handled = false;
                self.for_each(|feature, cx| handled = handled || feature.middle_click(cx));
            }
            TrayClick::Right => self.show_menu(),
        }
    }

    fn show_menu(&self) {
        let sections: Vec<Vec<MenuItem>> = self.features.borrow_mut().iter_mut().map(|f| f.menu()).collect();
        // The menu is modal and timers keep running: no feature may be borrowed meanwhile.
        match tray::popup_menu(self.window, &sections) {
            Choice::Command { feature, id } => {
                self.with_feature(feature, |feature, cx| feature.command(cx, id));
                self.tell_watching();
                self.update_tray();
            }
            Choice::Settings => self.open_settings(),
            Choice::Quit => self.window.destroy(),
            Choice::None => {}
        }
    }
}

/// Settings window.
impl Host {
    fn open_settings(&self) {
        if self.settings.borrow().as_ref().is_some_and(SettingsWindow::activate) {
            return;
        }
        let mut pages = Vec::new();
        for (index, feature) in self.features.borrow().iter().enumerate() {
            pages.push(PageContent { feature: index, title: feature.title(), settings: feature.settings() });
        }
        pages.retain(|page| !page.settings.is_empty());
        if let Some(host) = self.this.upgrade() {
            let window = SettingsWindow::open(host, pages);
            self.settings.replace(Some(window));
        }
    }

    pub(super) fn preview_settings(&self, feature: usize, values: &Values) {
        self.with_feature(feature, |feature, cx| feature.preview_settings(cx, values));
    }

    /// Saves the settings of a feature, unless it refuses them.
    pub(super) fn save_settings(&self, feature: usize, values: &Values) -> Result<(), String> {
        let result = self.with_feature(feature, |feature, cx| {
            feature.save_settings(cx, values).map_err(|error| format!("{}: {error}", feature.title()))
        });
        self.update_tray();
        result
    }

    /// Undoes what was only previewed.
    pub(super) fn end_preview(&self) {
        self.for_each(|feature, cx| feature.end_preview(cx));
    }
}

impl Handler for Host {
    fn event(&self, event: Event) {
        match event {
            Event::Timer => self.tick(),
            Event::Woken => self.finish_jobs(),
            Event::Tray(click) => self.tray_clicked(click),
            Event::TaskbarCreated => self.tray.borrow().show(),
            Event::Resumed => self.system_event(SystemEvent::Resumed),
            Event::DisplayChanged => self.system_event(SystemEvent::DisplayChanged),
            Event::SessionEnding => self.stop(),
            Event::Destroyed => {
                self.stop();
                self.tray.borrow().remove();
                gui::quit();
            }
            _ => {}
        }
    }
}
