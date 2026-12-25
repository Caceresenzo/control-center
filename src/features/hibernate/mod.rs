//! Fixes leaks and cleans memory, so that there is less to write to disk, then hibernates.

use super::leaks;
use super::memory::cleaner;
use crate::app::{Cx, Feature, JobResult, MenuItem};
use crate::platform::power;
use crate::ui::dialog;

const QUESTION: &str = "Hibernate now?\n\n\
    Before that, Explorer and DWM restart and memory is cleaned. The screen may flash, and open folder windows \
    will close.";

#[derive(Default)]
pub struct Hibernate {
    /// Waiting for the confirmation, or for the computer to turn off.
    in_progress: bool,
}

impl Feature for Hibernate {
    fn id(&self) -> &'static str {
        "hibernate"
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        vec![MenuItem::action(0, "Hibernate")]
    }

    fn command(&mut self, cx: &Cx, _id: u8) {
        if std::mem::replace(&mut self.in_progress, true) {
            return;
        }
        cx.spawn(|| {
            if !dialog::confirm(None, QUESTION) {
                return Ok(String::new());
            }
            // These only free memory: hibernate even if they fail, the user may have left.
            let results = [leaks::restart_both(), cleaner::clean().map(drop), power::hibernate()];
            // Read once the computer is back on.
            let errors: Vec<String> = results.into_iter().filter_map(Result::err).collect();
            if errors.is_empty() {
                Ok(String::new())
            } else {
                Err(format!("While hibernating: {}", errors.join(". ")))
            }
        });
    }

    fn job_done(&mut self, cx: &Cx, result: JobResult) {
        self.in_progress = false;
        if let Err(error) = result {
            cx.notify(&error);
        }
    }
}
