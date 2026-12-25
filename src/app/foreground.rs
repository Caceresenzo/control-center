//! Notices programs being opened, from the window the user is working in. Much cheaper than
//! watching every process, and leaves out programs that only run in the background.

use std::collections::HashMap;

use crate::platform::process::{self, Details};

#[derive(Default)]
pub struct Watcher {
    current: Option<u32>,
    /// Creation time of the processes already noticed, by PID, as Windows reuses those.
    noticed: HashMap<u32, i64>,
}

impl Watcher {
    /// Path of the program in the foreground, the first time each of its processes gets there.
    pub fn opened(&mut self) -> Option<String> {
        let pid = process::in_foreground();
        if std::mem::replace(&mut self.current, pid) == pid {
            return None;
        }
        let pid = pid?;
        let created = process::created_at(pid)?;
        if self.noticed.insert(pid, created) == Some(created) {
            return None;
        }
        Details::read(pid).path
    }
}
