//! Wording of processes.

use super::history::{Leader, Member, Row};
use super::system;

/// Startup commands can be thousands of characters long.
const SHORT_COMMAND_LENGTH: usize = 400;

/// Name of a row, with the number of processes like in Task Manager.
pub fn row_name(row: &Row) -> String {
    match (row.running, row.total) {
        (0, _) => format!("{} (ended)", row.name),
        (_, 1) => row.name.clone(),
        // Its parts are not processes to count.
        _ if row.is_system => row.name.clone(),
        (running, _) => format!("{} ({running})", row.name),
    }
}

/// Name and start of the command, for a tooltip.
pub fn leader(leader: &Leader, time: &str) -> String {
    let usage = format!("{} {}, {time}", leader.resource.short_name(), leader.resource.format(leader.average));
    let Member { name, pid, command, .. } = &leader.largest;
    if *pid == system::PID {
        return format!("{name}\n{usage}");
    }
    let command = command.as_deref().unwrap_or("Startup command not available");
    let mut shortened: String = command.chars().take(SHORT_COMMAND_LENGTH).collect();
    if shortened.len() < command.len() {
        shortened += "...";
    }
    format!("{name} ({pid})\n{usage}\n{shortened}")
}

/// Full startup commands of several processes.
pub fn commands(members: &[Member]) -> String {
    let describe = |member: &Member| {
        let state = if member.is_running { "" } else { ", ended" };
        let command = member.command.as_deref().unwrap_or("Not available: protected by Windows, or ended too quickly");
        format!("{} (PID {}{state})\n{command}", member.name, member.pid)
    };
    members.iter().map(describe).collect::<Vec<_>>().join("\n\n")
}
