//! Position of the sun, precise to about a minute, which is plenty for dimming a screen.

/// Elevation of the sun's centre at sunrise and sunset, accounting for refraction.
const HORIZON: f64 = -0.833;
/// End of civil twilight.
const DUSK: f64 = -6.0;
const DAY: i64 = 86_400;
const J2000: f64 = 946_728_000.0;

#[derive(Clone, Copy)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

/// Elevation of the sun above the horizon, in degrees.
fn elevation(unix: i64, location: Location) -> f64 {
    let days = (unix as f64 - J2000) / DAY as f64;
    let anomaly = (357.529 + 0.985_600_28 * days).to_radians();
    let mean_longitude = 280.459 + 0.985_647_36 * days;
    let ecliptic = (mean_longitude + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let obliquity = 23.439_f64.to_radians();
    let right_ascension = (obliquity.cos() * ecliptic.sin()).atan2(ecliptic.cos());
    let declination = (obliquity.sin() * ecliptic.sin()).asin();
    let sidereal = (15.0 * (18.697_374_558 + 24.065_709_824_419_08 * days) + location.longitude).to_radians();
    let hour_angle = sidereal - right_ascension;
    let latitude = location.latitude.to_radians();
    let sine = latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour_angle.cos();
    sine.asin().to_degrees()
}

/// 0 while the sun is up, growing to 1 between sunset and the end of twilight.
pub fn darkness(unix: i64, location: Location) -> f64 {
    ((HORIZON - elevation(unix, location)) / (HORIZON - DUSK)).clamp(0.0, 1.0)
}

/// Next sunrise after `now`, to the minute. `None` when there is none within two days (polar regions).
pub fn next_sunrise(now: i64, location: Location) -> Option<i64> {
    next_change(now, |time| elevation(time, location) >= HORIZON)
}

/// Next sunset after `now`, like `next_sunrise`.
pub fn next_sunset(now: i64, location: Location) -> Option<i64> {
    next_change(now, |time| elevation(time, location) < HORIZON)
}

/// First minute at which `condition` becomes true.
fn next_change(now: i64, condition: impl Fn(i64) -> bool) -> Option<i64> {
    let mut times = (now..now + 2 * DAY).step_by(60);
    times.find(|&time| !condition(time))?;
    times.find(|&time| condition(time))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREENWICH: Location = Location { latitude: 51.4769, longitude: 0.0 };
    /// 2024-06-20 00:00 UTC.
    const SOLSTICE: i64 = 1_718_841_600;

    #[test]
    fn matches_published_times() {
        // Published for London on that day: 03:43 and 20:21 UTC.
        let sunrise = next_sunrise(SOLSTICE, GREENWICH).unwrap();
        assert!((sunrise - (SOLSTICE + 3 * 3600 + 43 * 60)).abs() <= 180);
        let sunset = SOLSTICE + 20 * 3600 + 21 * 60;
        assert!((next_sunset(SOLSTICE, GREENWICH).unwrap() - sunset).abs() <= 180);
        assert_eq!(darkness(sunset - 180, GREENWICH), 0.0);
        assert!(darkness(sunset + 180, GREENWICH) > 0.0);
    }

    #[test]
    fn dimming_is_over_at_sunrise() {
        let sunrise = next_sunrise(SOLSTICE, GREENWICH).unwrap();
        assert_eq!(darkness(sunrise, GREENWICH), 0.0);
        assert_eq!(darkness(SOLSTICE + 12 * 3600, GREENWICH), 0.0);
        assert_eq!(darkness(SOLSTICE, GREENWICH), 1.0);
    }

    #[test]
    fn midnight_sun_has_no_sunrise() {
        assert!(next_sunrise(SOLSTICE, Location { latitude: 80.0, longitude: 0.0 }).is_none());
    }
}
