//! Resources used by every process over the last minutes, including those that ended.

use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::rc::Rc;

use super::resource::{Amounts, Channel, Resource};
use super::system;
use crate::app::TICK_SECONDS;
use crate::platform::network::Traffic;
use crate::platform::process::{Details, Process};

pub const DEFAULT_MINUTES: u32 = 5;

const TICKS_PER_SECOND: f64 = 1e7;
const MEGABYTE: f64 = 1048576.0;

type ProcessId = u32;
/// Index in `History::names`.
pub type NameId = u32;

#[derive(Clone)]
struct Name {
    text: String,
    /// Program of the first process seen with this name.
    path: Option<Rc<str>>,
}

#[derive(Clone)]
struct Info {
    name: NameId,
    label: Option<String>,
    pid: u32,
    created: i64,
    path: Option<Rc<str>>,
    command: Option<Rc<str>>,
    counters: Counters,
    last_sample: u64,
}

/// Totals since the process started.
#[derive(Clone, Copy, Default)]
struct Counters {
    cpu_time: u64,
    read: u64,
    written: u64,
}

#[derive(Clone, Copy)]
struct Usage {
    process: ProcessId,
    name: NameId,
    amounts: Amounts,
}

impl Usage {
    fn is_in(&self, row: Key) -> bool {
        match row {
            Key::Name(name) => self.name == name,
            Key::Process(process) => self.process == process,
        }
    }
}

/// What a row stands for, stable from one refresh to the next.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Process(ProcessId),
    Name(NameId),
}

/// Usage of a process, or of all processes sharing a name.
pub struct Row {
    pub key: Key,
    pub group: NameId,
    pub name: String,
    pub path: Option<Rc<str>>,
    /// Memory outside processes.
    pub is_system: bool,
    /// `None` for several processes.
    pub pid: Option<u32>,
    /// Number of processes, and how many of them are still running.
    pub total: u32,
    pub running: u32,
    /// Over the whole period, except memory: over the time the process was running.
    pub average: Amounts,
    pub peak: Amounts,
}

/// One process behind a row.
#[derive(Clone)]
pub struct Member {
    pub pid: u32,
    pub created: i64,
    pub name: String,
    pub path: Option<Rc<str>>,
    pub command: Option<Rc<str>>,
    pub is_running: bool,
}

/// The process name using the most of a resource during a period.
pub struct Leader {
    pub resource: Resource,
    /// Usage of all processes with this name.
    pub average: f32,
    /// The one using the most.
    pub largest: Member,
}

pub struct Period {
    pub samples: Range<usize>,
    /// One per resource, in the order of `Resource::ALL`. `None` when it was not used at all.
    pub leaders: [Option<Leader>; Resource::COUNT],
}

#[derive(Clone)]
pub struct History {
    /// Largest number of samples.
    capacity: usize,
    samples: VecDeque<Vec<Usage>>,
    sample_count: u64,
    /// Time of the last sample, in 100 ns units since 1601.
    sampled_at: Option<i64>,
    processes: HashMap<ProcessId, Info>,
    ids: HashMap<(u32, i64), ProcessId>,
    next_id: ProcessId,
    names: Vec<Name>,
    name_ids: HashMap<String, NameId>,
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_MINUTES)
    }
}

/// Recording.
impl History {
    pub fn new(minutes: u32) -> Self {
        Self {
            capacity: (minutes * 60 / TICK_SECONDS) as usize,
            samples: VecDeque::new(),
            sample_count: 0,
            sampled_at: None,
            processes: HashMap::new(),
            ids: HashMap::new(),
            next_id: 0,
            names: Vec::new(),
            name_ids: HashMap::new(),
        }
    }

    /// Whether some sample includes this process.
    pub fn knows(&self, process: &Process) -> bool {
        self.ids.contains_key(&(process.pid, process.created))
    }

    /// Changes how much is remembered. Keeps the most recent samples.
    pub fn set_minutes(&mut self, minutes: u32) {
        self.capacity = (minutes * 60 / TICK_SECONDS) as usize;
        self.forget_old_samples();
    }

    pub fn minutes(&self) -> u32 {
        self.capacity as u32 * TICK_SECONDS / 60
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// `gpu` and `traffic` are the usage by PID since the previous call. `read_details` is called with a PID, once per process.
    pub fn record(
        &mut self,
        now: i64,
        cores: u32,
        processes: Vec<Process>,
        gpu: &HashMap<u32, f32>,
        traffic: &HashMap<u32, Traffic>,
        read_details: impl Fn(u32) -> Details,
    ) {
        self.sample_count += 1;
        let previous = self.sampled_at.replace(now);
        let seconds = previous.map_or(1.0, |time| (now - time).max(1) as f64 / TICKS_PER_SECOND);

        let mut sample = Vec::with_capacity(processes.len());
        for process in processes {
            let counters =
                Counters { cpu_time: process.cpu_time, read: process.bytes_read, written: process.bytes_written };
            let (pid, memory) = (process.pid, process.memory);
            // A process seen for the first time counts in full only if it really just started.
            let started_since = previous.is_some_and(|time| process.created >= time);
            let initial = if started_since { Counters::default() } else { counters };
            let id = self.identify(process, initial, &read_details);

            let info = self.processes.get_mut(&id).expect("just identified");
            let last = std::mem::replace(&mut info.counters, counters);
            info.last_sample = self.sample_count;
            let rate = |new: u64, old: u64| new.saturating_sub(old) as f64 / seconds;
            let cpu = rate(counters.cpu_time, last.cpu_time) / TICKS_PER_SECOND / f64::from(cores) * 100.0;

            let speed = |bytes: f64| (bytes / MEGABYTE) as f32;
            // Before the first sample, traffic was not being counted for a known time.
            let traffic = traffic.get(&pid).copied().filter(|_| previous.is_some()).unwrap_or_default();
            let mut amounts = Amounts::default();
            amounts[Channel::Cpu] = cpu.min(100.0) as f32;
            amounts[Channel::Memory] = (memory as f64 / MEGABYTE) as f32;
            amounts[Channel::Gpu] = gpu.get(&pid).copied().unwrap_or(0.0);
            amounts[Channel::Read] = speed(rate(counters.read, last.read));
            amounts[Channel::Write] = speed(rate(counters.written, last.written));
            amounts[Channel::Received] = speed(traffic.received as f64 / seconds);
            amounts[Channel::Sent] = speed(traffic.sent as f64 / seconds);
            sample.push(Usage { process: id, name: info.name, amounts });
        }
        self.samples.push_back(sample);
        self.forget_old_samples();
    }

    /// Forgets every sample.
    pub fn clear(&mut self) {
        // Names keep their identifiers, as the window remembers some.
        let (names, name_ids) = (std::mem::take(&mut self.names), std::mem::take(&mut self.name_ids));
        *self = Self { capacity: self.capacity, names, name_ids, next_id: self.next_id, ..Self::default() };
    }

    /// Finds the identifier of a process, or registers it.
    fn identify(&mut self, process: Process, initial: Counters, read_details: impl Fn(u32) -> Details) -> ProcessId {
        let key = (process.pid, process.created);
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        let details = read_details(process.pid);
        let name = self.intern(process.name, details.path.as_deref());
        // Processes of the same program share the text of its path.
        let path = self.names[name as usize].path.clone();
        let path = path.filter(|path| Some(&**path) == details.path.as_deref());
        let info = Info {
            name,
            label: process.label,
            pid: process.pid,
            created: process.created,
            path: path.or_else(|| details.path.map(Rc::from)),
            command: details.command.map(Rc::from),
            counters: initial,
            last_sample: 0,
        };
        self.next_id += 1;
        self.ids.insert(key, self.next_id);
        self.processes.insert(self.next_id, info);
        self.next_id
    }

    fn intern(&mut self, name: String, path: Option<&str>) -> NameId {
        if let Some(&id) = self.name_ids.get(&name) {
            return id;
        }
        let id = self.names.len() as NameId;
        self.names.push(Name { text: name.clone(), path: path.map(Rc::from) });
        self.name_ids.insert(name, id);
        id
    }

    fn forget_old_samples(&mut self) {
        let excess = self.samples.len().saturating_sub(self.capacity);
        self.samples.drain(..excess);
        let oldest = self.sample_count - self.samples.len() as u64;
        self.processes.retain(|_, info| info.last_sample > oldest);
        let processes = &self.processes;
        self.ids.retain(|_, id| processes.contains_key(id));
    }
}

/// Reading. These run while the user drags the selection: names are dense, so sums by name use
/// plain arrays rather than hash maps.
impl History {
    pub fn name(&self, name: NameId) -> &str {
        &self.names[name as usize].text
    }

    /// Every sample. Methods taking a range of samples accept any part of it.
    pub fn all(&self) -> Range<usize> {
        0..self.samples.len()
    }

    /// One row per process name.
    pub fn groups(&self, range: Range<usize>) -> Vec<Row> {
        let mut rows: Vec<Option<(Row, u32)>> = Vec::new();
        rows.resize_with(self.names.len(), || None);
        let mut totals = Totals::new(self.names.len());
        for sample in self.samples.range(range.clone()) {
            for (name, total) in totals.sum(sample) {
                let new_row = || (self.new_row(Key::Name(name), name), 0);
                let (row, presence) = rows[name as usize].get_or_insert_with(new_row);
                row.average.add(total);
                row.peak.raise(total);
                *presence += 1;
            }
        }
        // Lists each process once, whatever the number of samples it is in.
        for (id, info) in &self.processes {
            if let Some((row, _)) = &mut rows[info.name as usize] {
                if self.is_in(*id, info, &range) {
                    row.total += 1;
                    row.is_system = info.pid == system::PID;
                    row.running += u32::from(self.is_running(info));
                    row.pid = (row.total == 1).then_some(info.pid);
                }
            }
        }
        rows.into_iter().flatten().map(|(row, presence)| finish(row, range.len(), presence)).collect()
    }

    /// One row per process with this name.
    pub fn processes(&self, name: NameId, range: Range<usize>) -> Vec<Row> {
        let mut rows: HashMap<ProcessId, (Row, u32)> = HashMap::new();
        for usage in self.samples.range(range.clone()).flatten().filter(|usage| usage.name == name) {
            let (row, presence) = rows.entry(usage.process).or_insert_with(|| {
                let info = &self.processes[&usage.process];
                let row = self.new_row(Key::Process(usage.process), name);
                let name = self.own_name(info);
                (Row { name, pid: Some(info.pid), total: 1, running: u32::from(self.is_running(info)), ..row }, 0)
            });
            row.average.add(&usage.amounts);
            row.peak.raise(&usage.amounts);
            *presence += 1;
        }
        rows.into_values().map(|(row, presence)| finish(row, range.len(), presence)).collect()
    }

    fn new_row(&self, key: Key, group: NameId) -> Row {
        let Name { text, path } = &self.names[group as usize];
        Row {
            key,
            group,
            is_system: false,
            name: text.clone(),
            path: path.clone(),
            pid: None,
            total: 0,
            running: 0,
            average: Amounts::default(),
            peak: Amounts::default(),
        }
    }

    /// Name of a process by itself, outside its group.
    fn own_name(&self, info: &Info) -> String {
        info.label.clone().unwrap_or_else(|| self.names[info.name as usize].text.clone())
    }

    fn is_running(&self, info: &Info) -> bool {
        info.last_sample == self.sample_count
    }

    /// Whether some sample of the range includes the process.
    fn is_in(&self, id: ProcessId, info: &Info, range: &Range<usize>) -> bool {
        // Its samples are consecutive, so looking at the last one it can be in is enough.
        let forgotten = self.sample_count - self.samples.len() as u64;
        let last = (info.last_sample - forgotten - 1) as usize;
        let candidate = last.min(range.end.saturating_sub(1));
        candidate >= range.start && self.samples[candidate].iter().any(|usage| usage.process == id)
    }

    /// The processes behind a row, oldest first.
    pub fn members(&self, key: Key) -> Vec<Member> {
        let is_member = |id: ProcessId, info: &Info| match key {
            Key::Process(process) => process == id,
            Key::Name(name) => name == info.name,
        };
        let members = self.processes.iter().filter(|(&id, info)| is_member(id, info));
        let mut members: Vec<Member> = members.map(|(_, info)| self.member(info)).collect();
        members.sort_by_key(|member| member.created);
        members
    }

    fn member(&self, info: &Info) -> Member {
        Member {
            pid: info.pid,
            created: info.created,
            name: self.own_name(info),
            path: info.path.clone(),
            command: info.command.clone(),
            is_running: self.is_running(info),
        }
    }

    /// What used the most of a resource in one sample: at most `count` names or, for a row, processes behind it.
    pub fn top(&self, resource: Resource, count: usize, sample: usize, row: Option<Key>) -> Vec<(String, f32)> {
        let Some(sample) = self.samples.get(sample) else { return Vec::new() };
        let mut entries: Vec<(Key, f32)> = match row {
            None => {
                let mut totals = Totals::new(self.names.len());
                totals.sum(sample).map(|(name, total)| (Key::Name(name), total.of(resource))).collect()
            }
            Some(row) => {
                let usages = sample.iter().filter(|usage| usage.is_in(row));
                usages.map(|usage| (Key::Process(usage.process), usage.amounts.of(resource))).collect()
            }
        };
        entries.retain(|(_, amount)| *amount > 0.0);
        entries.sort_by(|a, b| b.1.total_cmp(&a.1));
        entries.truncate(count);
        entries.into_iter().map(|(key, amount)| (self.describe(key), amount)).collect()
    }

    /// Name, with the PID for a single process.
    pub fn describe(&self, key: Key) -> String {
        match key {
            Key::Name(name) => self.name(name).into(),
            Key::Process(id) => match self.processes.get(&id) {
                Some(info) if info.pid == system::PID => self.own_name(info),
                Some(info) => format!("{} ({})", self.own_name(info), info.pid),
                None => String::new(),
            },
        }
    }

    /// What dominated each period of `length` samples, oldest first. Periods keep the same limits
    /// as new samples arrive, so the first and last ones may be shorter.
    pub fn periods(&self, length: usize) -> Vec<Period> {
        let forgotten = self.sample_count as usize - self.samples.len();
        let mut totals = Totals::new(self.names.len());
        let mut periods = Vec::new();
        let mut start = 0;
        while start < self.samples.len() {
            let end = (start + length - (forgotten + start) % length).min(self.samples.len());
            let by_name: Vec<(NameId, Amounts)> =
                totals.sum(self.samples.range(start..end).flatten()).map(|(name, total)| (name, *total)).collect();
            let leaders = Resource::ALL.map(|resource| self.leader(resource, &by_name, start..end));
            periods.push(Period { samples: start..end, leaders });
            start = end;
        }
        periods
    }

    fn leader(&self, resource: Resource, by_name: &[(NameId, Amounts)], samples: Range<usize>) -> Option<Leader> {
        let (name, total) = by_name.iter().max_by(|a, b| a.1.of(resource).total_cmp(&b.1.of(resource)))?;
        if total.of(resource) <= 0.0 {
            return None;
        }
        let average = total.of(resource) / samples.len() as f32;
        let mut by_process: HashMap<ProcessId, f32> = HashMap::new();
        for usage in self.samples.range(samples).flatten().filter(|usage| usage.name == *name) {
            *by_process.entry(usage.process).or_default() += usage.amounts.of(resource);
        }
        let (id, _) = by_process.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(Leader { resource, average, largest: self.member(&self.processes[&id]) })
    }

    /// Usage over time, oldest first, of one row or of everything.
    pub fn series(&self, key: Option<Key>, range: Range<usize>) -> Vec<Amounts> {
        let is_selected = |usage: &&Usage| key.is_none_or(|key| usage.is_in(key));
        let total = |sample: &Vec<Usage>| {
            let mut total = Amounts::default();
            sample.iter().filter(is_selected).for_each(|usage| total.add(&usage.amounts));
            total
        };
        self.samples.range(range).map(total).collect()
    }
}

/// Turns sums into averages.
fn finish(mut row: Row, samples: usize, presence: u32) -> Row {
    row.average.average(samples as u32, presence);
    row
}

/// Sums usages by name. Reused from one sample to the next to avoid allocating.
struct Totals {
    by_name: Vec<Amounts>,
    /// Names with an amount.
    used: Vec<NameId>,
    is_used: Vec<bool>,
}

impl Totals {
    fn new(names: usize) -> Self {
        Self { by_name: vec![Amounts::default(); names], used: Vec::new(), is_used: vec![false; names] }
    }

    fn sum<'a>(&mut self, usages: impl IntoIterator<Item = &'a Usage>) -> impl Iterator<Item = (NameId, &Amounts)> {
        for name in self.used.drain(..) {
            self.by_name[name as usize] = Amounts::default();
            self.is_used[name as usize] = false;
        }
        for usage in usages {
            let index = usage.name as usize;
            if !std::mem::replace(&mut self.is_used[index], true) {
                self.used.push(usage.name);
            }
            self.by_name[index].add(&usage.amounts);
        }
        self.used.iter().map(|&name| (name, &self.by_name[name as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Resource::*;

    const SECOND: i64 = 10_000_000;
    const CAPACITY: usize = 150;

    fn process(pid: u32, created: i64, name: &str, cpu_seconds: f64, megabytes: u64) -> Process {
        Process {
            pid,
            session: 0,
            created,
            name: name.into(),
            label: None,
            cpu_time: (cpu_seconds * SECOND as f64) as u64,
            memory: megabytes << 20,
            bytes_read: 0,
            bytes_written: 0,
        }
    }

    fn record(history: &mut History, seconds: i64, processes: Vec<Process>) {
        let details = |pid| Details { path: None, command: Some(format!("run {pid}")) };
        history.record(seconds * SECOND, 1, processes, &HashMap::new(), &HashMap::new(), details);
    }

    fn group<'a>(rows: &'a [Row], name: &str) -> &'a Row {
        rows.iter().find(|row| row.name == name).unwrap()
    }

    #[test]
    fn measures_cpu_between_samples() {
        let mut history = History::default();
        for (seconds, cpu, memory) in [(100, 50.0, 10), (102, 54.0, 30)] {
            let processes = vec![process(1, 0, "old", cpu, memory)];
            history.record(seconds * SECOND, 4, processes, &HashMap::new(), &HashMap::new(), |_| Details::default());
        }
        let rows = history.groups(history.all());
        // 4 s of CPU out of 2 s * 4 cores. The 50 s used before the recording do not count.
        assert_eq!((rows[0].average.of(Cpu), rows[0].peak.of(Cpu)), (25.0, 50.0));
        assert_eq!((rows[0].average.of(Memory), rows[0].peak.of(Memory)), (20.0, 30.0));
    }

    #[test]
    fn measures_disk_network_and_gpu() {
        let mut history = History::default();
        for (seconds, megabytes) in [(0, 100), (2, 106)] {
            let mut busy = process(1, -1, "busy", 0.0, 1);
            busy.bytes_read = megabytes << 20;
            busy.bytes_written = (megabytes / 2) << 20;
            let gpu = HashMap::from([(1, 40.0), (99, 80.0)]);
            let traffic = HashMap::from([(1, Traffic { received: 8 << 20, sent: 2 << 20 })]);
            history.record(seconds * SECOND, 1, vec![busy], &gpu, &traffic, |_| Details::default());
        }
        let peak = history.groups(history.all())[0].peak;
        assert_eq!((peak[Channel::Read], peak[Channel::Write], peak.of(Disk)), (3.0, 1.5, 4.5));
        assert_eq!((peak[Channel::Received], peak[Channel::Sent], peak.of(Gpu)), (4.0, 1.0, 40.0));
    }

    #[test]
    fn counts_new_processes_from_their_start() {
        let mut history = History::default();
        record(&mut history, 100, vec![]);
        record(&mut history, 102, vec![process(1, 101 * SECOND, "new", 1.0, 1)]);
        assert_eq!(history.groups(history.all())[0].peak.of(Cpu), 50.0);
    }

    #[test]
    fn remembers_ended_processes_until_they_leave_the_window() {
        let mut history = History::default();
        record(&mut history, 0, vec![process(1, 0, "gone", 0.0, 1)]);
        record(&mut history, 2, vec![process(2, 0, "alive", 0.0, 1)]);
        assert_eq!(group(&history.groups(history.all()), "gone").running, 0);
        for i in 2..=CAPACITY as i64 {
            record(&mut history, i * 2, vec![process(2, 0, "alive", 0.0, 1)]);
        }
        let rows = history.groups(history.all());
        assert_eq!((rows.len(), history.ids.len(), rows[0].running), (1, 1, 1));
    }

    #[test]
    fn a_reused_pid_is_another_process() {
        let mut history = History::default();
        record(&mut history, 0, vec![process(1, -1, "x", 9.0, 1)]);
        record(&mut history, 2, vec![process(1, SECOND, "x", 1.0, 1)]);
        let rows = history.groups(history.all());
        assert_eq!((rows[0].total, rows[0].running, rows[0].peak.of(Cpu)), (2, 1, 50.0));
        assert_eq!(history.processes(rows[0].group, history.all()).len(), 2);
    }

    #[test]
    fn groups_by_name() {
        let mut history = History::default();
        record(&mut history, 0, vec![process(1, 0, "x", 0.0, 10), process(2, 0, "x", 0.0, 20)]);
        let rows = history.groups(history.all());
        assert_eq!((rows.len(), rows[0].total, rows[0].pid, rows[0].peak.of(Memory)), (1, 2, None, 30.0));
        assert_eq!(history.series(Some(rows[0].key), history.all())[0].of(Memory), 30.0);
        assert_eq!(history.series(None, history.all())[0].of(Memory), 30.0);
        let mut processes = history.processes(rows[0].group, history.all());
        processes.sort_by_key(|row| row.pid);
        assert_eq!((processes[1].pid, processes[1].average.of(Memory)), (Some(2), 20.0));
        assert_eq!(history.series(Some(processes[1].key), history.all())[0].of(Memory), 20.0);
    }

    #[test]
    fn finds_the_largest_processes_of_a_sample() {
        let mut history = History::default();
        let processes = vec![process(1, 0, "x", 0.0, 10), process(2, 0, "x", 0.0, 20), process(3, 0, "y", 0.0, 25)];
        record(&mut history, 0, processes);
        assert_eq!(history.top(Memory, 1, 0, None), [("x".to_string(), 30.0)]);
        assert!(history.top(Cpu, 1, 0, None).is_empty());
        assert!(history.top(Memory, 1, 9, None).is_empty());
        // Of a row: its processes.
        let row = group(&history.groups(history.all()), "x").key;
        assert_eq!(history.top(Memory, 5, 0, Some(row)), [("x (2)".to_string(), 20.0), ("x (1)".to_string(), 10.0)]);
    }

    #[test]
    fn clearing_keeps_name_identifiers() {
        let mut history = History::default();
        record(&mut history, 0, vec![process(1, 0, "a", 0.0, 1), process(2, 0, "b", 0.0, 1)]);
        let before = group(&history.groups(history.all()), "b").key;
        history.clear();
        record(&mut history, 0, vec![process(2, 0, "b", 0.0, 1)]);
        assert_eq!(group(&history.groups(history.all()), "b").key, before);
    }

    #[test]
    fn a_range_only_counts_its_samples() {
        let mut history = History::default();
        record(&mut history, 0, vec![process(1, -1, "early", 0.0, 10), process(3, -1, "late", 0.0, 0)]);
        for i in 1..=4 {
            record(&mut history, i * 2, vec![process(2, -1, "late", i as f64, 10 * i as u64)]);
        }
        let rows = history.groups(3..5);
        // The other "late" process ended before the range.
        assert_eq!((rows.len(), rows[0].name.as_str(), rows[0].total, rows[0].pid), (1, "late", 1, Some(2)));
        assert_eq!((rows[0].average.of(Cpu), rows[0].average.of(Memory)), (50.0, 35.0));
        assert_eq!(history.series(None, 3..5).iter().map(|total| total.of(Memory)).collect::<Vec<_>>(), [30.0, 40.0]);
    }

    #[test]
    fn periods_name_the_largest_process_and_keep_their_limits() {
        let mut history = History::default();
        for i in 0..CAPACITY as i64 + 3 {
            let y = process(3, -1, "y", i as f64, 25);
            record(&mut history, i * 2, vec![process(1, -1, "x", 0.0, 10), process(2, -1, "x", 0.0, 20), y]);
        }
        let periods = history.periods(5);
        // Three samples were forgotten: two are left of the first period.
        assert_eq!((periods[0].samples.clone(), periods[1].samples.clone()), (0..2, 2..7));
        assert_eq!(periods.last().unwrap().samples.end, CAPACITY);
        let [cpu, memory, gpu, ..] = &periods[1].leaders;
        let (cpu, memory) = (cpu.as_ref().unwrap(), memory.as_ref().unwrap());
        assert_eq!((cpu.largest.name.as_str(), cpu.average), ("y", 50.0));
        assert_eq!((memory.largest.name.as_str(), memory.average), ("x", 30.0));
        assert_eq!(memory.largest.command.as_deref(), Some("run 2"));
        assert!(gpu.is_none());
    }

    #[test]
    fn members_are_the_processes_of_a_row() {
        let mut history = History::default();
        let processes = vec![process(7, 5, "x", 0.0, 1), process(8, 3, "x", 0.0, 1), process(9, 1, "y", 0.0, 1)];
        record(&mut history, 10, processes);
        let key = group(&history.groups(history.all()), "x").key;
        let pids: Vec<u32> = history.members(key).iter().map(|member| member.pid).collect();
        assert_eq!(pids, [8, 7]);
    }

    #[test]
    fn a_shorter_history_keeps_the_latest_samples() {
        let mut history = History::new(10);
        for i in 0..300 {
            record(
                &mut history,
                i * 2,
                vec![process(1, -1, "x", 0.0, i as u64), process(2 + i as u32, 0, "y", 0.0, 0)],
            );
        }
        assert_eq!((history.capacity(), history.all().end), (300, 300));
        history.set_minutes(1);
        assert_eq!((history.minutes(), history.all().end, history.processes.len()), (1, 30, 31));
        assert_eq!(history.series(None, history.all())[0].of(Memory), 270.0);
        history.clear();
        assert_eq!(history.minutes(), 1);
    }

    #[test]
    fn labels_name_the_parts_of_a_group() {
        let mut history = History::default();
        let part =
            |created, label: &str| Process { label: Some(label.into()), ..process(0, created, "[System]", 0.0, 5) };
        record(&mut history, 0, vec![part(1, "a"), part(2, "b")]);
        let groups = history.groups(history.all());
        assert_eq!((groups.len(), groups[0].name.as_str(), groups[0].peak.of(Memory)), (1, "[System]", 10.0));
        let mut names: Vec<String> =
            history.processes(groups[0].group, history.all()).into_iter().map(|row| row.name).collect();
        names.sort();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(history.members(groups[0].key)[0].name, "a");
    }
}
