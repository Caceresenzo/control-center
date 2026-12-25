//! Ends some programs when others open, such as the launcher of a game.

use crate::app::{Control, Cx, Feature, ProgramRow, RowValue, Setting, Values};
use crate::platform::process::{self, Details};
use crate::platform::programs;

const RULES: &str = "rules";
/// Between both programs of a stored rule. Not allowed in paths.
const SEPARATOR: char = '|';

#[derive(Default)]
pub struct AutoClose {
    /// `value` is the program to end when `program` opens.
    rules: Vec<ProgramRow>,
}

impl Feature for AutoClose {
    fn id(&self) -> &'static str {
        "autoclose"
    }

    fn title(&self) -> &'static str {
        "Automatic closing"
    }

    fn start(&mut self, cx: &Cx) {
        self.rules = cx.get_list(RULES).unwrap_or_default().iter().filter_map(|line| parse(line)).collect();
    }

    fn program_opened(&mut self, _cx: &Cx, path: &str) {
        let is_open = |rule: &&ProgramRow| programs::matches(&rule.program, path);
        let ended: Vec<String> = self.rules.iter().filter(is_open).map(|rule| rule.value.clone()).collect();
        if !ended.is_empty() {
            let opened = path.to_string();
            // Looks at every process: not on the UI thread.
            std::thread::spawn(move || end_programs(&ended, &opened));
        }
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            key: RULES,
            label: "End a program when another one opens",
            help: "For example, the launcher of a game when the game opens. It is ended without asking, \
                   so do not choose a program with unsaved work.",
            control: Control::Programs {
                rows: self.rules.clone(),
                value_title: "Program to end",
                value: RowValue::Program,
            },
        }]
    }

    fn save_settings(&mut self, cx: &Cx, values: &Values) -> Result<(), String> {
        if let Some(rules) = values.programs(RULES) {
            self.rules = rules.to_vec();
            cx.set_list(RULES, &self.rules.iter().map(to_line).collect::<Vec<_>>());
        }
        Ok(())
    }
}

fn parse(line: &str) -> Option<ProgramRow> {
    let (program, value) = line.split_once(SEPARATOR)?;
    let (program, value) = (program.trim().to_string(), value.trim().to_string());
    (!program.is_empty() && !value.is_empty()).then_some(ProgramRow { program, value })
}

fn to_line(rule: &ProgramRow) -> String {
    format!("{} {SEPARATOR} {}", rule.program, rule.value)
}

fn end_programs(patterns: &[String], opened: &str) {
    for process in process::in_session() {
        let Some(path) = Details::read(process.pid).path else { continue };
        // Both can be in the same folder, if one was chosen.
        let is_opened = path.eq_ignore_ascii_case(opened);
        if !is_opened && patterns.iter().any(|pattern| programs::matches(pattern, &path)) {
            // Refused for processes Windows needs. There is nobody to tell in the middle of a game.
            let _ = process::end(process.pid, process.created);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_it_writes() {
        let rule = ProgramRow { program: r"D:\a = b\game.exe".into(), value: r"C:\launcher.exe".into() };
        assert_eq!(parse(&to_line(&rule)), Some(rule));
        assert_eq!([parse("a.exe"), parse("a.exe | "), parse(" | b.exe")], [None, None, None]);
    }

    #[test]
    fn ends_only_the_chosen_program() {
        // A copy with its own name, not to end anything else.
        let copy = std::env::temp_dir().join(format!("control-center-test-{}.exe", std::process::id()));
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &copy).unwrap();
        let path = copy.to_string_lossy().to_string();
        let mut child = std::process::Command::new(&copy)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        end_programs(std::slice::from_ref(&path), &path);
        assert!(child.try_wait().unwrap().is_none(), "it was the program being opened");
        end_programs(&[path], r"C:\game.exe");
        assert_eq!(child.wait().unwrap().code(), Some(1));
        let _ = std::fs::remove_file(copy);
    }
}
