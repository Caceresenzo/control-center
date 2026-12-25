//! Committed memory that belongs to no process, shown as if it was one with several parts.
//!
//! Virtual machines (Hyper-V, Docker, WSL 2) are there: their `vmmem` process reports nothing. The
//! Linux processes of WSL 1, on the other hand, are listed like any other.

use crate::platform::memory::MemoryStats;
use crate::platform::process::Process;

const NAME: &str = "[Outside processes]";
const PAGED: &str = "Windows and drivers (paged pool)";
const NONPAGED: &str = "Windows and drivers (nonpaged pool)";
/// What RAMMap calls Driver Locked is part of this one.
const REST: &str = "Virtual machines, driver locked, shared";

/// PID of these entries, which no listed process has.
pub const PID: u32 = 0;

pub fn entries(stats: &MemoryStats, processes: &[Process]) -> [Process; 3] {
    let in_processes: u64 = processes.iter().map(|process| process.memory).sum();
    let known = stats.paged_pool + stats.nonpaged_pool + in_processes;
    let rest = stats.committed.saturating_sub(known);
    [entry(1, PAGED, stats.paged_pool), entry(2, NONPAGED, stats.nonpaged_pool), entry(3, REST, rest)]
}

/// `created` tells the entries apart, as they share the same PID.
fn entry(created: i64, label: &str, memory: u64) -> Process {
    Process {
        pid: PID,
        session: 0,
        created,
        name: NAME.into(),
        label: Some(label.into()),
        cpu_time: 0,
        memory,
        bytes_read: 0,
        bytes_written: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::process::Sampler;

    #[test]
    fn everything_adds_up_to_the_committed_memory() {
        let stats = MemoryStats::read();
        let processes = Sampler::default().sample();
        let entries = entries(&stats, &processes);
        let total: u64 = processes.iter().chain(&entries).map(|process| process.memory).sum();
        assert_eq!(total, stats.committed);
        assert!(entries.iter().all(|entry| entry.memory > 0));
    }
}
