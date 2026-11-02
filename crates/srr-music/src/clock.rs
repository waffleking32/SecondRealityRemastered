//! The audio clock: smooths coarse audio-position observations into a monotonic time.

use std::time::Instant;

/// Extrapolates the last observed audio time with wall time at rate 1.0.
/// Monotonic, clamped to `[0, duration]`. Before any observation it runs on wall time from
/// the first `now` call.
pub struct Clock {
    duration: f64,
    /// (audio seconds, wall instant) of the latest observation or, before any, the first `now`.
    anchor: Option<(f64, Instant)>,
    last: f64,
}

impl Clock {
    pub fn new(duration: f64) -> Clock {
        Clock {
            duration: duration.max(0.0),
            anchor: None,
            last: 0.0,
        }
    }

    pub fn observe(&mut self, audio_seconds: f64, wall: Instant) {
        self.anchor = Some((audio_seconds, wall));
    }

    pub fn now(&mut self, wall: Instant) -> f64 {
        let (audio, at) = *self.anchor.get_or_insert((0.0, wall));
        let dt = wall.saturating_duration_since(at).as_secs_f64();
        let t = (audio + dt).clamp(0.0, self.duration);
        // A lagging observation holds the clock still until it catches up.
        self.last = self.last.max(t);
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_clock_advances_with_wall_time_between_observations() {
        let t0 = Instant::now();
        let mut c = Clock::new(10.0);
        c.observe(1.0, t0);
        assert!((c.now(t0 + ms(10)) - 1.010).abs() < 1e-6);
    }

    #[test]
    fn the_clock_never_steps_backwards_when_audio_lags() {
        let t0 = Instant::now();
        let mut c = Clock::new(10.0);
        c.observe(1.0, t0);
        let a = c.now(t0 + ms(20));
        assert!((a - 1.020).abs() < 1e-6);
        c.observe(1.005, t0 + ms(20));
        assert!(c.now(t0 + ms(21)) >= a);
    }

    #[test]
    fn the_clock_clamps_at_the_duration() {
        let t0 = Instant::now();
        let mut c = Clock::new(2.0);
        c.observe(1.99, t0);
        assert_eq!(c.now(t0 + Duration::from_secs(1)), 2.0);
    }

    #[test]
    fn without_observations_the_clock_runs_on_wall_time_from_zero() {
        let t0 = Instant::now();
        let mut c = Clock::new(10.0);
        assert!(c.now(t0).abs() < 1e-6);
        assert!((c.now(t0 + ms(500)) - 0.5).abs() < 1e-6);
    }
}
