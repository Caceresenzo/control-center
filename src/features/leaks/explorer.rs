//! Explorer: the taskbar, desktop and folder windows.

use std::time::{Duration, Instant};

use crate::platform::process;
use crate::platform::shell::{self, Shell};

pub const NAME: &str = "explorer.exe";
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);
const START_TIMEOUT: Duration = Duration::from_secs(20);

/// Closes Explorer and starts it again with the same rights, not with those of this program.
pub fn restart() -> Result<(), String> {
    // Everything needed to start it again is obtained before closing it.
    let shell = Shell::open()?;
    shell.close(EXIT_TIMEOUT);
    // Windows may have restarted the taskbar by itself.
    if !shell::is_running() {
        // Folder windows can have their own process.
        for process in process::find(NAME) {
            let _ = process::end(process.pid, process.created);
        }
        start(&shell)?;
    }

    let start = Instant::now();
    while !shell::is_running() {
        if start.elapsed() > START_TIMEOUT {
            return Err("Explorer did not come back. Press Ctrl+Shift+Esc, then run explorer.exe".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn start(shell: &Shell) -> Result<(), String> {
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let program = format!(r"{windows}\{NAME}");
    // Without its previous rights is better than no desktop: Explorer drops administrator rights by itself.
    let start_anyway = || std::process::Command::new(&program).spawn().map(drop);
    shell.start(&program).or_else(|_| start_anyway()).map_err(|error| format!("Could not start Explorer: {error}"))
}
