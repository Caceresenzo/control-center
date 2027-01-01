//! Explorer, as the program owning the taskbar.

use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, WAIT_OBJECT_0};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ALL_ACCESS, TOKEN_DUPLICATE,
};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::handle::Handle;
use super::{last_error, privilege, wide};

/// What "Exit Explorer" sends, in the hidden menu shown by Ctrl+Shift+right click on the taskbar.
/// Unlike ending the process, it saves the desktop layout.
const WM_EXIT_EXPLORER: u32 = WM_USER + 436;

/// The running Explorer, with what is needed to start it again.
pub struct Shell {
    process: Handle,
    /// Its rights, which are those of the user, unlike the ones of this program.
    token: Handle,
}

impl Shell {
    pub fn open() -> Result<Self, String> {
        privilege::enable("SeImpersonatePrivilege")?;
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(taskbar(), &mut pid);
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
            let process =
                Handle::new(OpenProcess(access, 0, pid)).ok_or_else(|| last_error("Could not open Explorer"))?;

            let mut token = std::ptr::null_mut();
            OpenProcessToken(process.raw(), TOKEN_DUPLICATE, &mut token);
            let token = Handle::new(token).ok_or_else(|| last_error("Could not read the rights of Explorer"))?;
            let mut copy = std::ptr::null_mut();
            let (null, level) = (std::ptr::null(), SecurityImpersonation);
            DuplicateTokenEx(token.raw(), TOKEN_ALL_ACCESS, null, level, TokenPrimary, &mut copy);
            let token = Handle::new(copy).ok_or_else(|| last_error("Could not copy the rights of Explorer"))?;
            Ok(Self { process, token })
        }
    }

    /// Asks Explorer to close, and ends it if it does not in time.
    pub fn close(&self, timeout: Duration) {
        let has_ended =
            || unsafe { WaitForSingleObject(self.process.raw(), timeout.as_millis() as u32) == WAIT_OBJECT_0 };
        unsafe { PostMessageW(taskbar(), WM_EXIT_EXPLORER, 0, 0) };
        if !has_ended() {
            unsafe { TerminateProcess(self.process.raw(), 1) };
            has_ended();
        }
    }

    /// Starts a program with the rights Explorer had.
    pub fn start(&self, program: &str) -> Result<(), String> {
        unsafe {
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = size_of::<STARTUPINFOW>() as u32;
            let mut started: PROCESS_INFORMATION = std::mem::zeroed();
            let (path, null) = (wide(program), std::ptr::null());
            let (token, command) = (self.token.raw(), std::ptr::null_mut());
            if CreateProcessWithTokenW(token, 0, path.as_ptr(), command, 0, null, null.cast(), &startup, &mut started)
                == 0
            {
                return Err(last_error("Could not start Explorer"));
            }
            drop([Handle::new(started.hThread), Handle::new(started.hProcess)]);
        }
        Ok(())
    }
}

/// Whether there is a taskbar.
pub fn is_running() -> bool {
    !taskbar().is_null()
}

fn taskbar() -> HWND {
    unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null()) }
}

/// Opens a program, by its path or as `shell:AppsFolder\<identifier>`, with the rights of the user
/// rather than those of this program: the running Explorer does it.
pub fn open(target: &str) -> Result<(), String> {
    let started = std::process::Command::new("explorer.exe").arg(target).spawn();
    started.map(drop).map_err(|error| format!("Could not open {target}: {error}"))
}

/// Opens the folder of a file, with the file selected.
pub fn open_location(path: &str) {
    let (program, parameters) = (wide("explorer.exe"), wide(&format!("/select,\"{path}\"")));
    let null = std::ptr::null;
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), null(), program.as_ptr(), parameters.as_ptr(), null(), SW_SHOWNORMAL)
    };
}
