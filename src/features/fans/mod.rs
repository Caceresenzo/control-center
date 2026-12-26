//! Clevo fan and power modes, replacing Control Center.

mod driver;
mod rules;

use driver::{Driver, Mode};
use rules::Rule;

use crate::app::{Control, Cx, Feature, MenuItem, ProgramRow, RowValue, Setting, SystemEvent, Values};
use crate::platform::programs;

const PROGRAMS: &str = "programs";
/// Mode to go back to once the user stops watching something. Empty the rest of the time.
const MODE_BEFORE_WATCHING: &str = "mode_before_watching";
const WATCHING_MODE: Mode = Mode::Quiet;

#[derive(Default)]
pub struct Fans {
    restored: bool,
    /// The first one matching a program applies.
    rules: Vec<Rule>,
}

impl Fans {
    /// Sends the saved mode again after the controller lost it.
    fn restore(&self) {
        if let Ok(driver) = Driver::open() {
            if let Some(mode) = driver.saved_mode() {
                driver.apply_mode(mode);
            }
        }
    }
}

// The driver is only loaded while it is used: it is larger than this whole app.
impl Feature for Fans {
    fn id(&self) -> &'static str {
        "fans"
    }

    fn title(&self) -> &'static str {
        "Fan modes"
    }

    fn start(&mut self, cx: &Cx) {
        let lines = cx.get_list(PROGRAMS).unwrap_or_default();
        self.rules = lines.iter().map(|line| Rule::parse(line)).collect();
    }

    fn settings(&self) -> Vec<Setting> {
        let row = |rule: &Rule| ProgramRow { program: rule.program.clone(), value: rule.mode.label().into() };
        vec![Setting {
            key: PROGRAMS,
            label: "Change mode when these programs open",
            help: "Click a mode to change it. If several lines match, the first one is used. \
                   The mode stays when the program closes.",
            control: Control::Programs {
                rows: self.rules.iter().map(row).collect(),
                value_title: "Mode",
                value: RowValue::Option {
                    names: Mode::ALL.map(Mode::label).into(),
                    default: rules::DEFAULT_MODE.label(),
                },
            },
        }]
    }

    fn save_settings(&mut self, cx: &Cx, values: &Values) -> Result<(), String> {
        let Some(rows) = values.programs(PROGRAMS) else { return Ok(()) };
        self.rules = rows.iter().map(|row| Rule::new(&row.program, &row.value)).collect();
        cx.set_list(PROGRAMS, &self.rules.iter().map(Rule::to_line).collect::<Vec<_>>());
        Ok(())
    }

    fn program_opened(&mut self, _cx: &Cx, path: &str) {
        let Some(rule) = self.rules.iter().find(|rule| programs::matches(&rule.program, path)) else { return };
        if let Ok(driver) = Driver::open() {
            if driver.saved_mode() != Some(rule.mode) {
                driver.change_mode(rule.mode);
            }
        }
    }

    fn watching_changed(&mut self, cx: &Cx, is_watching: bool) {
        let driver = match Driver::open() {
            Ok(driver) => driver,
            Err(error) => return cx.notify(&error),
        };
        let (current, before) = (driver.saved_mode(), cx.get(MODE_BEFORE_WATCHING).and_then(Mode::from_number));
        if is_watching {
            // Already known if the app restarted meanwhile.
            if let Some(current) = current.filter(|_| before.is_none()) {
                cx.set(MODE_BEFORE_WATCHING, current as u8);
                driver.change_mode(WATCHING_MODE);
            }
        } else {
            cx.set(MODE_BEFORE_WATCHING, "");
            // Unless another mode was chosen meanwhile, by the user or for a program.
            if let Some(before) = before.filter(|_| current == Some(WATCHING_MODE)) {
                driver.change_mode(before);
            }
        }
    }

    fn tick(&mut self, _cx: &Cx) {
        // Not in `start`, to show the tray icon sooner.
        if !self.restored {
            self.restored = true;
            self.restore();
        }
    }

    fn system_event(&mut self, _cx: &Cx, event: SystemEvent) {
        if event == SystemEvent::Resumed {
            self.restore();
        }
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        let driver = match Driver::open() {
            Ok(driver) => driver,
            Err(error) => return vec![MenuItem::Info(format!("Fans: {error}"))],
        };
        let reading = driver.read();
        let current = driver.saved_mode();
        let mut items = vec![MenuItem::Info(format!(
            "Fans: CPU {} °C, {} rpm / GPU {} °C, {} rpm",
            reading.cpu.temperature, reading.cpu.rpm, reading.gpu.temperature, reading.gpu.rpm
        ))];
        items.extend(Mode::ALL.map(|mode| MenuItem::Choice {
            id: mode as u8,
            label: mode.label().into(),
            selected: current == Some(mode),
        }));
        items
    }

    fn command(&mut self, cx: &Cx, id: u8) {
        let Some(mode) = Mode::from_number(id) else { return };
        match Driver::open() {
            Ok(driver) => driver.change_mode(mode),
            Err(error) => cx.notify(&error),
        }
    }
}
