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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_splits_into_its_whole_tick_and_fraction() {
        assert_eq!(Time::from_ticks(975.5).whole_tick(), 975);
        assert!((Time::from_ticks(975.5).tick_fraction() - 0.5).abs() < 1e-9);
    }
}
