//! Warms and dims the screen at night, like f.lux.

mod sun;
mod tint;

use std::time::{Duration, Instant};

use sun::Location;
use tint::{Tint, NEUTRAL_KELVIN};

use crate::app::{Control, Cx, Feature, MenuItem, Setting, SystemEvent, Values};
use crate::platform::clock;
use crate::platform::registry::{self, Root};

const FLUX_KEY: &str = r"Software\Michael Herf\flux\Preferences";
/// Games, drivers and Windows sometimes reset the ramps, so they are set again regularly.
const REAPPLY: Duration = Duration::from_secs(10);

/// Names of some steps.
const KELVINS: [(u32, &str); 7] = [
    (NEUTRAL_KELVIN, "Off"),
    (5000, "Slightly warm"),
    (4200, "Fluorescent"),
    (3400, "Halogen"),
    (2700, "Incandescent"),
    (2300, "Dim incandescent"),
    (1900, "Candle"),
];
/// Steps of the sliders: from the warmest and darkest to a normal screen.
const KELVIN_STEPS: (u32, u32) = (1900, 100);
const BRIGHTNESS_STEPS: (u32, u32) = (20, 5);
const KELVIN: &str = "kelvin";
const BRIGHTNESS: &str = "brightness";
const LATITUDE: &str = "latitude";
const LONGITUDE: &str = "longitude";
const PAUSED_UNTIL: &str = "paused_until";

const TOGGLE_PAUSE: u8 = 0;
const UNLOCK: u8 = 1;

pub struct Display {
    location: Location,
    kelvin: u32,
    brightness: u32,
    /// Dimming is off until this time (Unix seconds).
    paused_until: i64,
    /// Dimming is also off while the user watches something.
    is_watching: bool,
    /// Shown while the user changes the settings, whatever the time.
    preview: Option<Tint>,
    applied: Tint,
    applied_at: Option<Instant>,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            location: Location { latitude: 0.0, longitude: 0.0 },
            kelvin: 3400,
            brightness: 100,
            paused_until: 0,
            is_watching: false,
            preview: None,
            applied: Tint::NEUTRAL,
            applied_at: None,
        }
    }
}

impl Display {
    fn is_paused(&self) -> bool {
        clock::unix_now() < self.paused_until
    }

    fn night_tint(&self, darkness: f64) -> Tint {
        let neutral = f64::from(NEUTRAL_KELVIN);
        let kelvin = neutral + (f64::from(self.kelvin) - neutral) * darkness;
        let brightness = 1.0 + (f64::from(self.brightness) / 100.0 - 1.0) * darkness;
        Tint::new(kelvin, brightness)
    }

    fn target(&self) -> Tint {
        if let Some(preview) = self.preview {
            preview
        } else if self.is_paused() || self.is_watching {
            Tint::NEUTRAL
        } else {
            self.night_tint(sun::darkness(clock::unix_now(), self.location))
        }
    }

    fn update(&mut self) {
        let target = self.target();
        let is_stale = self.applied_at.is_some_and(|time| time.elapsed() >= REAPPLY);
        // The ramps are left alone in daylight, to preserve any color calibration.
        if target != self.applied || (is_stale && target != Tint::NEUTRAL) {
            tint::apply(target);
            self.applied = target;
            self.applied_at = Some(Instant::now());
        }
    }

    fn next_sunrise(&self) -> i64 {
        let now = clock::unix_now();
        // There may be none for months near the poles.
        sun::next_sunrise(now, self.location).unwrap_or(now + 12 * 3600)
    }

    /// What the screen does at `now`, and until when. `None` if there is nothing to tell.
    fn status(&self, now: i64) -> Option<String> {
        if self.night_tint(1.0) == Tint::NEUTRAL {
            return None;
        }
        let (text, time) = if self.is_watching {
            return Some("Normal colors while watching".into());
        } else if now < self.paused_until {
            ("Normal colors until", self.paused_until)
        } else if sun::darkness(now, self.location) > 0.0 {
            ("Night colors until", sun::next_sunrise(now, self.location)?)
        } else {
            ("Night colors from", sun::next_sunset(now, self.location)?)
        };
        Some(format!("{text} {}", clock::local_time(time)))
    }

    /// Warmth and brightness chosen in the settings window.
    fn read(&self, values: &Values) -> (u32, u32) {
        let value = |key, (first, step): (u32, u32), current| {
            values.step(key).map_or(current, |index| first + index as u32 * step)
        };
        (value(KELVIN, KELVIN_STEPS, self.kelvin), value(BRIGHTNESS, BRIGHTNESS_STEPS, self.brightness))
    }
}

/// Slider from `first` to `last`, on the step nearest to `current`.
fn steps((first, step): (u32, u32), last: u32, current: u32, label: impl Fn(u32) -> String) -> Control {
    let labels: Vec<String> = (first..=last).step_by(step as usize).map(label).collect();
    let selected = (current.clamp(first, last) - first + step / 2) / step;
    Control::Steps { selected: (selected as usize).min(labels.len() - 1), labels }
}

impl Feature for Display {
    fn id(&self) -> &'static str {
        "display"
    }

    fn title(&self) -> &'static str {
        "Screen at night"
    }

    fn settings(&self) -> Vec<Setting> {
        let kelvin_label = |kelvin: u32| match KELVINS.iter().find(|(preset, _)| *preset == kelvin) {
            Some((_, name)) => format!("{name}, {kelvin} K"),
            None => format!("{kelvin} K"),
        };
        vec![
            Setting {
                key: KELVIN,
                label: "Warmth",
                help: "Drag to see the result right away. It only stays once applied.",
                control: steps(KELVIN_STEPS, NEUTRAL_KELVIN, self.kelvin, kelvin_label),
            },
            Setting {
                key: BRIGHTNESS,
                label: "Brightness",
                help: "Windows limits very warm and dark screens, unless unlocked from the tray menu.",
                control: steps(BRIGHTNESS_STEPS, 100, self.brightness, |percent| format!("{percent}%")),
            },
        ]
    }

    fn preview_settings(&mut self, _cx: &Cx, values: &Values) {
        let (kelvin, brightness) = self.read(values);
        self.preview = Some(Tint::new(f64::from(kelvin), f64::from(brightness) / 100.0));
        self.update();
    }

    fn save_settings(&mut self, cx: &Cx, values: &Values) -> Result<(), String> {
        (self.kelvin, self.brightness) = self.read(values);
        cx.set(KELVIN, self.kelvin);
        cx.set(BRIGHTNESS, self.brightness);
        self.end_preview(cx);
        Ok(())
    }

    fn end_preview(&mut self, _cx: &Cx) {
        self.preview = None;
        self.update();
    }

    fn start(&mut self, cx: &Cx) {
        // First run: take over f.lux's settings. It stores hundredths of degrees.
        let flux = |name| registry::read_u32(Root::CurrentUser, FLUX_KEY, name);
        let flux_degrees = |name| flux(name).map(|value| f64::from(value as i32) / 100.0);
        self.location = Location {
            latitude: cx.get(LATITUDE).or_else(|| flux_degrees("Latitude")).unwrap_or(45.0),
            longitude: cx
                .get(LONGITUDE)
                .or_else(|| flux_degrees("Longitude"))
                .unwrap_or_else(|| clock::utc_offset_hours() * 15.0),
        };
        self.kelvin = cx.get(KELVIN).or_else(|| flux("Late")).unwrap_or(self.kelvin);
        self.brightness = cx.get(BRIGHTNESS).unwrap_or(self.brightness).clamp(20, 100);
        self.paused_until = cx.get(PAUSED_UNTIL).unwrap_or(0);
        cx.set(LATITUDE, self.location.latitude);
        cx.set(LONGITUDE, self.location.longitude);
        cx.set(KELVIN, self.kelvin);
        cx.set(BRIGHTNESS, self.brightness);
        self.update();
    }

    fn stop(&mut self, _cx: &Cx) {
        if self.applied != Tint::NEUTRAL {
            tint::apply(Tint::NEUTRAL);
            self.applied = Tint::NEUTRAL;
        }
    }

    fn tick(&mut self, _cx: &Cx) {
        self.update();
    }

    fn watching_changed(&mut self, _cx: &Cx, is_watching: bool) {
        self.is_watching = is_watching;
        self.update();
    }

    fn system_event(&mut self, _cx: &Cx, _event: SystemEvent) {
        // Both events reset the ramps to neutral.
        self.applied = Tint::NEUTRAL;
        self.update();
    }

    fn tray_status(&self) -> Option<String> {
        self.status(clock::unix_now())
    }

    fn menu(&mut self) -> Vec<MenuItem> {
        let sunrise = if self.is_paused() { self.paused_until } else { self.next_sunrise() };
        let label = format!("Disable until sunrise\t{}", clock::local_time(sunrise));
        let mut items = vec![MenuItem::Action { id: TOGGLE_PAUSE, label, checked: self.is_paused() }];
        if tint::is_limited(self.night_tint(1.0)) {
            items.push(MenuItem::action(UNLOCK, "Windows limits the night settings: unlock..."));
        }
        items
    }

    fn command(&mut self, cx: &Cx, id: u8) {
        match id {
            TOGGLE_PAUSE => {
                self.paused_until = if self.is_paused() { 0 } else { self.next_sunrise() };
                cx.set(PAUSED_UNTIL, self.paused_until);
                self.update();
            }
            UNLOCK => cx.notify(&match tint::unlock_full_range() {
                Ok(()) => "Full dimming range unlocked. Restart the computer to use it.".into(),
                Err(error) => format!("Could not unlock the full dimming range: {error}"),
            }),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Value;

    #[test]
    fn colors_are_normal_while_watching() {
        // Somewhere it is midnight.
        let longitude = (43_200 - clock::unix_now() % 86_400) as f64 / 240.0 - 180.0;
        let location = Location { latitude: 0.0, longitude };
        let mut display = Display { location, kelvin: 2700, ..Display::default() };
        assert_ne!(display.target(), Tint::NEUTRAL);
        display.is_watching = true;
        assert_eq!(display.target(), Tint::NEUTRAL);
    }

    #[test]
    fn tells_when_colors_change() {
        // 2024-06-20 00:00 UTC in Greenwich.
        const MIDNIGHT: i64 = 1_718_841_600;
        const NOON: i64 = MIDNIGHT + 12 * 3600;
        let location = Location { latitude: 51.4769, longitude: 0.0 };
        let mut display = Display { location, ..Display::default() };
        let starts_with = |status: Option<String>, text: &str| status.unwrap().starts_with(text);
        assert!(starts_with(display.status(MIDNIGHT), "Night colors until "));
        assert!(starts_with(display.status(NOON), "Night colors from "));
        display.paused_until = NOON;
        assert!(starts_with(display.status(MIDNIGHT), "Normal colors until "));
        display.is_watching = true;
        assert_eq!(display.status(MIDNIGHT).unwrap(), "Normal colors while watching");
        display.kelvin = NEUTRAL_KELVIN;
        assert_eq!(display.status(MIDNIGHT), None);
    }

    #[test]
    fn sliders_read_back_what_they_show() {
        let display = Display { kelvin: 3400, brightness: 85, ..Display::default() };
        let mut values = Values::default();
        for setting in display.settings() {
            let Control::Steps { labels, selected } = setting.control else { panic!("not a slider") };
            assert!(["Halogen, 3400 K", "85%"].contains(&labels[selected].as_str()), "{}", labels[selected]);
            values.0.push((setting.key, Value::Step(selected)));
        }
        assert_eq!(display.read(&values), (3400, 85));
        let last = |key| (key, Value::Step(if key == KELVIN { 46 } else { 16 }));
        assert_eq!(display.read(&Values(vec![last(KELVIN), last(BRIGHTNESS)])), (6500, 100));
    }
}
