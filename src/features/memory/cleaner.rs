//! Releases cached and idle memory, like Mem Reduct with every region selected.

use crate::platform::memory::MemoryStats;
use crate::platform::memory_lists;

/// Cleans every region, even if some fail. Returns the bytes of physical memory freed.
/// Needs administrator rights and takes up to a few seconds.
pub fn clean() -> Result<u64, String> {
    memory_lists::prepare()?;
    let before = MemoryStats::read().physical_used;

    // The order matters: each step moves pages to the lists purged by the next ones.
    let steps = [
        ("working sets", memory_lists::empty_working_sets()),
        ("file cache", memory_lists::flush_file_cache()),
        ("modified list", memory_lists::flush_modified()),
        ("standby list", memory_lists::purge_standby()),
        ("low-priority standby list", memory_lists::purge_low_priority_standby()),
        ("registry cache", memory_lists::flush_registry_cache()),
        ("combined pages", memory_lists::combine_pages()),
    ];
    let errors: Vec<String> =
        steps.into_iter().filter_map(|(name, step)| Some(format!("{name}: {}", step.err()?))).collect();
    if errors.is_empty() {
        Ok(before.saturating_sub(MemoryStats::read().physical_used))
    } else {
        Err(format!("Could not clean {}", errors.join(", ")))
    }
}
