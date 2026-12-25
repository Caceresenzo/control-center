//! GPU usage of each process, from the counters shown by Task Manager.

use std::collections::HashMap;
use std::sync::OnceLock;

use windows_sys::Win32::System::Performance::*;

use super::wide;

const COUNTER: &str = r"\GPU Engine(*)\Utilization Percentage";

struct Counter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

// SAFETY: PDH handles can be used from any thread.
unsafe impl Send for Counter {}
unsafe impl Sync for Counter {}

static COUNTERS: OnceLock<Option<Counter>> = OnceLock::new();

/// Loads the counters on another thread, as it takes a fraction of a second.
pub fn start() {
    std::thread::spawn(|| COUNTERS.get_or_init(open));
}

fn open() -> Option<Counter> {
    unsafe {
        let mut query = std::ptr::null_mut();
        let mut counter = std::ptr::null_mut();
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
            return None;
        }
        if PdhAddEnglishCounterW(query, wide(COUNTER).as_ptr(), 0, &mut counter) != 0 {
            PdhCloseQuery(query);
            return None;
        }
        // Percentages compare two collections: this is the first one.
        PdhCollectQueryData(query);
        Some(Counter { query, counter })
    }
}

/// Usage by PID since the previous call, in percent of the busiest engine. Empty until loaded.
pub fn usage() -> HashMap<u32, f32> {
    let Some(Some(Counter { query, counter })) = COUNTERS.get() else { return HashMap::new() };
    // Several instances may stand for the same engine of a process.
    let mut engines: HashMap<(u32, String), f64> = HashMap::new();
    unsafe {
        PdhCollectQueryData(*query);
        let (mut size, mut count) = (0, 0);
        PdhGetFormattedCounterArrayW(*counter, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
        // `u64` for alignment.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(*counter, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
            return HashMap::new();
        }
        for item in std::slice::from_raw_parts(items, count as usize) {
            let value = item.FmtValue.Anonymous.doubleValue;
            if item.FmtValue.CStatus <= PDH_CSTATUS_NEW_DATA && value > 0.0 {
                if let Some(engine) = parse_instance(&super::from_wide(item.szName)) {
                    *engines.entry(engine).or_default() += value;
                }
            }
        }
    }
    let mut usage: HashMap<u32, f32> = HashMap::new();
    for ((pid, _), value) in engines {
        let largest = usage.entry(pid).or_default();
        *largest = largest.max(value.min(100.0) as f32);
    }
    usage
}

/// Splits `pid_1234_luid_0x0_0x1_phys_0_eng_0_engtype_3D` into the PID and the engine.
fn parse_instance(name: &str) -> Option<(u32, String)> {
    let (pid, engine) = name.strip_prefix("pid_")?.split_once('_')?;
    Some((pid.parse().ok()?, engine.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_instances() {
        let name = "pid_2400_luid_0x00000000_0x00015BD6_phys_0_eng_0_engtype_3D";
        let engine = "luid_0x00000000_0x00015BD6_phys_0_eng_0_engtype_3D";
        assert_eq!(parse_instance(name), Some((2400, engine.into())));
        assert_eq!(parse_instance("_Total"), None);
    }
}
