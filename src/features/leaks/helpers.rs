//! Processes to end after DWM restarted, because they may stay attached to the previous one.
//!
//! By default, those drawing the windows of Chromium programs (Chrome, Edge, VS Code, Discord...),
//! which otherwise sometimes stop updating. The program starts a new one, without losing anything.
//! After several in a few minutes, however, it gives up on hardware acceleration until restarted.

use std::collections::HashSet;

use crate::app::Section;
use crate::platform::process::{self, Details, Process};

pub const SETTING: &str = "helpers";
const DEFAULT: [&str; 1] = ["--type=gpu-process"];

/// The patterns chosen by the user.
pub fn patterns() -> Vec<String> {
    let chosen = Section::of(super::ID).get_list(SETTING);
    chosen.unwrap_or_else(|| DEFAULT.map(String::from).to_vec())
}

/// Ends the matching processes. Returns the number of programs they belong to.
pub fn end() -> usize {
    let found = find(&patterns()).into_iter();
    let ended = found.filter(|(process, _)| process::end(process.pid, process.created).is_ok());
    ended.map(|(process, _)| process.name).collect::<HashSet<_>>().len()
}

/// Paths of the programs whose processes `end` would end now, sorted by name.
pub fn programs(patterns: &[String]) -> Vec<String> {
    let mut found = find(patterns);
    found.sort_by_key(|(process, _)| process.name.to_lowercase());
    found.dedup_by_key(|(process, _)| process.name.to_lowercase());
    found.into_iter().map(|(process, path)| path.unwrap_or(process.name)).collect()
}

/// Matching processes of this session, with their path, except those that cannot be ended.
fn find(patterns: &[String]) -> Vec<(Process, Option<String>)> {
    let mut found = Vec::new();
    for process in process::in_session() {
        let Details { path, command } = Details::read(process.pid);
        let command = command.unwrap_or_default();
        let is_match = patterns.iter().any(|pattern| matches(pattern, &process.name, &command));
        if is_match && process.pid != std::process::id() && process::can_end(process.pid) {
            found.push((process, path));
        }
    }
    found
}

/// A pattern is the name of a program, arguments of its command line, or both.
fn matches(pattern: &str, name: &str, command: &str) -> bool {
    let has_argument = |wanted: &str| command.split_whitespace().any(|argument| argument.trim_matches('"') == wanted);
    let mut words = pattern.split_whitespace().peekable();
    words.peek().is_some()
        && words.all(|word| {
            if word.to_lowercase().ends_with(".exe") {
                word.eq_ignore_ascii_case(name)
            } else {
                has_argument(word)
            }
        })
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;

    use super::*;

    const GPU: &str = r#""C:\Program Files\Chrome\chrome.exe" --type=gpu-process --lang=fr"#;

    #[test]
    fn recognizes_chromium_graphics_processes() {
        let is_default = |command: &str| matches(DEFAULT[0], "chrome.exe", command);
        assert!(is_default(GPU));
        assert!(!is_default(r#""C:\Program Files\Chrome\chrome.exe" --type=renderer"#));
        assert!(!is_default(r#""C:\Program Files\Chrome\chrome.exe""#));
        assert!(!is_default("chrome.exe --type=gpu-process-something"));
        assert!(!is_default(""));
    }

    #[test]
    fn combines_names_and_arguments() {
        assert!(matches("Chrome.exe", "chrome.exe", ""));
        assert!(matches("chrome.exe --type=gpu-process", "chrome.exe", GPU));
        assert!(!matches("code.exe --type=gpu-process", "chrome.exe", GPU));
        assert!(!matches("  ", "chrome.exe", GPU));
    }

    #[test]
    fn previews_each_program_once() {
        let spawn = || {
            let ping = std::process::Command::new("ping").args(["-n", "30", "127.0.0.9"]).stdout(Stdio::null()).spawn();
            ping.unwrap()
        };
        let mut children = [spawn(), spawn()];
        let found = programs(&["ping.exe 127.0.0.9".into(), "127.0.0.9".into()]);
        children.iter_mut().for_each(|child| child.kill().unwrap());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].to_lowercase().ends_with(r"\ping.exe"));
        // Windows would crash without it.
        assert!(programs(&["csrss.exe".into()]).is_empty());
    }
}
