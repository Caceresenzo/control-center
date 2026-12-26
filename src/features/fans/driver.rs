//! Clevo's power modes and fan speeds.
//!
//! The commands were worked out from Clevo's own app and github.com/douweschulte/opencontrol.

use crate::platform::clevo::{Controller, SavedValue};

const COMMAND_READ_FANS: i32 = 12;
const COMMAND_SET: i32 = 121;
const SET_FAN_MODE: u8 = 1;
const SET_POWER_MODE: u8 = 25;
const AUTOMATIC_FANS: u8 = 0;

const SAVED_POWER_MODE: SavedValue = SavedValue { page: 1, offset: 1 };
const SAVED_FAN_MODE: SavedValue = SavedValue { page: 4, offset: 5 };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Quiet = 0,
    PowerSaving = 1,
    Performance = 2,
    Entertainment = 3,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Quiet, Self::PowerSaving, Self::Performance, Self::Entertainment];

    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|&mode| mode as u8 == number)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Quiet => "Quiet",
            Self::PowerSaving => "Power Saving",
            Self::Performance => "Performance",
            Self::Entertainment => "Entertainment",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Fan {
    pub temperature: u8,
    pub rpm: u32,
}

#[derive(Debug, PartialEq)]
pub struct Reading {
    pub cpu: Fan,
    pub gpu: Fan,
}

impl Reading {
    fn parse(data: &[u8]) -> Self {
        let fan = |rpm_offset: usize, temperature_offset: usize| {
            // The controller reports the rotation period, not the speed.
            let period = u32::from(u16::from_be_bytes([data[rpm_offset], data[rpm_offset + 1]]));
            Fan { temperature: data[temperature_offset], rpm: 2_156_250u32.checked_div(period).unwrap_or(0) }
        };
        Self { cpu: fan(2, 18), gpu: fan(4, 21) }
    }
}

pub struct Driver(Controller);

impl Driver {
    pub fn open() -> Result<Self, String> {
        Controller::open().map(Self)
    }

    pub fn read(&self) -> Reading {
        Reading::parse(&self.0.read(COMMAND_READ_FANS))
    }

    pub fn saved_mode(&self) -> Option<Mode> {
        Mode::from_number(self.0.load(SAVED_POWER_MODE))
    }

    /// Switches mode and remembers it, exactly like Clevo's tray menu.
    pub fn change_mode(&self, mode: Mode) {
        self.0.save(SAVED_FAN_MODE, AUTOMATIC_FANS);
        self.0.save(SAVED_POWER_MODE, mode as u8);
        self.apply_mode(mode);
    }

    /// Sends the mode to the controller, which forgets it when the computer turns off.
    pub fn apply_mode(&self, mode: Mode) {
        for (target, value) in [(SET_FAN_MODE, AUTOMATIC_FANS), (SET_POWER_MODE, mode as u8)] {
            self.0.send(COMMAND_SET, [value, 0, 0, target]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_real_reading() {
        let mut data = [0u8; 256];
        data[..22].copy_from_slice(&[0, 0, 4, 2, 4, 5, 0, 0, 4, 56, 0, 0, 1, 90, 0, 0, 89, 51, 90, 89, 1, 52]);
        let expected = Reading { cpu: Fan { temperature: 90, rpm: 2101 }, gpu: Fan { temperature: 52, rpm: 2095 } };
        assert_eq!(Reading::parse(&data), expected);
    }

    #[test]
    fn a_stopped_fan_has_no_speed() {
        assert_eq!(Reading::parse(&[0; 256]).cpu.rpm, 0);
    }
}
