//! System-wide memory counters.

use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};

/// Amounts in bytes.
#[derive(Clone, Copy, Default)]
pub struct MemoryStats {
    /// Memory promised to programs. Allocations fail when it reaches `commit_limit`.
    pub committed: u64,
    /// Physical memory plus paging files.
    pub commit_limit: u64,
    /// Parts of `committed` used by the kernel and drivers.
    pub paged_pool: u64,
    pub nonpaged_pool: u64,
    pub physical_used: u64,
    pub physical_total: u64,
}

impl MemoryStats {
    pub fn read() -> Self {
        unsafe {
            let mut info: PERFORMANCE_INFORMATION = std::mem::zeroed();
            let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
            info.cb = size;
            GetPerformanceInfo(&mut info, size);
            let bytes = |pages: usize| pages as u64 * info.PageSize as u64;
            Self {
                committed: bytes(info.CommitTotal),
                commit_limit: bytes(info.CommitLimit),
                paged_pool: bytes(info.KernelPaged),
                nonpaged_pool: bytes(info.KernelNonpaged),
                physical_used: bytes(info.PhysicalTotal - info.PhysicalAvailable),
                physical_total: bytes(info.PhysicalTotal),
            }
        }
    }

    pub fn commit_percent(&self) -> u32 {
        (self.committed * 100).checked_div(self.commit_limit).unwrap_or(0) as u32
    }
}

pub fn gigabytes(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1 << 30)
}
