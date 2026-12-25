//! Screen tinting through the graphics card's gamma ramps.

use crate::platform::gamma::{self, Ramp};
use crate::platform::registry::{self, Root};

/// Color temperature that leaves the screen untouched.
pub const NEUTRAL_KELVIN: u32 = 6500;

const RANGE_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM";
const RANGE_VALUE: &str = "GdiIcmGammaRange";
const FULL_RANGE: u32 = 256;
/// Without `RANGE_VALUE`, Windows rejects ramps darker than about half the normal one.
const DEFAULT_MINIMUM_GAIN: f64 = 0.51;

/// Multiplier for each color channel, from 0 to 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tint([f64; 3]);

impl Tint {
    pub const NEUTRAL: Self = Self([1.0; 3]);

    /// Approximates the color of a black body (Tanner Helland's fit), then dims it.
    pub fn new(kelvin: f64, brightness: f64) -> Self {
        let channels = if kelvin >= f64::from(NEUTRAL_KELVIN) {
            [1.0; 3]
        } else {
            let t = kelvin / 100.0;
            let green = 99.470_802_586_1 * t.ln() - 161.119_568_166_1;
            let blue = if t <= 19.0 { 0.0 } else { 138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7 };
            [1.0, green / 255.0, blue / 255.0]
        };
        Self(channels.map(|channel| (channel * brightness).clamp(0.0, 1.0)))
    }

    fn at_least(self, minimum: f64) -> Self {
        Self(self.0.map(|gain| gain.max(minimum)))
    }

    fn ramp(self) -> Ramp {
        self.0.map(|gain| std::array::from_fn(|level| (level as f64 * 257.0 * gain).round() as u16))
    }
}

/// Tints every monitor, staying within what Windows accepts.
pub fn apply(tint: Tint) {
    gamma::set(&tint.ramp(), &tint.at_least(DEFAULT_MINIMUM_GAIN).ramp());
}

/// Whether Windows will clamp this tint unless `unlock_full_range` is used.
pub fn is_limited(tint: Tint) -> bool {
    tint != tint.at_least(DEFAULT_MINIMUM_GAIN)
        && registry::read_u32(Root::LocalMachine, RANGE_KEY, RANGE_VALUE) != Some(FULL_RANGE)
}

/// Lets programs use darker ramps. Needs administrator rights, effective after a restart.
pub fn unlock_full_range() -> Result<(), String> {
    registry::write_u32(Root::LocalMachine, RANGE_KEY, RANGE_VALUE, FULL_RANGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_ramp_is_the_identity() {
        let ramp = Tint::new(f64::from(NEUTRAL_KELVIN), 1.0).ramp();
        assert_eq!((ramp[0][0], ramp[1][128], ramp[2][255]), (0, 128 * 257, u16::MAX));
    }

    #[test]
    fn warm_light_removes_blue_first() {
        let Tint([red, green, blue]) = Tint::new(3400.0, 0.8);
        assert_eq!(red, 0.8);
        assert!(red > green && green > blue && blue > 0.0);
    }
}
