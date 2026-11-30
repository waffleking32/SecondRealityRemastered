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

/// The time of tick `tick`, in seconds: the smallest `f64` whose [`Time::whole_tick`] is `tick`.
/// A plain `tick / TICK_HZ` can land an ulp either side: below for tick 43 (classic would then
/// show tick 42), above for tick 33.
pub fn tick_seconds(tick: i64) -> f64 {
    let mut s = tick as f64 / TICK_HZ;
    while (Time { seconds: s }).whole_tick() < tick {
        s = s.next_up();
    }
    while (Time {
        seconds: s.next_down(),
    })
    .whole_tick()
        >= tick
    {
        s = s.next_down();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_splits_into_its_whole_tick_and_fraction() {
        assert_eq!(Time::from_ticks(975.5).whole_tick(), 975);
        assert!((Time::from_ticks(975.5).tick_fraction() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_tick_lands_on_itself_at_its_earliest_time() {
        for tick in 0..80_000 {
            let s = tick_seconds(tick);
            assert_eq!(Time { seconds: s }.whole_tick(), tick, "{tick}");
            let before = Time {
                seconds: s.next_down(),
            };
            assert!(before.whole_tick() < tick, "{tick}");
            assert!((s - tick as f64 / TICK_HZ).abs() < 1e-12, "{tick}");
        }
        assert_eq!(tick_seconds(43), (43.0f64 / TICK_HZ).next_up());
        assert_eq!(tick_seconds(33), (33.0f64 / TICK_HZ).next_down());
    }
}
