//! Which mode to use for which program.

use super::driver::Mode;

pub const DEFAULT_MODE: Mode = Mode::Performance;

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// Name of a program or, with a `\`, part of its path.
    pub program: String,
    pub mode: Mode,
}

impl Rule {
    pub fn new(program: &str, mode: &str) -> Self {
        Self { program: program.into(), mode: find_mode(mode).unwrap_or(DEFAULT_MODE) }
    }

    /// Reads what `to_line` writes. The mode can be missing.
    pub fn parse(line: &str) -> Self {
        // Paths may contain `=` as well: only what follows the last one can be a mode.
        let with_mode = line.rsplit_once('=').and_then(|(program, name)| Some((program, find_mode(name)?)));
        let (program, mode) = with_mode.unwrap_or((line, DEFAULT_MODE));
        Self { program: program.trim().trim_matches('"').into(), mode }
    }

    pub fn to_line(&self) -> String {
        format!("{} = {}", self.program, self.mode.label())
    }
}

fn find_mode(name: &str) -> Option<Mode> {
    let simplify = |name: &str| name.replace(' ', "").to_lowercase();
    Mode::ALL.into_iter().find(|mode| simplify(mode.label()) == simplify(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_modes() {
        let read = |line| {
            let Rule { program, mode } = Rule::parse(line);
            (program, mode)
        };
        assert_eq!(read("a.exe"), ("a.exe".into(), Mode::Performance));
        assert_eq!(read("a.exe = power saving"), ("a.exe".into(), Mode::PowerSaving));
        assert_eq!(read(r"C:\x=y\a.exe"), (r"C:\x=y\a.exe".into(), Mode::Performance));
        assert_eq!(read(r"C:\x=y\a.exe = Quiet"), (r"C:\x=y\a.exe".into(), Mode::Quiet));
    }

    #[test]
    fn reads_back_what_it_writes() {
        for mode in Mode::ALL {
            let rule = Rule { program: r"C:\a = b\c.exe".into(), mode };
            assert_eq!(Rule::parse(&rule.to_line()), rule);
        }
    }
}
