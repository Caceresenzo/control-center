//! What is measured for each process.

use std::ops::{Index, IndexMut};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Resource {
    /// Percentage of all cores together.
    Cpu,
    /// Committed megabytes.
    Memory,
    /// Percentage of the busiest engine (3D, video decoding...).
    Gpu,
    /// Megabytes read and written per second, including from and to the cache.
    Disk,
    /// Megabytes sent and received per second.
    Network,
}

impl Resource {
    pub const COUNT: usize = 5;
    pub const ALL: [Self; Self::COUNT] = [Self::Cpu, Self::Memory, Self::Gpu, Self::Disk, Self::Network];

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "RAM",
            Self::Gpu => "GPU",
            Self::Disk => "Disk",
            Self::Network => "Net",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Committed memory",
            Self::Gpu => "GPU",
            Self::Disk => "Disk",
            Self::Network => "Network",
        }
    }

    pub fn channels(self) -> &'static [Channel] {
        match self {
            Self::Cpu => &[Channel::Cpu],
            Self::Memory => &[Channel::Memory],
            Self::Gpu => &[Channel::Gpu],
            Self::Disk => &[Channel::Read, Channel::Write],
            Self::Network => &[Channel::Received, Channel::Sent],
        }
    }

    /// Smallest value at the top of a chart, so that noise does not look like activity.
    pub fn minimum_scale(self) -> f32 {
        match self {
            Self::Cpu | Self::Gpu | Self::Memory => 1.0,
            Self::Disk | Self::Network => 0.1,
        }
    }

    pub fn format(self, amount: f32) -> String {
        let size = |megabytes: f32| match megabytes {
            1024.0.. => format!("{:.1} GB", megabytes / 1024.0),
            10.0.. => format!("{megabytes:.0} MB"),
            1.0.. => format!("{megabytes:.1} MB"),
            _ => format!("{:.0} KB", megabytes * 1024.0),
        };
        match self {
            Self::Cpu | Self::Gpu => format!("{amount:.1}%"),
            Self::Memory if amount < 1024.0 => format!("{amount:.0} MB"),
            Self::Memory => size(amount),
            Self::Disk | Self::Network => format!("{}/s", size(amount)),
        }
    }
}

/// What a resource is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Channel {
    Cpu,
    Memory,
    Gpu,
    Read,
    Write,
    Received,
    Sent,
}

impl Channel {
    pub const COUNT: usize = 7;

    fn resource(self) -> Resource {
        match self {
            Self::Cpu => Resource::Cpu,
            Self::Memory => Resource::Memory,
            Self::Gpu => Resource::Gpu,
            Self::Read | Self::Write => Resource::Disk,
            Self::Received | Self::Sent => Resource::Network,
        }
    }

    pub fn format(self, amount: f32) -> String {
        self.resource().format(amount)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Gpu => "GPU",
            Self::Read => "Read",
            Self::Write => "Write",
            Self::Received => "Received",
            Self::Sent => "Sent",
        }
    }
}

/// An amount of every channel.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Amounts([f32; Channel::COUNT]);

impl Amounts {
    /// Total of a resource, all channels included.
    pub fn of(&self, resource: Resource) -> f32 {
        resource.channels().iter().map(|&channel| self[channel]).sum()
    }

    pub fn add(&mut self, other: &Self) {
        self.0.iter_mut().zip(other.0).for_each(|(total, amount)| *total += amount);
    }

    /// Keeps the largest of each.
    pub fn raise(&mut self, other: &Self) {
        self.0.iter_mut().zip(other.0).for_each(|(largest, amount)| *largest = largest.max(amount));
    }

    /// Divides everything by `count`, except memory by `memory_count`.
    pub fn average(&mut self, count: u32, memory_count: u32) {
        let memory = self[Channel::Memory] / memory_count.max(1) as f32;
        self.0.iter_mut().for_each(|total| *total /= count.max(1) as f32);
        self[Channel::Memory] = memory;
    }
}

impl Index<Channel> for Amounts {
    type Output = f32;

    fn index(&self, channel: Channel) -> &f32 {
        &self.0[channel as usize]
    }
}

impl IndexMut<Channel> for Amounts {
    fn index_mut(&mut self, channel: Channel) -> &mut f32 {
        &mut self.0[channel as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_amounts() {
        let speeds = [0.0, 0.05, 2.5, 35.2, 2048.0].map(|amount| Resource::Disk.format(amount));
        assert_eq!(speeds, ["0 KB/s", "51 KB/s", "2.5 MB/s", "35 MB/s", "2.0 GB/s"]);
        assert_eq!([0.2, 459.0, 4403.2].map(|amount| Resource::Memory.format(amount)), ["0 MB", "459 MB", "4.3 GB"]);
        assert_eq!(Resource::Gpu.format(28.66), "28.7%");
    }
}
