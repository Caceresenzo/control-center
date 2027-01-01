//! Programs to close and open again after DWM restarted, because their window stays empty.
//!
//! By default WhatsApp: it shows a web page inside a Windows app, which does not find the new DWM
//! by itself. Ending its graphics process, as `helpers` does, is not enough.

use std::collections::BTreeSet;
use std::time::Duration;

use crate::app::Section;
use crate::platform::process::{self, Details};
use crate::platform::{programs, shell};

pub const SETTING: &str = "reopened";
const DEFAULT: [&str; 1] = ["WhatsApp.Root.exe"];

/// Time for the other processes of a program to end after it, before it can start again.
const CLOSING: Duration = Duration::from_secs(2);

/// The programs chosen by the user.
pub fn patterns() -> Vec<String> {
    let chosen = Section::of(super::ID).get_list(SETTING);
    chosen.unwrap_or_else(|| DEFAULT.map(String::from).to_vec())
}

/// Closes the chosen programs that are running, then opens them again. Needs Explorer.
pub fn reopen() -> Result<(), String> {
    let closed = close(&patterns());
    if closed.is_empty() {
        return Ok(());
    }
    std::thread::sleep(CLOSING);
    // Every one of them, even if some fail.
    let results: Vec<_> = closed.iter().map(|target| shell::open(target)).collect();
    results.into_iter().collect()
}

/// Ends the matching programs. Returns what to open again, once per program.
fn close(patterns: &[String]) -> BTreeSet<String> {
    let mut closed = BTreeSet::new();
    for process in process::in_session().iter().filter(|process| process.pid != std::process::id()) {
        let Some(path) = Details::read(process.pid).path else { continue };
        if patterns.iter().any(|pattern| programs::matches(pattern, &path)) {
            // Store apps cannot be opened by their path.
            let target = process::store_app(process.pid).map_or(path, |id| format!(r"shell:AppsFolder\{id}"));
            if process::end(process.pid, process.created).is_ok() {
                closed.insert(target);
            }
        }
    }
    closed
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    #[test]
    fn closes_only_the_chosen_programs() {
        // A copy with its own name, not to end anything else.
        let copy = std::env::temp_dir().join(format!("control-center-reopen-{}.exe", std::process::id()));
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &copy).unwrap();
        let path = copy.to_string_lossy().to_string();
        let spawn = || Command::new(&copy).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        let mut children = [spawn(), spawn()];

        assert!(close(&["control-center-missing.exe".into()]).is_empty());
        assert!(children[0].try_wait().unwrap().is_none());
        let closed = close(&[programs::file_name(&path).into()]);
        children.iter_mut().for_each(|child| assert_eq!(child.wait().unwrap().code(), Some(1)));
        // Both were the same program.
        assert_eq!(closed.into_iter().map(|path| path.to_lowercase()).collect::<Vec<_>>(), [path.to_lowercase()]);
        let _ = std::fs::remove_file(copy);
    }
}
