//! Lists, describes and ends processes.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_INVALID_PARAMETER, ERROR_SUCCESS, FILETIME, HANDLE, UNICODE_STRING,
};
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, IsProcessCritical, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::handle::Handle;
use super::last_error;

const SYSTEM_PROCESS_INFORMATION: i32 = 5;
/// Available since Windows 8.1.
const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, information: *mut c_void, length: u32, needed: *mut u32) -> i32;
    fn NtQueryInformationProcess(
        process: HANDLE,
        class: i32,
        information: *mut c_void,
        length: u32,
        needed: *mut u32,
    ) -> i32;
}

/// Start of the 64-bit `SYSTEM_PROCESS_INFORMATION`.
#[repr(C)]
struct RawProcess {
    next_entry_offset: u32,
    thread_count: u32,
    reserved: [u64; 3],
    create_time: i64,
    user_time: u64,
    kernel_time: u64,
    name_length: u16,
    name_capacity: u16,
    name: *const u16,
    base_priority: i32,
    pid: usize,
    parent_pid: usize,
    handle_count: u32,
    session_id: u32,
    unique_key: usize,
    peak_virtual_size: usize,
    virtual_size: usize,
    page_fault_count: u32,
    peak_working_set: usize,
    working_set: usize,
    pools: [usize; 4],
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_bytes: usize,
    operation_counts: [u64; 3],
    bytes_read: u64,
    bytes_written: u64,
    other_bytes: u64,
}

const _: () = assert!(std::mem::offset_of!(RawProcess, create_time) == 32);
const _: () = assert!(std::mem::offset_of!(RawProcess, pid) == 80);
const _: () = assert!(std::mem::offset_of!(RawProcess, private_bytes) == 200);
const _: () = assert!(size_of::<RawProcess>() == 256);

pub struct Process {
    pub pid: u32,
    /// Session of the user it belongs to.
    pub session: u32,
    /// Creation time, in 100 ns units since 1601. Tells apart processes reusing a PID.
    pub created: i64,
    pub name: String,
    /// Tells it apart from others of the same name. Left to the caller.
    pub label: Option<String>,
    /// CPU time used since creation, in 100 ns units.
    pub cpu_time: u64,
    /// Committed memory that is not shared, in bytes.
    pub memory: u64,
    /// Since creation, including from and to the cache.
    pub bytes_read: u64,
    pub bytes_written: u64,
}

/// Lists every process with a single system call, without needing any access rights.
#[derive(Default)]
pub struct Sampler {
    /// `u64` for alignment. Kept between calls to avoid allocating.
    buffer: Vec<u64>,
}

impl Sampler {
    /// Every running process except the idle one.
    pub fn sample(&mut self) -> Vec<Process> {
        let mut processes = Vec::with_capacity(512);
        if !self.fill() {
            return processes;
        }
        let mut entry = self.buffer.as_ptr().cast::<u8>();
        loop {
            // SAFETY: the kernel filled the buffer with a chain of valid entries.
            let raw = unsafe { &*entry.cast::<RawProcess>() };
            if raw.pid != 0 {
                let name = if raw.name.is_null() {
                    "System".into()
                } else {
                    let units = unsafe { std::slice::from_raw_parts(raw.name, raw.name_length as usize / 2) };
                    String::from_utf16_lossy(units)
                };
                processes.push(Process {
                    pid: raw.pid as u32,
                    session: raw.session_id,
                    label: None,
                    created: raw.create_time,
                    name,
                    cpu_time: raw.user_time + raw.kernel_time,
                    memory: raw.private_bytes as u64,
                    bytes_read: raw.bytes_read,
                    bytes_written: raw.bytes_written,
                });
            }
            if raw.next_entry_offset == 0 {
                return processes;
            }
            entry = unsafe { entry.add(raw.next_entry_offset as usize) };
        }
    }

    fn fill(&mut self) -> bool {
        loop {
            let mut needed = 0;
            let status = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PROCESS_INFORMATION,
                    self.buffer.as_mut_ptr().cast(),
                    (self.buffer.len() * 8) as u32,
                    &mut needed,
                )
            };
            if status != STATUS_INFO_LENGTH_MISMATCH {
                return status >= 0;
            }
            // Some margin, as processes may start before the next attempt.
            self.buffer = vec![0; needed as usize / 8 + 8192];
        }
    }
}

/// What does not change during the life of a process. Missing for protected processes.
#[derive(Default)]
pub struct Details {
    /// Path of the program.
    pub path: Option<String>,
    /// Command line it was started with.
    pub command: Option<String>,
}

impl Details {
    pub fn read(pid: u32) -> Self {
        match open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            Some(process) => Self { path: read_path(&process), command: read_command(&process) },
            None => Self::default(),
        }
    }
}

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Handle> {
    unsafe { Handle::new(OpenProcess(access, 0, pid)) }
}

/// Identifier of the Store app a process belongs to, if any.
pub fn store_app(pid: u32) -> Option<String> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    let status = unsafe { GetApplicationUserModelId(process.raw(), &mut length, buffer.as_mut_ptr()) };
    // The length includes the final NUL.
    (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length as usize - 1]))
}

fn read_path(process: &Handle) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let found =
        unsafe { QueryFullProcessImageNameW(process.raw(), PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut length) };
    (found != 0).then(|| String::from_utf16_lossy(&buffer[..length as usize]))
}

fn read_command(process: &Handle) -> Option<String> {
    let (process, class) = (process.raw(), PROCESS_COMMAND_LINE_INFORMATION);
    let mut size = 0;
    unsafe {
        NtQueryInformationProcess(process, class, std::ptr::null_mut(), 0, &mut size);
        // A UNICODE_STRING followed by its text. `u64` for alignment.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(2)];
        let (pointer, capacity) = (buffer.as_mut_ptr(), (buffer.len() * 8) as u32);
        if NtQueryInformationProcess(process, class, pointer.cast(), capacity, &mut size) < 0 {
            return None;
        }
        let text = &*pointer.cast::<UNICODE_STRING>();
        if text.Buffer.is_null() || text.Length == 0 {
            return None;
        }
        let units = std::slice::from_raw_parts(text.Buffer, text.Length as usize / 2);
        Some(String::from_utf16_lossy(units).trim().to_string())
    }
}

fn creation_time(process: &Handle) -> Option<i64> {
    let mut times: [FILETIME; 4] = unsafe { std::mem::zeroed() };
    let [created, exited, kernel, user] = &mut times;
    let found = unsafe { GetProcessTimes(process.raw(), created, exited, kernel, user) };
    (found != 0).then(|| (i64::from(times[0].dwHighDateTime) << 32) | i64::from(times[0].dwLowDateTime))
}

/// Whether Windows can live without this process.
fn is_dispensable(process: &Handle) -> bool {
    let mut is_critical = 0;
    unsafe { IsProcessCritical(process.raw(), &mut is_critical) != 0 && is_critical == 0 }
}

/// Creation time of a process, in 100 ns units since 1601.
pub fn created_at(pid: u32) -> Option<i64> {
    creation_time(&open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?)
}

#[derive(Debug, PartialEq)]
pub enum EndError {
    AlreadyEnded,
    Failed(String),
}

const END_ACCESS: PROCESS_ACCESS_RIGHTS = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;

/// Ends the process with this PID, if it is still the one created at `created`.
pub fn end(pid: u32, created: i64) -> Result<(), EndError> {
    let Some(process) = open(pid, END_ACCESS) else {
        // Windows does not know this PID any more.
        return Err(match unsafe { GetLastError() } {
            ERROR_INVALID_PARAMETER => EndError::AlreadyEnded,
            _ => EndError::Failed(last_error("Could not open it")),
        });
    };
    // The caller may have listed it minutes ago, and Windows reuses PIDs.
    if creation_time(&process) != Some(created) {
        return Err(EndError::AlreadyEnded);
    }
    if !is_dispensable(&process) {
        return Err(EndError::Failed("Windows would crash without it".into()));
    }
    match unsafe { TerminateProcess(process.raw(), 1) } {
        0 => Err(EndError::Failed(last_error("Could not end it"))),
        _ => Ok(()),
    }
}

/// Whether `end` would work: this program has the rights to, and Windows can live without it.
pub fn can_end(pid: u32) -> bool {
    open(pid, END_ACCESS).is_some_and(|process| is_dispensable(&process))
}

/// Processes of this user session.
pub fn in_session() -> Vec<Process> {
    let mut session = 0;
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    let mut processes = Sampler::default().sample();
    processes.retain(|process| process.session == session);
    processes
}

/// Processes named `name` in this user session.
pub fn find(name: &str) -> Vec<Process> {
    let mut processes = in_session();
    processes.retain(|process| process.name.eq_ignore_ascii_case(name));
    processes
}

/// PID of the program the user is working in.
pub fn in_foreground() -> Option<u32> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    (pid != 0).then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_process() {
        let processes = Sampler::default().sample();
        let own = processes.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(own.name.starts_with("control_center") || own.name.starts_with("control-center"));
        let details = Details::read(own.pid);
        assert!(details.path.unwrap().ends_with(&own.name));
        assert!(details.command.unwrap().contains("control_center"));
        assert!(processes.iter().any(|process| process.bytes_read > 0));
        assert!(own.memory > 100_000 && own.created > 0);
    }

    #[test]
    fn ends_only_the_expected_process() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let processes = Sampler::default().sample();
        let created = processes.iter().find(|p| p.pid == child.id()).unwrap().created;

        assert_eq!(end(child.id(), created - 1), Err(EndError::AlreadyEnded));
        assert!(child.try_wait().unwrap().is_none());
        assert_eq!(end(child.id(), created), Ok(()));
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }
}
