use windows_sys::Win32::System::Power::SetSuspendState;

use super::{last_error, privilege};

/// Returns once the computer is back on.
pub fn hibernate() -> Result<(), String> {
    privilege::enable("SeShutdownPrivilege")?;
    match unsafe { SetSuspendState(true, false, false) } {
        false => Err(last_error("Could not hibernate")),
        true => Ok(()),
    }
}
