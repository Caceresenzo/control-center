//! Places where Windows keeps memory it could release.
//!
//! Undocumented but stable since Windows 8.1; also used by Mem Reduct and Sysinternals RAMMap.
//! Everything here needs administrator rights, and the privileges enabled by `prepare`.

use std::ffi::c_void;

use windows_sys::Win32::System::Memory::SetSystemFileCacheSize;

use super::{last_error, privilege};

const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: i32 = 130;
const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION: i32 = 155;

#[link(name = "ntdll")]
extern "system" {
    fn NtSetSystemInformation(class: i32, information: *mut c_void, length: u32) -> i32;
}

/// Commands of `SYSTEM_MEMORY_LIST_INFORMATION`.
#[repr(i32)]
enum ListCommand {
    EmptyWorkingSets = 2,
    FlushModified = 3,
    PurgeStandby = 4,
    PurgeLowPriorityStandby = 5,
}

#[repr(C)]
struct CombineInformation {
    handle: *mut c_void,
    pages_combined: usize,
    flags: u32,
}

/// To call before the other functions.
pub fn prepare() -> Result<(), String> {
    privilege::enable("SeProfileSingleProcessPrivilege")?;
    privilege::enable("SeIncreaseQuotaPrivilege")
}

pub fn empty_working_sets() -> Result<(), String> {
    run(ListCommand::EmptyWorkingSets)
}

pub fn flush_modified() -> Result<(), String> {
    run(ListCommand::FlushModified)
}

pub fn purge_standby() -> Result<(), String> {
    run(ListCommand::PurgeStandby)
}

pub fn purge_low_priority_standby() -> Result<(), String> {
    run(ListCommand::PurgeLowPriorityStandby)
}

pub fn flush_file_cache() -> Result<(), String> {
    match unsafe { SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) } {
        0 => Err(last_error("SetSystemFileCacheSize")),
        _ => Ok(()),
    }
}

pub fn flush_registry_cache() -> Result<(), String> {
    set_information(SYSTEM_REGISTRY_RECONCILIATION_INFORMATION, None::<&mut ()>)
}

/// Shares the pages with the same content.
pub fn combine_pages() -> Result<(), String> {
    let mut information = CombineInformation { handle: std::ptr::null_mut(), pages_combined: 0, flags: 0 };
    set_information(SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION, Some(&mut information))
}

fn run(command: ListCommand) -> Result<(), String> {
    set_information(SYSTEM_MEMORY_LIST_INFORMATION, Some(&mut (command as i32)))
}

fn set_information<T>(class: i32, information: Option<&mut T>) -> Result<(), String> {
    let length = if information.is_some() { size_of::<T>() as u32 } else { 0 };
    let pointer = information.map_or(std::ptr::null_mut(), |value| std::ptr::from_mut(value).cast());
    match unsafe { NtSetSystemInformation(class, pointer, length) } {
        status if status >= 0 => Ok(()),
        status => Err(format!("error {status:#010x}")),
    }
}
