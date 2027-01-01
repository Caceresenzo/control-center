//! Restarts Windows components whose memory keeps growing: Explorer and the window manager (DWM).

mod apps;
mod dwm;
mod explorer;
mod helpers;

use std::time::Duration;

use crate::app::{Control, Cx, Feature, JobResult, MenuItem, ProgramPreview, Setting, Values};
use crate::platform::process;

const ID: &str = "leaks";

const RESTART_EXPLORER: u8 = 0;
const RESTART_DWM: u8 = 1;
const RESTART_BOTH: u8 = 2;
const REPAIR_CHROMIUM: u8 = 3;

/// Time for a component to load before measuring it, or before others can rely on it.
const SETTLE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Leaks {
    in_progress: bool,
}

impl Feature for Leaks {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> &'static str {
        "Fix leaks"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                key: helpers::SETTING,
                label: "Processes to end after restarting DWM",
                help: "One per line: a program (name.exe), an argument of its command line, or both. \
                       --type=gpu-process is the part of Chromium programs that can freeze; they start it again.",
                control: Control::Lines {
                    lines: helpers::patterns(),
                    preview: Some(ProgramPreview { title: "Would be ended now", find: helpers::programs }),
                },
            },
            Setting {
                key: apps::SETTING,
                label: "Programs to close and open again after restarting DWM",
                help: "One per line, if running: for those whose window stays empty. Unsaved work in them is lost.",
                control: Control::Lines { lines: apps::patterns(), preview: None },
            },
        ]
    }

    fn save_settings(&mut self, cx: &Cx, values: &Values) -> Result<(), String> {
        for key in [helpers::SETTING, apps::SETTING] {
            if let Some(patterns) = values.lines(key) {
                cx.set_list(key, patterns);
            }
        }
        Ok(())
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        let (explorer, dwm) = (committed(explorer::NAME), committed(dwm::NAME));
        let item = |id, label: &str, bytes| MenuItem::action(id, format!("{label}\t{}", format_size(bytes)));
        let items = vec![
            item(RESTART_EXPLORER, "Restart Explorer", explorer),
            item(RESTART_DWM, "Restart DWM", dwm),
            item(RESTART_BOTH, "Restart both", explorer + dwm),
            MenuItem::action(REPAIR_CHROMIUM, "Unfreeze Chromium windows"),
        ];
        vec![MenuItem::Submenu { label: "Fix leaks".into(), items }]
    }

    fn command(&mut self, cx: &Cx, id: u8) {
        if std::mem::replace(&mut self.in_progress, true) {
            return;
        }
        cx.spawn(move || match id {
            RESTART_EXPLORER => measure(restart_explorer),
            RESTART_DWM => measure(|| restart_dwm().and_then(|()| apps::reopen())),
            RESTART_BOTH => measure(restart_both),
            _ => Ok(format!("Restarted the graphics of {} programs", helpers::end())),
        });
    }

    fn job_done(&mut self, cx: &Cx, result: JobResult) {
        self.in_progress = false;
        cx.notify(&result.unwrap_or_else(|error| error));
    }
}

/// Restarts Explorer and DWM, even if one of them fails. Blocks for several seconds.
pub fn restart_both() -> Result<(), String> {
    // DWM first: Explorer then starts with the new one.
    let (dwm, explorer) = (restart_dwm(), restart_explorer());
    // Last, as Explorer opens them.
    let apps = if dwm.is_ok() { apps::reopen() } else { Ok(()) };
    dwm.and(explorer).and(apps)
}

fn restart_explorer() -> Result<(), String> {
    explorer::restart()?;
    std::thread::sleep(SETTLE);
    Ok(())
}

/// `apps::reopen` must follow, once Explorer is running.
fn restart_dwm() -> Result<(), String> {
    dwm::restart()?;
    std::thread::sleep(SETTLE);
    helpers::end();
    Ok(())
}

fn measure(restart: fn() -> Result<(), String>) -> JobResult {
    let total = || committed(explorer::NAME) + committed(dwm::NAME);
    let before = total();
    restart()?;
    Ok(format!("Explorer and DWM: from {} to {}", format_size(before), format_size(total())))
}

/// Memory committed by the processes with this name, in bytes.
fn committed(name: &str) -> u64 {
    process::find(name).iter().map(|process| process.memory).sum()
}

fn format_size(bytes: u64) -> String {
    match bytes >> 20 {
        megabytes @ 0..1024 => format!("{megabytes} MB"),
        megabytes => format!("{:.1} GB", megabytes as f64 / 1024.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        assert_eq!([0, 300 << 20, 4403 << 20].map(format_size), ["0 MB", "300 MB", "4.3 GB"]);
    }

    #[test]
    fn measures_both_components() {
        assert!(committed(explorer::NAME) > 0 && committed(dwm::NAME) > 0);
    }
}
