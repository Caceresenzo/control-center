//! Privileges held by administrators but disabled until asked for.

use windows_sys::Win32::Foundation::{GetLastError, ERROR_SUCCESS};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
    TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::handle::Handle;
use super::{last_error, wide};

/// Enables a privilege such as `SeShutdownPrivilege` for this process.
pub fn enable(name: &str) -> Result<(), String> {
    unsafe {
        let mut token = std::ptr::null_mut();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token);
        let token = Handle::new(token).ok_or_else(|| last_error("OpenProcessToken"))?;
        let mut privileges: TOKEN_PRIVILEGES = std::mem::zeroed();
        privileges.PrivilegeCount = 1;
        privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        LookupPrivilegeValueW(std::ptr::null(), wide(name).as_ptr(), &mut privileges.Privileges[0].Luid);
        AdjustTokenPrivileges(token.raw(), 0, &privileges, 0, std::ptr::null_mut(), std::ptr::null_mut());
        // The call "succeeds" even when the privilege is not held; only the error code tells.
        match GetLastError() {
            ERROR_SUCCESS => Ok(()),
            _ => Err(last_error(name)),
        }
    }
}
