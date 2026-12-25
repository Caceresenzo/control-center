//! Records what every process consumed, to find out afterwards what slowed the computer down.

mod columns;
mod history;
mod resource;
mod system;
mod text;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use history::History;
use window::HistoryWindow;

use crate::app::{Control, Cx, Feature, MenuItem, Setting, SystemEvent, Values};
use crate::platform::memory::MemoryStats;
use crate::platform::process::{Details, Process, Sampler};
use crate::platform::{clock, gpu, network, services};

const MINUTES: &str = "minutes";
const MINUTES_STEPS: [u32; 8] = [1, 2, 3, 5, 10, 15, 20, 30];
/// With about 300 processes.
const MEGABYTES_PER_MINUTE: f32 = 0.35;

#[derive(Default)]
pub struct Processes {
    sampler: Sampler,
    /// Shared with the window.
    history: Rc<RefCell<History>>,
    window: Option<HistoryWindow>,
}

impl Processes {
    /// Replaces the name of new service hosts, which says nothing, by those of their services.
    fn name_services(&self, processes: &mut [Process]) {
        let history = self.history.borrow();
        let is_new_host = |process: &&mut Process| process.name == services::HOST && !history.knows(process);
        let mut hosts = processes.iter_mut().filter(is_new_host).peekable();
        // Rare, so services are only listed when needed.
        if hosts.peek().is_some() {
            let services = services::by_process();
            hosts.for_each(|host| host.label = services.get(&host.pid).map(|names| names.join(", ")));
        }
    }

    fn open_window(&mut self) {
        if !self.window.as_ref().is_some_and(HistoryWindow::activate) {
            self.window = Some(HistoryWindow::open(self.history.clone()));
        }
    }
}

impl Feature for Processes {
    fn id(&self) -> &'static str {
        "processes"
    }

    fn title(&self) -> &'static str {
        "Process history"
    }

    fn settings(&self) -> Vec<Setting> {
        let label = |minutes: u32| {
            let megabytes = (minutes as f32 * MEGABYTES_PER_MINUTE).ceil();
            format!("{minutes} min (about {megabytes} MB of memory)")
        };
        let minutes = self.history.borrow().minutes();
        let selected = MINUTES_STEPS.iter().position(|&step| step >= minutes).unwrap_or(MINUTES_STEPS.len() - 1);
        vec![Setting {
            key: MINUTES,
            label: "Length",
            help: "How far back the history goes. A shorter one forgets the oldest part right away.",
            control: Control::Steps { labels: MINUTES_STEPS.map(label).into(), selected },
        }]
    }

    fn save_settings(&mut self, cx: &Cx, values: &Values) -> Result<(), String> {
        let Some(&minutes) = values.step(MINUTES).and_then(|step| MINUTES_STEPS.get(step)) else { return Ok(()) };
        // Saving other settings must not disturb the window.
        if minutes != self.history.borrow().minutes() {
            cx.set(MINUTES, minutes);
            self.history.borrow_mut().set_minutes(minutes);
            if let Some(window) = &self.window {
                window.restart();
            }
        }
        Ok(())
    }

    fn start(&mut self, cx: &Cx) {
        let minutes = cx.get(MINUTES).unwrap_or(history::DEFAULT_MINUTES).clamp(1, 60);
        self.history.borrow_mut().set_minutes(minutes);
        gpu::start();
        network::start();
    }

    fn stop(&mut self, _cx: &Cx) {
        network::stop();
    }

    fn tick(&mut self, _cx: &Cx) {
        let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get() as u32);
        let mut processes = self.sampler.sample();
        self.name_services(&mut processes);
        processes.extend(system::entries(&MemoryStats::read(), &processes));
        self.history.borrow_mut().record(
            clock::filetime_now(),
            cores,
            processes,
            &gpu::usage(),
            &network::take(),
            Details::read,
        );

        if let Some(window) = &self.window {
            window.refresh();
        }
    }

    fn system_event(&mut self, _cx: &Cx, event: SystemEvent) {
        if event == SystemEvent::Resumed {
            // The charts assume regular samples.
            self.history.borrow_mut().clear();
        }
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        vec![MenuItem::action(0, format!("Process history (last {} min)...", self.history.borrow().minutes()))]
    }

    fn command(&mut self, _cx: &Cx, _id: u8) {
        self.open_window();
    }

    fn activate(&mut self) -> bool {
        self.open_window();
        true
    }
}
