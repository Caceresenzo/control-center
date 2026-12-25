//! The Desktop Window Manager, which draws every window on screen.

use std::time::{Duration, Instant};

use crate::platform::privilege;
use crate::platform::process::{self, EndError};

pub const NAME: &str = "dwm.exe";
const TIMEOUT: Duration = Duration::from_secs(15);

/// Ends DWM and waits for Windows to start it again, which it does by itself.
pub fn restart() -> Result<(), String> {
    // It runs as another user.
    privilege::enable("SeDebugPrivilege")?;
    let previous = process::find(NAME).into_iter().next().ok_or("DWM is not running")?;
    match process::end(previous.pid, previous.created) {
        Ok(()) | Err(EndError::AlreadyEnded) => {}
        Err(EndError::Failed(reason)) => return Err(format!("Could not restart DWM. {reason}")),
    }
    let start = Instant::now();
    while start.elapsed() < TIMEOUT {
        if process::find(NAME).iter().any(|process| process.created != previous.created) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err("Windows has not restarted DWM yet".into())
}
