//! Memory usage in the tray icon, and cleaning, like Mem Reduct.

pub mod cleaner;

use crate::app::{Cx, Feature, JobResult, MenuItem};
use crate::platform::memory::{gigabytes, MemoryStats};

const CLEAN: u8 = 0;

#[derive(Default)]
pub struct Memory {
    stats: MemoryStats,
    cleaning: bool,
}

impl Memory {
    fn clean(&mut self, cx: &Cx) {
        if !std::mem::replace(&mut self.cleaning, true) {
            cx.spawn(|| cleaner::clean().map(|freed| format!("Freed {:.1} GB of memory", gigabytes(freed))));
        }
    }
}

impl Feature for Memory {
    fn id(&self) -> &'static str {
        "memory"
    }

    fn start(&mut self, _cx: &Cx) {
        self.stats = MemoryStats::read();
    }

    fn tick(&mut self, _cx: &Cx) {
        self.stats = MemoryStats::read();
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        let stats = MemoryStats::read();
        let line =
            |name, used, total| MenuItem::Info(format!("{name}: {:.1} / {:.1} GB", gigabytes(used), gigabytes(total)));
        vec![
            line("Memory committed", stats.committed, stats.commit_limit),
            line("Memory in use", stats.physical_used, stats.physical_total),
            MenuItem::action(CLEAN, if self.cleaning { "Cleaning..." } else { "Clean memory" }),
        ]
    }

    fn command(&mut self, cx: &Cx, _id: u8) {
        self.clean(cx);
    }

    fn middle_click(&mut self, cx: &Cx) -> bool {
        self.clean(cx);
        true
    }

    fn job_done(&mut self, cx: &Cx, result: JobResult) {
        self.cleaning = false;
        cx.notify(&result.unwrap_or_else(|error| error));
    }

    fn tray_status(&self) -> Option<String> {
        let MemoryStats { committed, commit_limit, .. } = self.stats;
        Some(format!("Committed: {:.1} / {:.1} GB", gigabytes(committed), gigabytes(commit_limit)))
    }

    fn tray_percent(&self) -> Option<u32> {
        Some(self.stats.commit_percent())
    }
}
