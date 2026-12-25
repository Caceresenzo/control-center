//! Wall-clock helpers. Timestamps are Unix seconds.

use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, GetTimeZoneInformation, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION,
};

const FILETIME_UNIX_EPOCH: i64 = 11_644_473_600;

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Current time in 100 ns units since 1601, comparable to process creation times.
pub fn filetime_now() -> i64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    FILETIME_UNIX_EPOCH * 10_000_000 + (since_epoch.as_nanos() / 100) as i64
}

/// Formats a timestamp as local `HH:MM`.
pub fn local_time(unix: i64) -> String {
    let ticks = ((unix + FILETIME_UNIX_EPOCH) * 10_000_000) as u64;
    let filetime = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        FileTimeToSystemTime(&filetime, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local);
        format!("{:02}:{:02}", local.wHour, local.wMinute)
    }
}

/// Standard UTC offset of the system time zone, in hours.
pub fn utc_offset_hours() -> f64 {
    unsafe {
        let mut zone: TIME_ZONE_INFORMATION = std::mem::zeroed();
        GetTimeZoneInformation(&mut zone);
        -f64::from(zone.Bias) / 60.0
    }
}
