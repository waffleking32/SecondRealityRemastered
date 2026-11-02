//! Time in seconds, with the original 70.086 Hz tick derived from it.

/// Tick rate of the original demo.
pub const TICK_HZ: f64 = 70.086;

/// Seconds since the start of an effect (or the demo).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Time {
    pub seconds: f64,
}

impl Time {
    pub fn ticks(&self) -> f64 {
        self.seconds * TICK_HZ
    }

    pub fn from_ticks(t: f64) -> Time {
        Time {
            seconds: t / TICK_HZ,
        }
    }

    pub fn whole_tick(&self) -> i64 {
        self.ticks().floor() as i64
    }

    pub fn tick_fraction(&self) -> f64 {
        let t = self.ticks();
        t - t.floor()
    }
}

/// Convert an integer cue tick to seconds.
pub fn cue_seconds(tick: i64) -> f64 {
    tick as f64 / TICK_HZ
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cue_tick_converts_to_seconds_at_70_086_hz() {
        assert!((cue_seconds(2641) - 2641.0 / 70.086).abs() < 1e-12);
        assert_eq!(Time::from_ticks(975.5).whole_tick(), 975);
        assert!((Time::from_ticks(975.5).tick_fraction() - 0.5).abs() < 1e-9);
    }
}
